//! `migrate` writes the wrappers its native units call, and only the units
//! that were installed before (#1483). `migrate` runs no platform command; the
//! private HOME holds the Python-era units.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use symeraseme_engine::migration::{self, Artifact, Options, Report};

struct Sandbox {
    _temp: tempfile::TempDir,
    units: PathBuf,
    wrappers: PathBuf,
    options: Options<'static>,
}

/// A source without a `schedules` directory and Python-era units in HOME.
fn sandbox(platform: &str, installed: &[&str]) -> Sandbox {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().to_path_buf();
    let source = root.join("old");
    let destination = root.join("new");
    let home = root.join("home");
    let units = home.join(match platform {
        "launchd" => "Library/LaunchAgents",
        _ => ".config/systemd/user",
    });
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&units).unwrap();
    for name in installed {
        fs::write(units.join(name), "ExecStart=python3 -m symeraseme tick\n").unwrap();
    }
    let options = Options {
        source_root: source.to_str().unwrap().to_owned(),
        destination_root: destination.to_str().unwrap().to_owned(),
        home_dir: home.to_str().unwrap().to_owned(),
        platform: platform.to_owned(),
        binary_path: "/bin/echo".to_owned(),
        project_dir: root.to_str().unwrap().to_owned(),
        ..Default::default()
    };
    Sandbox {
        _temp: temp,
        units,
        wrappers: destination.join("schedules"),
        options,
    }
}

fn names(directory: &PathBuf) -> BTreeSet<String> {
    fs::read_dir(directory)
        .map(|entries| {
            entries
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect()
        })
        .unwrap_or_default()
}

fn set(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

fn items(report: &Report) -> BTreeSet<String> {
    report
        .items
        .iter()
        .flatten()
        .map(|item| item.artifact.id.clone())
        .collect()
}

fn migrate(sandbox: &Sandbox) -> Report {
    let (report, error) = migration::run(&sandbox.options);
    assert!(error.is_none(), "{error:?}");
    report.unwrap()
}

const CASES: [(&str, &[&str], &[&str]); 4] = [
    (
        "launchd",
        &["com.symeraseme.tick.plist"],
        &["com.symeraseme.tick.plist"],
    ),
    (
        "systemd",
        &["symeraseme-tick.service", "symeraseme-tick.timer"],
        &["symeraseme-tick.service", "symeraseme-tick.timer"],
    ),
    // A unit is its service and its timer together.
    (
        "systemd",
        &["symeraseme-tick.service"],
        &["symeraseme-tick.service", "symeraseme-tick.timer"],
    ),
    (
        "systemd",
        &["symeraseme-tick.timer"],
        &["symeraseme-tick.service", "symeraseme-tick.timer"],
    ),
];

fn expected_items(units: &[&str]) -> BTreeSet<String> {
    let mut expected: BTreeSet<String> = units
        .iter()
        .map(|unit| format!("scheduler:native:{unit}"))
        .collect();
    expected.insert("scheduler:symeraseme-tick.sh".to_owned());
    expected
}

#[test]
fn migrated_units_get_their_wrappers_and_no_new_jobs() {
    for (platform, installed, written) in CASES {
        let mut sandbox = sandbox(platform, installed);

        sandbox.options.dry_run = true;
        let (planned, error) = migration::run(&sandbox.options);
        assert!(error.is_none(), "{error:?}");
        assert_eq!(items(&planned.unwrap()), expected_items(written));
        assert!(!sandbox.wrappers.exists());
        assert_eq!(names(&sandbox.units), set(installed));

        sandbox.options.dry_run = false;
        let report = migrate(&sandbox);
        assert!(report.complete);
        assert_eq!(items(&report), expected_items(written), "{platform}");
        assert!(report.items.iter().flatten().all(|i| i.status == "done"));
        assert_eq!(names(&sandbox.units), set(written));
        assert_eq!(names(&sandbox.wrappers), set(&["symeraseme-tick.sh"]));
        let wrapper = sandbox.wrappers.join("symeraseme-tick.sh");
        let output = std::process::Command::new(&wrapper).output().unwrap();
        assert_eq!(output.stdout, b"tick --output json\n", "{output:?}");
        let calling = if platform == "launchd" {
            "com.symeraseme.tick.plist"
        } else {
            "symeraseme-tick.service"
        };
        let unit = fs::read_to_string(sandbox.units.join(calling)).unwrap();
        assert!(unit.contains(wrapper.to_str().unwrap()), "{unit}");

        // A second run finds the work done.
        let again = migrate(&sandbox);
        assert!(again.items.iter().flatten().all(|i| i.status == "skipped"));
    }
}

/// Rewritten units no longer look Python-era, yet the rest must still follow.
#[test]
fn an_interrupted_unit_migration_resumes() {
    for (platform, installed, written) in CASES {
        for stop in expected_items(written) {
            let sandbox = sandbox(platform, installed);
            let before = |artifact: &Artifact| {
                if artifact.id == stop {
                    Err("interrupted".to_owned())
                } else {
                    Ok(())
                }
            };
            let options = Options {
                source_root: sandbox.options.source_root.clone(),
                destination_root: sandbox.options.destination_root.clone(),
                home_dir: sandbox.options.home_dir.clone(),
                platform: sandbox.options.platform.clone(),
                binary_path: sandbox.options.binary_path.clone(),
                project_dir: sandbox.options.project_dir.clone(),
                before_item: Some(&before),
                ..Default::default()
            };
            let (_, error) = migration::run(&options);
            assert!(error.unwrap().contains("interrupted"));

            let report = migrate(&sandbox);
            assert!(report.resumed && report.complete, "{platform} {stop}");
            assert_eq!(items(&report), expected_items(written), "{platform} {stop}");
            assert_eq!(names(&sandbox.wrappers), set(&["symeraseme-tick.sh"]));
            assert_eq!(names(&sandbox.units), set(written));
        }
    }
}

#[test]
fn cron_migration_without_schedules_writes_no_job() {
    let sandbox = sandbox("cron", &[]);
    let report = migrate(&sandbox);
    assert!(report.items.is_none());
    assert!(!sandbox.wrappers.exists());
}
