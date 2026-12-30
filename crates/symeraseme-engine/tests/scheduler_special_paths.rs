//! Installed entries must run from every directory the file system allows
//! (#1482). Nothing here reaches the real `crontab`, `launchctl` or
//! `systemctl`: installs use a recording runner and the generated scripts run
//! with shell functions that shadow those commands, under a private HOME.

use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use symeraseme_engine::migration;
use symeraseme_engine::scheduler::install::{InstallOptions, Runner, install};
use symeraseme_engine::scheduler::{Config, Platform};

const DIRECTORIES: [&str; 15] = [
    "My Data",
    "100% sure",
    "R&D",
    "a|b",
    "back\\slash",
    "back\\%percent",
    "it's 100%",
    "say \"hi\"",
    "$HOME ${USER}",
    "`id`",
    "#1",
    "a;b",
    "ünï cödé",
    "(1)<2>*?[3]",
    "tab\there",
];

/// Records the crontab that `crontab <file>` was given.
#[derive(Default)]
struct Recorder {
    crontab: RefCell<String>,
    calls: RefCell<usize>,
}

impl Runner for Recorder {
    fn run(&self, name: &str, args: &[&str]) -> io::Result<Vec<u8>> {
        *self.calls.borrow_mut() += 1;
        if name == "crontab" && args != ["-l"] {
            *self.crontab.borrow_mut() = fs::read_to_string(args[0])?;
        }
        Ok(Vec::new())
    }
}

struct Sandbox {
    _temp: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    data: PathBuf,
    output: PathBuf,
}

fn sandbox(directory: &str) -> Sandbox {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().to_path_buf();
    let home = root.join("home");
    let data = root.join(directory);
    let output = data.join("schedules");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&data).unwrap();
    Sandbox {
        _temp: temp,
        root,
        home,
        data,
        output,
    }
}

fn options<'a>(sandbox: &Sandbox, platform: Platform, runner: &'a Recorder) -> InstallOptions<'a> {
    let mut options = InstallOptions::new(Config {
        platform: Some(platform),
        output_dir: sandbox.output.to_str().unwrap().to_owned(),
        project_dir: sandbox.data.to_str().unwrap().to_owned(),
        // The wrapper then prints its arguments.
        binary_path: "/bin/echo".to_owned(),
        ..Config::default()
    });
    options.home_dir = Some(sandbox.home.clone());
    options.xdg_config_home = Some(sandbox.home.join(".config"));
    options.tick_only = true;
    options.runner = Some(runner);
    options
}

/// Sources a generated script with the platform commands shadowed.
fn script(sandbox: &Sandbox, path: &Path) -> Result<(), String> {
    const SHADOW: &str = r#"launchctl() { :; }; systemctl() { :; }
crontab() { if [ "$1" = -l ]; then cat "$HOME/crontab" 2>/dev/null; else cp "$1" "$HOME/crontab"; fi; }
source "$0""#;
    let output = Command::new("bash")
        .args(["-c", SHADOW])
        .arg(path)
        .current_dir(&sandbox.root)
        .env("HOME", &sandbox.home)
        .env("XDG_CONFIG_HOME", sandbox.home.join(".config"))
        .output()
        .unwrap();
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{}: {}",
            path.file_name().unwrap().to_string_lossy(),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// What cron hands to `sh`: Vixie cron's rule, where `\%` is a literal `%`
/// and a bare `%` ends the command.
fn cron_command(entry: &str) -> Result<String, String> {
    let command = entry.splitn(6, ' ').nth(5).ok_or("no command")?;
    let mut out = String::new();
    let mut escaped = false;
    for ch in command.chars() {
        if escaped {
            if ch == '%' {
                out.pop();
            }
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '%' {
            return Err(format!("cron breaks the line at a bare %: {command}"));
        }
        out.push(ch);
    }
    Ok(out)
}

/// Runs the daily entry of `crontab` the way cron does.
fn run_cron_entry(sandbox: &Sandbox, crontab: &str) -> Result<(), String> {
    let entry = crontab
        .lines()
        .find(|line| line.starts_with("0 10 * * * "))
        .ok_or_else(|| format!("no daily entry in {crontab:?}"))?;
    let command = cron_command(entry)?;
    let output = Command::new("sh")
        .args(["-c", &command])
        .current_dir(&sandbox.root)
        .output()
        .unwrap();
    if output.stdout == b"tick --output json\n" {
        Ok(())
    } else {
        Err(format!(
            "{command} did not run: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// `ExecStart=` split and unescaped by systemd's documented rules (there is no
/// `systemd-analyze` on macOS): C escapes and double quotes, `%%` for `%`,
/// `$$` for `$`. Anything else with a meaning is an error here.
fn exec_start(unit: &str) -> Result<Vec<String>, String> {
    let line = unit
        .lines()
        .find_map(|line| line.strip_prefix("ExecStart="))
        .ok_or("no ExecStart")?;
    let mut words = vec![String::new()];
    let mut quoted = false;
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => quoted = !quoted,
            '\\' => match chars.next() {
                Some(next @ ('\\' | '"' | '\'')) => words.last_mut().unwrap().push(next),
                next => return Err(format!("unknown escape {next:?} in {line}")),
            },
            ' ' if !quoted => words.push(String::new()),
            other => words.last_mut().unwrap().push(other),
        }
    }
    if quoted {
        return Err(format!("unbalanced quote in {line}"));
    }
    words
        .iter()
        .map(|word| {
            let mut out = String::new();
            let mut chars = word.chars();
            while let Some(ch) = chars.next() {
                if (ch == '%' || ch == '$') && chars.next() != Some(ch) {
                    return Err(format!("bare {ch} in {line}"));
                }
                out.push(ch);
            }
            Ok(out)
        })
        .collect()
}

fn check_cron(directory: &str) -> Result<(), String> {
    let sandbox = sandbox(directory);
    let runner = Recorder::default();
    install(&options(&sandbox, Platform::Cron, &runner)).map_err(|error| error.to_string())?;
    let installed = runner.crontab.borrow().clone();
    run_cron_entry(&sandbox, &installed)?;

    script(&sandbox, &sandbox.output.join("install.sh"))?;
    let by_script = fs::read_to_string(sandbox.home.join("crontab")).unwrap();
    if by_script != installed {
        return Err(format!("install.sh wrote {by_script:?}, not {installed:?}"));
    }
    script(&sandbox, &sandbox.output.join("uninstall.sh"))?;
    let left = fs::read_to_string(sandbox.home.join("crontab")).unwrap();
    if !left.trim().is_empty() {
        return Err(format!("uninstall.sh left {left:?}"));
    }
    Ok(())
}

fn check_systemd(directory: &str) -> Result<(), String> {
    let sandbox = sandbox(directory);
    let runner = Recorder::default();
    install(&options(&sandbox, Platform::Systemd, &runner)).map_err(|error| error.to_string())?;
    let unit = sandbox
        .home
        .join(".config/systemd/user/symeraseme-tick.service");
    let installed = fs::read_to_string(&unit).unwrap();
    let wrapper = sandbox.output.join("symeraseme-tick.sh");
    let words = exec_start(&installed)?;
    if words != ["/bin/bash", wrapper.to_str().unwrap()] {
        return Err(format!("ExecStart runs {words:?}"));
    }

    fs::remove_file(&unit).unwrap();
    script(&sandbox, &sandbox.output.join("install.sh"))?;
    let by_script = fs::read_to_string(&unit).map_err(|error| error.to_string())?;
    if by_script != installed {
        return Err(format!("install.sh wrote {by_script:?}"));
    }
    script(&sandbox, &sandbox.output.join("uninstall.sh"))?;
    if unit.exists() {
        return Err("uninstall.sh left the unit".to_owned());
    }
    Ok(())
}

/// Rust writes these as references, `install.sh` as they are; XML reads both
/// the same.
fn xml_text(value: &str) -> String {
    value
        .replace("&#34;", "\"")
        .replace("&#39;", "'")
        .replace("&#x9;", "\t")
}

fn check_launchd(directory: &str) -> Result<(), String> {
    let sandbox = sandbox(directory);
    let runner = Recorder::default();
    install(&options(&sandbox, Platform::Launchd, &runner)).map_err(|error| error.to_string())?;
    let agent = sandbox
        .home
        .join("Library/LaunchAgents/com.symeraseme.tick.plist");
    let installed = fs::read_to_string(&agent).unwrap();
    fs::remove_file(&agent).unwrap();
    script(&sandbox, &sandbox.output.join("install.sh"))?;
    let by_script = fs::read_to_string(&agent).map_err(|error| error.to_string())?;
    if xml_text(&by_script) != xml_text(&installed) {
        return Err("install.sh wrote another agent".to_owned());
    }
    script(&sandbox, &sandbox.output.join("uninstall.sh"))
}

fn check_all(check: fn(&str) -> Result<(), String>) {
    let failures: Vec<String> = DIRECTORIES
        .iter()
        .filter_map(|directory| {
            check(directory)
                .err()
                .map(|error| format!("{directory:?}: {error}"))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn cron_runs_from_any_directory() {
    check_all(check_cron);
}

#[test]
fn systemd_runs_from_any_directory() {
    check_all(check_systemd);
}

#[test]
fn launchd_installs_from_any_directory() {
    check_all(check_launchd);
}

#[test]
fn a_directory_with_a_line_break_is_refused_before_anything_is_written() {
    for platform in [Platform::Cron, Platform::Systemd, Platform::Launchd] {
        for directory in ["two\nlines", "carriage\rreturn"] {
            let sandbox = sandbox(directory);
            let runner = Recorder::default();
            let error = install(&options(&sandbox, platform, &runner))
                .expect_err("line break in the directory")
                .to_string();
            assert!(error.contains("line break"), "{error}");
            assert!(!sandbox.output.exists(), "{platform}: files written");
            assert_eq!(*runner.calls.borrow(), 0);
        }
    }
}

/// `migrate` writes the same templates and units.
fn check_migration(directory: &str, platform: &str) -> Result<(), String> {
    let sandbox = sandbox(directory);
    let source = sandbox.root.join("old");
    fs::create_dir_all(source.join("schedules")).unwrap();
    fs::write(
        source.join("schedules/symeraseme-tick.sh"),
        "python3 -m symeraseme tick\n",
    )
    .unwrap();
    let units = sandbox.home.join(".config/systemd/user");
    if platform == "systemd" {
        fs::create_dir_all(&units).unwrap();
        fs::write(
            units.join("symeraseme-tick.service"),
            "ExecStart=python3 -m symeraseme tick\n",
        )
        .unwrap();
    }
    let options = migration::Options {
        source_root: source.to_str().unwrap().to_owned(),
        destination_root: sandbox.data.to_str().unwrap().to_owned(),
        home_dir: sandbox.home.to_str().unwrap().to_owned(),
        platform: platform.to_owned(),
        binary_path: "/bin/echo".to_owned(),
        project_dir: sandbox.root.to_str().unwrap().to_owned(),
        backup_dir: sandbox.root.join("backup").to_str().unwrap().to_owned(),
        ..Default::default()
    };
    let (_, error) = migration::run(&options);
    if let Some(error) = error {
        return Err(error);
    }
    let wrapper = sandbox.output.join("symeraseme-tick.sh");
    if platform == "cron" {
        script(&sandbox, &sandbox.output.join("install.sh"))?;
        let crontab = fs::read_to_string(sandbox.home.join("crontab")).unwrap();
        return run_cron_entry(&sandbox, &crontab);
    }
    let unit = units.join("symeraseme-tick.service");
    let migrated = fs::read_to_string(&unit).unwrap();
    let words = exec_start(&migrated)?;
    if words != ["/bin/bash", wrapper.to_str().unwrap()] {
        return Err(format!("ExecStart runs {words:?}"));
    }
    fs::remove_file(&unit).unwrap();
    script(&sandbox, &sandbox.output.join("install.sh"))?;
    if fs::read_to_string(&unit).map_err(|error| error.to_string())? != migrated {
        return Err("install.sh wrote another unit".to_owned());
    }
    Ok(())
}

#[test]
fn migrated_cron_templates_run_from_any_directory() {
    check_all(|directory| check_migration(directory, "cron"));
}

#[test]
fn migrated_systemd_units_run_from_any_directory() {
    check_all(|directory| check_migration(directory, "systemd"));
}
