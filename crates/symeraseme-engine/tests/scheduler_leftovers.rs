//! `schedule install` leaves only the daily job in its folder (#1495).
//! The generated `install.sh` runs with shell functions that shadow
//! `crontab`, `launchctl` and `systemctl`, under a private HOME.

use std::fs;
use std::io;
use std::process::Command;
use symeraseme_engine::scheduler::install::{InstallOptions, Runner, install};
use symeraseme_engine::scheduler::{Config, Platform, generate, write_files};

struct Quiet;

impl Runner for Quiet {
    fn run(&self, _: &str, _: &[&str]) -> io::Result<Vec<u8>> {
        Ok(Vec::new())
    }
}

/// Files that only look like the retired ones.
const OTHERS: [&str; 4] = [
    "com.symeraseme.poll.log",
    "my-symeraseme-poll.sh",
    "symeraseme-poll.sh.bak",
    "symeraseme-rescan-mine.timer",
];

fn check(platform: Platform, daily: &[&str], expected_calls: &[&str]) {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    let output = temp.path().join("data").join("schedules");
    let config = Config {
        platform: Some(platform),
        output_dir: output.to_str().unwrap().to_owned(),
        project_dir: temp.path().to_str().unwrap().to_owned(),
        binary_path: "/bin/echo".to_owned(),
        ..Config::default()
    };
    // What `generate-scheduler --output-dir <data>/schedules` leaves behind.
    write_files(&config.output_dir, &generate(&config).unwrap()).unwrap();
    for name in OTHERS {
        fs::write(output.join(name), "mine\n").unwrap();
    }

    let mut options = InstallOptions::new(config);
    options.home_dir = Some(home.clone());
    options.xdg_config_home = Some(home.join(".config"));
    options.tick_only = true;
    options.runner = Some(&Quiet);
    install(&options).expect("tick-only install");

    let mut left: Vec<String> = fs::read_dir(&output)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    let mut expected: Vec<&str> = daily.iter().chain(&OTHERS).copied().collect();
    expected.sort_unstable();
    assert_eq!(left, expected, "{platform}");
    for name in OTHERS {
        assert_eq!(fs::read_to_string(output.join(name)).unwrap(), "mine\n");
    }

    const SHADOW: &str = r#"launchctl() { echo "launchctl $1 ${2##*/}" >>"$HOME/calls"; }
systemctl() { echo "systemctl $*" >>"$HOME/calls"; }
crontab() { if [ "$1" = -l ]; then cat "$HOME/crontab" 2>/dev/null; else cp "$1" "$HOME/crontab"; fi; }
source "$0""#;
    fs::create_dir_all(&home).unwrap();
    let script = Command::new("bash")
        .args(["-c", SHADOW])
        .arg(output.join("install.sh"))
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .output()
        .unwrap();
    assert!(script.status.success(), "{platform}: {script:?}");
    let calls = fs::read_to_string(home.join("calls")).unwrap_or_default();
    assert_eq!(
        calls.lines().collect::<Vec<_>>(),
        expected_calls,
        "{platform}"
    );
    if platform == Platform::Cron {
        let crontab = fs::read_to_string(home.join("crontab")).unwrap();
        assert!(crontab.contains("symeraseme-tick.sh"), "{crontab}");
        assert!(
            !crontab.contains("poll") && !crontab.contains("rescan"),
            "{crontab}"
        );
    }
}

#[test]
fn launchd_install_sh_sets_up_only_the_daily_job() {
    check(
        Platform::Launchd,
        &[
            "com.symeraseme.tick.plist",
            "install.sh",
            "symeraseme-tick.sh",
            "uninstall.sh",
        ],
        &[
            "launchctl unload com.symeraseme.tick.plist",
            "launchctl load com.symeraseme.tick.plist",
        ],
    );
}

#[test]
fn systemd_install_sh_sets_up_only_the_daily_job() {
    check(
        Platform::Systemd,
        &[
            "install.sh",
            "symeraseme-tick.service",
            "symeraseme-tick.sh",
            "symeraseme-tick.timer",
            "uninstall.sh",
        ],
        &[
            "systemctl --user daemon-reload",
            "systemctl --user enable --now symeraseme-tick.timer",
        ],
    );
}

#[test]
fn cron_install_sh_sets_up_only_the_daily_job() {
    check(
        Platform::Cron,
        &[
            "crontab.txt",
            "install.sh",
            "symeraseme-tick.sh",
            "uninstall.sh",
        ],
        &[],
    );
}
