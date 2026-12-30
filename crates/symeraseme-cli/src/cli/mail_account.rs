//! `mail-account`: the account that sends requests. The password arrives on
//! standard input only, never as an argument. No MCP tool exists for any of
//! this: an agent must not read or replace the account.

use std::io::{BufRead, IsTerminal};
use std::path::PathBuf;

use serde_json::json;
use symeraseme_core::email::account::{self, AccountView, PasswordInput};
use symeraseme_core::email::config::{SMTP_HOST_ENV, SMTP_NOT_CONFIGURED, load_smtp_config};
use symeraseme_core::email::hidden_input::HiddenInput;
use symeraseme_core::identity::OsKeyring;

use super::{
    Answer, Outcome, Parsed, bool_flag, emit, json_line, now_utc, output_format, process_context,
    string_flag,
};

fn path() -> Result<PathBuf, String> {
    account::account_path(&process_context())
}

pub(super) fn set(parsed: &Parsed) -> Answer {
    // A bad `--output` must not leave a changed account behind.
    output_format(parsed)?;
    let port = match parsed.flags.get("port") {
        Some(value) => value
            .parse()
            .map_err(|_| "--port must be a number from 1 to 65535")?,
        None => 587,
    };
    let reference = parsed.flags.get("password-ref");
    let secret = if bool_flag(parsed, "password-stdin") {
        if reference.is_some() {
            return Err("use either --password-stdin or --password-ref".into());
        }
        Some(read_password()?)
    } else {
        None
    };
    let password = match (&secret, reference) {
        (Some(secret), _) => PasswordInput::Store(secret),
        (None, Some(reference)) => PasswordInput::Reference(reference),
        (None, None) => PasswordInput::Keep,
    };
    let path = path()?;
    let from = string_flag(parsed, "from");
    account::save_account(
        &path,
        &OsKeyring,
        &string_flag(parsed, "host"),
        port,
        &string_flag(parsed, "username"),
        Some(&from),
        password,
    )?;
    let overridden = process_context()
        .environment
        .get(SMTP_HOST_ENV)
        .is_some_and(|host| !host.is_empty());
    let payload = json!({"account_path": path.to_string_lossy(), "success": true});
    emit(parsed, &payload, |_| {
        let mut text = format!("mail account saved at {}", path.display());
        if overridden {
            text.push_str("\nSYMERASEME_SMTP_HOST is set and takes precedence over it");
        }
        text
    })
}

/// One line of standard input, without its line ending. A terminal does not
/// show it.
fn read_password() -> Result<String, String> {
    let stdin = std::io::stdin();
    let hidden = stdin.is_terminal().then(HiddenInput::start).transpose()?;
    if hidden.is_some() {
        eprint!("Password: ");
    }
    let mut line = String::new();
    stdin
        .lock()
        .read_line(&mut line)
        .map_err(|_| "cannot read the password from standard input")?;
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

pub(super) fn show(parsed: &Parsed) -> Answer {
    let view = account::view(&process_context().environment, &path()?)?;
    emit(parsed, &view, render)
}

fn render(view: &AccountView) -> String {
    let (Some(host), Some(port)) = (&view.host, view.port) else {
        return format!(
            "no mail account: run 'symeraseme mail-account set' or set {SMTP_HOST_ENV}"
        );
    };
    let text = |value: &Option<String>| value.clone().unwrap_or_default();
    format!(
        "source: {}\nserver: {host}\nport: {port}\nencryption: {}\nuser name: {}\nsender: {}\npassword: {}",
        view.source,
        view.encryption.unwrap_or_default(),
        text(&view.username),
        text(&view.from),
        view.password.unwrap_or("none"),
    )
}

pub(super) fn test(parsed: &Parsed) -> Answer {
    let format = output_format(parsed)?;
    let config = load_smtp_config()?.ok_or(SMTP_NOT_CONFIGURED)?;
    let report = account::send_test_mail(config, now_utc())?;
    if report.sent {
        return emit(parsed, &report, |report| {
            format!("test mail sent to {}", report.to)
        });
    }
    // The answer is the result in JSON; either way the command failed.
    Err(if format == "json" {
        Outcome::StdoutStderr(json_line(&report)?, Vec::new())
    } else {
        Outcome::from(report.detail)
    })
}

pub(super) fn remove(parsed: &Parsed) -> Answer {
    output_format(parsed)?;
    let removed = account::remove_account(&path()?, &OsKeyring)?;
    let payload = json!({"removed": removed, "success": true});
    emit(parsed, &payload, |_| {
        if removed {
            "mail account removed".to_owned()
        } else {
            "no mail account stored".to_owned()
        }
    })
}
