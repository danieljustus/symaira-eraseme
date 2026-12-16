//! Local-only import of the published Maps review layer, never saved places.
use super::{Activity, Location, Store, stable_id, storage};
use rusqlite::params;
use serde_json::{Value, json};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

const MEMBER: &str = "Takeout/Maps (your places)/Reviews.json";
const MAX_BYTES: u64 = 16 * 1024 * 1024;
const PROFILE: &str = "google_maps_takeout";

fn bounded(reader: impl Read) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "cannot read Maps reviews")?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Maps reviews exceed 16 MiB".into());
    }
    Ok(bytes)
}

fn reviews(path: &Path) -> Result<Vec<u8>, String> {
    let file = if path.is_dir() {
        path.join(MEMBER)
    } else {
        path.to_owned()
    };
    if !file.is_file() {
        return Err("expected Takeout ZIP or Maps Reviews.json".into());
    }
    if file.file_name().is_some_and(|s| s == "Reviews.json") {
        return bounded(std::fs::File::open(file).map_err(|_| "cannot open Maps reviews")?);
    }
    // Stream one fixed member, with no extraction, user-controlled options or prompts.
    let archive = file.canonicalize().map_err(|_| "cannot open Takeout ZIP")?;
    let name = archive
        .to_str()
        .filter(|s| s.ends_with(".zip") && !s.contains(['*', '?', '[', ']', '\\']))
        .ok_or("expected Takeout ZIP or Maps Reviews.json")?;
    let mut child = Command::new("/usr/bin/unzip")
        .env_clear()
        .args(["-p", name, MEMBER])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| "unzip unavailable: supply the extracted Reviews.json")?;
    let result = bounded(child.stdout.take().expect("piped stdout"));
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|_| "cannot read Takeout ZIP")?;
    let bytes = result?;
    if !status.success() {
        return Err("cannot read Maps Reviews.json in Takeout ZIP".into());
    }
    Ok(bytes)
}

fn contribution(feature: &Value) -> Option<Activity> {
    let geometry = &feature["geometry"];
    let p = &feature["properties"];
    if feature["type"] != "Feature"
        || geometry["type"] != "Point"
        || p["location"]["name"].as_str()?.trim().is_empty()
    {
        return None;
    }
    // Treat changes to publication semantics as unsupported, not public by default.
    if p.as_object()?.keys().any(|k| {
        !matches!(
            k.as_str(),
            "date"
                | "five_star_rating_published"
                | "google_maps_url"
                | "location"
                | "questions"
                | "review_text_published"
        )
    }) {
        return None;
    }
    let rating = p["five_star_rating_published"]
        .as_u64()
        .is_some_and(|n| (1..=5).contains(&n));
    let published = p["review_text_published"]
        .as_str()
        .is_some_and(|s| !s.trim().is_empty());
    if !rating && !published {
        return None;
    }
    let url = p["google_maps_url"].as_str()?.trim();
    if url.is_empty() {
        return None;
    }
    let timestamp = OffsetDateTime::parse(p["date"].as_str()?, &Rfc3339)
        .ok()?
        .unix_timestamp();
    let [x, y] = geometry["coordinates"].as_array()?.as_slice() else {
        return None;
    };
    let location = Location {
        latitude: y.as_f64()?,
        longitude: x.as_f64()?,
        precision: "exact".into(),
        label: "Google Maps".into(),
    };
    location.validate().ok()?;
    if location.latitude == 0.0 && location.longitude == 0.0 {
        return None;
    }
    Some(Activity {
        id: stable_id("maps", &[url, &timestamp.to_string()]),
        profile_id: PROFILE.into(),
        kind: "location_activity".into(),
        title: "Published Google Maps contribution".into(),
        timestamp,
        detail: String::new(),
        location: Some(location),
    })
}

pub(super) fn import(store: &Store, path: &str, now: i64) -> Result<Value, String> {
    let data: Value = serde_json::from_slice(&reviews(Path::new(path))?)
        .map_err(|_| "invalid Maps reviews JSON")?;
    let features = data["features"]
        .as_array()
        .filter(|_| data["type"] == "FeatureCollection")
        .ok_or("expected a Maps FeatureCollection")?;
    let db_error = |_| "cannot store Maps contributions".to_owned();
    let tx = store
        .connection()
        .unchecked_transaction()
        .map_err(db_error)?;
    let mut imported = 0usize;
    for (index, activity) in features.iter().filter_map(contribution).enumerate() {
        if index == 0 {
            let location = activity.location.as_ref().expect("validated point");
            // Keep one representative profile location for scoring; the map deduplicates it.
            tx.execute("INSERT INTO footprint_profiles (id,platform,category,state,source,created_at,updated_at,location_precision,location_lat,location_lon,location_label)
                VALUES (?1,'google_maps','other','confirmed','import',?2,?2,'exact',?3,?4,'Google Maps') ON CONFLICT(id) DO NOTHING",params![PROFILE,now,location.latitude,location.longitude]).map_err(db_error)?;
            let is_import = tx.query_row(
                "SELECT platform='google_maps' AND source='import' FROM footprint_profiles WHERE id=?",
                [PROFILE], |r| r.get::<_, bool>(0),
            ).map_err(db_error)?;
            if !is_import {
                return Err("Maps import profile id already in use".into());
            }
        }
        if !tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM footprint_activity WHERE id=?)",
                [&activity.id],
                |r| r.get::<_, bool>(0),
            )
            .map_err(db_error)?
        {
            storage::insert_activity_tx(&tx, &activity)?;
            imported += 1;
        }
    }
    tx.commit().map_err(db_error)?;
    Ok(json!({"imported":imported,"skipped":features.len()-imported}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::footprint::execute;
    #[test]
    fn published_only_repeatable_and_local() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open(tmp.path().join("db")).unwrap();
        let path = tmp.path().join(MEMBER);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut data: Value = serde_json::from_str(include_str!("fixtures/Reviews.json")).unwrap();
        let original = data["features"][0].clone();
        let mut saved = original.clone();
        saved["properties"]
            .as_object_mut()
            .unwrap()
            .retain(|k, _| !k.ends_with("_published"));
        let mut draft = saved.clone();
        draft["properties"]["review_text_draft"] = json!("unpublished");
        let mut private = original.clone();
        private["properties"]["visibility"] = json!("PRIVATE");
        let mut invalid = original.clone();
        invalid["geometry"]["coordinates"] = json!([0, 0]);
        for item in [saved, draft, private, invalid] {
            assert!(contribution(&item).is_none());
            data["features"].as_array_mut().unwrap().push(item);
        }
        std::fs::write(&path, data.to_string()).unwrap();
        let run = |p: &Path| {
            execute(
                &store,
                "import_google_takeout",
                &json!({"path":p}),
                &[],
                123,
            )
            .unwrap()
        };
        assert_eq!(run(tmp.path()), json!({"imported":1,"skipped":4}));
        assert_eq!(run(&path)["imported"], 0);
        let view = execute(&store, "overview", &json!({}), &[], 123).unwrap();
        assert_eq!(view["locations"].as_array().unwrap().len(), 1);
        assert_eq!(view["locations"][0]["latitude"], 45.6789);
        assert_eq!(view["locations"][0]["longitude"], 12.3456);
        assert_eq!(view["activity"].as_array().unwrap().len(), 1);
        assert!(!view.to_string().contains("Example review"));
        assert!(
            view["plan"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["id"] == "restrict_location_sharing")
        );
    }
}
