//! Local monitoring preferences and findings. Keep the v2 event-store ABI intact.
use crate::storage::Store;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

mod alerts;
mod checks;

type Result<T> = std::result::Result<T, String>;
fn db_error(_: rusqlite::Error) -> String {
    "monitor: database operation failed".into()
}

#[derive(Default, Deserialize, Serialize)]
pub struct Settings {
    pub enabled: bool,
    pub email_notifications: bool,
    pub mac_notifications: bool,
    pub monthly: bool,
}

// Only the user's added identifiers are copied to SQLite. Resolve profile addresses
// afresh on each invocation, even when the profile and DB use different encryption.
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS monitor_assets(
 id TEXT PRIMARY KEY, kind TEXT NOT NULL, added TEXT, in_profile INTEGER NOT NULL DEFAULT 0,
 enabled INTEGER NOT NULL DEFAULT 0, is_primary INTEGER NOT NULL DEFAULT 0, last_checked INTEGER);
CREATE UNIQUE INDEX IF NOT EXISTS monitor_primary ON monitor_assets(is_primary) WHERE is_primary=1;
CREATE TABLE IF NOT EXISTS monitor_config(id INTEGER PRIMARY KEY CHECK(id=1), settings TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS monitor_alerts(
 id TEXT PRIMARY KEY, asset_id TEXT NOT NULL REFERENCES monitor_assets(id) ON DELETE CASCADE,
 finding TEXT NOT NULL, discovered INTEGER NOT NULL, resolved INTEGER);
CREATE TABLE IF NOT EXISTS monitor_history(
 alert_id TEXT NOT NULL REFERENCES monitor_alerts(id) ON DELETE CASCADE,
 at INTEGER NOT NULL, action TEXT NOT NULL, note TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS monitor_notifications(id TEXT PRIMARY KEY,kind TEXT NOT NULL,mac INTEGER NOT NULL,email INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS monitor_calls(at INTEGER NOT NULL,source TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS monitor_tasks(id TEXT PRIMARY KEY,owner TEXT NOT NULL,title TEXT NOT NULL,done INTEGER NOT NULL DEFAULT 0,created_at INTEGER NOT NULL);
CREATE TRIGGER IF NOT EXISTS monitor_enqueue AFTER INSERT ON monitor_tasks BEGIN
 INSERT INTO manual_tasks(broker_id,broker_name,reason,instructions,created_at)
 VALUES(NEW.id,'Privacy review','privacy_review',NEW.title,datetime(NEW.created_at,'unixepoch'));
END;
CREATE TRIGGER IF NOT EXISTS monitor_progress AFTER UPDATE OF status ON manual_tasks WHEN NEW.reason='privacy_review' BEGIN
 UPDATE monitor_tasks SET done=(NEW.status='completed') WHERE id=NEW.broker_id;
END;";

pub fn configured(store: &Store) -> Result<bool> {
    store
        .connection()
        .table_exists(None, "monitor_config")
        .map_err(db_error)
}

fn key(kind: &str, value: &str) -> String {
    hex::encode(Sha256::digest(format!("{kind}\0{}", value.to_lowercase())))
}

fn validate(kind: &str, value: &str) -> Result<()> {
    if value.is_empty()
        || value.len() > 254
        || value.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("invalid asset".into());
    }
    match kind {
        "username" if !value.contains('@') => Ok(()),
        "email"
            if value.split_once('@').is_some_and(|(local, domain)| {
                !local.is_empty()
                    && local.len() <= 64
                    && !local.starts_with('.')
                    && !local.ends_with('.')
                    && !local.contains("..")
                    && local
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "._+-'".contains(c))
                    && domain.contains('.')
                    && domain.split('.').all(|label| {
                        !label.is_empty()
                            && label.len() <= 63
                            && !label.starts_with('-')
                            && !label.ends_with('-')
                            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                    })
            }) =>
        {
            Ok(())
        }
        _ => Err("invalid email or username".into()),
    }
}

pub struct Monitor<'a> {
    db: &'a Connection,
    profile: BTreeMap<String, String>,
}

impl<'a> Monitor<'a> {
    /// Rejects a write before any store/projection initialization runs.
    pub fn require_confirmation(args: &Value) -> Result<()> {
        if args["confirm"] != true {
            return Err("explicit confirmation required".into());
        }
        Ok(())
    }

    pub fn open(store: &'a Store, emails: &[String]) -> Result<Self> {
        let db = store.connection();
        let tx = db.unchecked_transaction().map_err(db_error)?;
        tx.execute_batch(SCHEMA).map_err(db_error)?;
        let profile: BTreeMap<_, _> = emails
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| (key("email", s), s.to_owned()))
            .collect();
        let old = tx
            .prepare("SELECT id FROM monitor_assets WHERE in_profile=1")
            .map_err(db_error)?
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(db_error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(db_error)?;
        for id in old.into_iter().filter(|id| !profile.contains_key(id)) {
            tx.execute(
                "UPDATE monitor_assets SET in_profile=0,enabled=0,is_primary=0 WHERE id=?",
                [id],
            )
            .map_err(db_error)?;
        }
        for id in profile.keys() {
            tx.execute("INSERT INTO monitor_assets(id,kind,in_profile) VALUES(?,'email',1) ON CONFLICT(id) DO UPDATE SET in_profile=1 WHERE in_profile=0",[id]).map_err(db_error)?;
        }
        tx.commit().map_err(db_error)?;
        Ok(Self { db, profile })
    }

    pub fn settings(&self) -> Result<Settings> {
        let data: Option<String> = self
            .db
            .query_row("SELECT settings FROM monitor_config WHERE id=1", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(db_error)?;
        data.map(|s| serde_json::from_str(&s).map_err(|_| "invalid monitoring settings".to_owned()))
            .transpose()
            .map(Option::unwrap_or_default)
    }

    pub fn assets(&self) -> Result<Value> {
        let mut query=self.db.prepare("SELECT id,kind,added,is_primary,enabled,last_checked,
          (SELECT count(*) FROM monitor_alerts WHERE asset_id=a.id AND resolved IS NULL)
          FROM monitor_assets a WHERE added IS NOT NULL OR in_profile=1 ORDER BY is_primary DESC,id").map_err(db_error)?;
        let assets=query.query_map([],|row|{
            let id:String=row.get(0)?;
            let added:Option<String>=row.get(2)?;
            let email=self.profile.get(&id);
            Ok(json!({"id":id,"kind":row.get::<_,String>(1)?,"source":if email.is_some(){"profile"}else{"user"},"value":email.or(added.as_ref()),"primary":row.get::<_,bool>(3)?,"enabled":row.get::<_,bool>(4)?,"last_checked":row.get::<_,Option<i64>>(5)?,"unresolved":row.get::<_,i64>(6)?}))
        }).map_err(db_error)?.collect::<rusqlite::Result<Vec<_>>>().map_err(db_error)?;
        let settings = self.settings()?;
        let (unresolved, resolved): (i64, i64) = self
            .db
            .query_row(
                "SELECT count(*)-count(resolved),count(resolved) FROM monitor_alerts",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(db_error)?;
        let count = |kind: &str| {
            assets
                .iter()
                .filter(|a| a["enabled"] == true && a["kind"] == kind)
                .count()
        };
        let last = assets
            .iter()
            .filter_map(|a| a["last_checked"].as_i64())
            .max();
        let notices = self
            .db
            .prepare("SELECT id,kind FROM monitor_notifications WHERE mac=1 ORDER BY rowid")
            .map_err(db_error)?
            .query_map([], |r| {
                Ok(json!({"id":r.get::<_,String>(0)?,"kind":r.get::<_,String>(1)?}))
            })
            .map_err(db_error)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(db_error)?;
        Ok(
            json!({"assets":assets,"settings":settings,"notifications":notices,"monitoring":{"enabled":settings.enabled,"unresolved":unresolved,"resolved":resolved,"by_kind":{"email":count("email"),"username":count("username")},"last_checked":last}}),
        )
    }

    pub fn update(&self, args: &Value) -> Result<Value> {
        Self::require_confirmation(args)?;
        let action = args["action"].as_str().ok_or("action required")?;
        let tx = self.db.unchecked_transaction().map_err(db_error)?;
        let id = args["id"].as_str().unwrap_or_default();
        match action {
            "settings" => {
                let mut s = self.settings()?;
                for (field, flag) in [
                    ("enabled", &mut s.enabled),
                    ("mac_notifications", &mut s.mac_notifications),
                    ("email_notifications", &mut s.email_notifications),
                    ("monthly", &mut s.monthly),
                ] {
                    if let Some(v) = args.get(field) {
                        *flag = v.as_bool().ok_or("expected boolean setting")?;
                    }
                }
                tx.execute(
                    "INSERT OR REPLACE INTO monitor_config VALUES(1,?)",
                    [json!(s).to_string()],
                )
                .map_err(db_error)?;
                tx.execute("UPDATE monitor_notifications SET mac=mac AND ?1,email=email AND ?2 WHERE (kind='alert' AND ?3) OR (kind='footprint' AND ?4)",params![s.mac_notifications,s.email_notifications,s.enabled,s.monthly]).map_err(db_error)?;
                tx.execute("DELETE FROM monitor_notifications WHERE (kind='alert' AND NOT ?) OR (kind='footprint' AND NOT ?) OR (mac=0 AND email=0)",params![s.enabled,s.monthly]).map_err(db_error)?;
            }
            "ack" => {
                tx.execute("UPDATE monitor_notifications SET mac=0 WHERE id=?", [id])
                    .map_err(db_error)?;
            }
            "add" => {
                let kind = args["kind"].as_str().unwrap_or("email");
                let value = args["value"].as_str().unwrap_or_default().trim();
                validate(kind, value)?;
                if tx.execute("INSERT INTO monitor_assets(id,kind,added) VALUES(?,?,?) ON CONFLICT(id) DO UPDATE SET added=excluded.added WHERE in_profile=0 AND added IS NULL",params![key(kind,value),kind,value]).map_err(db_error)?==0 {return Err("asset already exists".into());}
            }
            "remove" | "disable" | "enable" | "set-primary" => {
                let (profile,kind):(bool,String)=tx.query_row("SELECT in_profile,kind FROM monitor_assets WHERE id=? AND (in_profile=1 OR added IS NOT NULL)",[id],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(db_error)?.ok_or("unknown asset")?;
                match action {
                    "set-primary" => {
                        if kind != "email" {
                            return Err("primary must be an email".into());
                        }
                        tx.execute(
                            "UPDATE monitor_assets SET is_primary=0 WHERE is_primary=1",
                            [],
                        )
                        .map_err(db_error)?;
                        tx.execute("UPDATE monitor_assets SET is_primary=1 WHERE id=?", [id])
                            .map_err(db_error)?;
                    }
                    "remove" => {
                        // Retain alert audit history without the user-supplied address.
                        tx.execute("UPDATE monitor_assets SET added=NULL,is_primary=0,enabled=0,last_checked=NULL WHERE id=?",[id]).map_err(db_error)?;
                    }
                    _ => {
                        if profile && action == "enable" {
                            validate(&kind, self.profile.get(id).ok_or("profile changed")?)?;
                        }
                        tx.execute(
                            "UPDATE monitor_assets SET enabled=? WHERE id=?",
                            params![action == "enable", id],
                        )
                        .map_err(db_error)?;
                    }
                }
            }
            _ => return Err("unknown asset action".into()),
        }
        let result = self.assets()?;
        tx.commit().map_err(db_error)?;
        Ok(result)
    }
}
