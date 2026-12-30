//! The mail account that sends requests, kept in `<data_dir>/mail-account.toml`
//! so that a program started without a shell, such as the app, can send too.
//!
//! The file never holds a password. Either the password is in the OS keyring
//! (service [`KEYRING_SERVICE`], account = `<user name>@<server>`), or the field
//! `password` is a secret reference. The server is part of the keyring account,
//! so a file edited to name another server finds no password to send there.
//! `SYMERASEME_SMTP_HOST` still decides alone when it is set (see
//! [`crate::email::config::load_smtp_config_from`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use time::{OffsetDateTime, UtcOffset};

use crate::config::{ConfigContext, resolve_storage};
use crate::email::config::{
    SMTP_FROM_ENV, SMTP_HOST_ENV, SMTP_PASSWORD_ENV, SMTP_USER_ENV, load_smtp_config_with,
};
use crate::email::smtp::{
    EmailMessage, NetSmtpTransport, SmtpConfig, SmtpStage, build_mime_at, recipients,
};
use crate::identity::{
    ENV_PREFIX, KEYCHAIN_PREFIX, KeyringBackend, OsSecretBackend, SYMVAULT_PREFIX, SecretResolver,
    VAULT_PREFIX, write_private_file,
};

/// The settings file in the data directory.
pub const ACCOUNT_FILE: &str = "mail-account.toml";
/// Keyring service of a stored password; see [`keyring_account`].
pub const KEYRING_SERVICE: &str = "symeraseme-smtp";

/// The keyring account of a password, bound to the server it belongs to.
fn keyring_account(username: &str, host: &str) -> String {
    format!("{username}@{}", host.to_ascii_lowercase())
}

/// An `@` would let one keyring account stand for two servers.
fn valid_host(host: &str) -> bool {
    valid_line(host) && !host.contains('@')
}

/// The stored settings. `password_ref` is a secret reference, never a password.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailAccount {
    pub host: String,
    pub port: i64,
    pub username: String,
    pub from: String,
    /// `None` means the password is in the OS keyring.
    pub password_ref: Option<String>,
    /// Off only for a server on this computer (`tls = false` in the file).
    pub use_tls: bool,
}

/// What `mail-account set` should do about the password. No `Debug`: one
/// variant carries it.
#[derive(Clone, Copy)]
pub enum PasswordInput<'a> {
    /// Keep the stored one; only for an unchanged server and user name.
    Keep,
    /// Put this password into the keyring.
    Store(&'a str),
    /// Write this secret reference into the file.
    Reference(&'a str),
}

/// The account path of the resolved data directory.
pub fn account_path(context: &ConfigContext) -> Result<PathBuf, String> {
    resolve_storage(context)
        .map(|storage| storage.data_dir.join(ACCOUNT_FILE))
        .map_err(|error| format!("mail account: {error}"))
}

fn read_text(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!(
            "mail account {}: cannot be read: {}",
            path.display(),
            error.kind()
        )),
    }
}

/// The stored account, `None` without a file. Errors name the field and never
/// show a value, so a password typed into the file cannot surface.
pub fn read_account(path: &Path) -> Result<Option<MailAccount>, String> {
    let Some(text) = read_text(path)? else {
        return Ok(None);
    };
    let fail = |what: &str| format!("mail account {}: {what}", path.display());
    // The parser's own message quotes the offending line.
    let table: toml::Table = toml::from_str(&text).map_err(|_| fail("is not valid TOML"))?;
    let string = |name: &str| {
        table
            .get(name)
            .and_then(toml::Value::as_str)
            .map(str::to_owned)
            .filter(|value| valid_line(value))
            .ok_or_else(|| fail(&format!("field `{name}` must be a line of text")))
    };
    let host = string("host")?;
    if !valid_host(&host) {
        return Err(fail("field `host` must be a server name"));
    }
    let username = string("username")?;
    let from = string("from")?;
    if !is_plain_address(&from) {
        return Err(fail("field `from` must be an email address"));
    }
    let port = table
        .get("port")
        .and_then(toml::Value::as_integer)
        .filter(|port| (1..=65535).contains(port))
        .ok_or_else(|| fail("field `port` must be a number from 1 to 65535"))?;
    let password_ref = match table.get("password") {
        None => None,
        Some(value) => Some(
            value
                .as_str()
                .filter(|value| is_reference(value))
                .ok_or_else(|| {
                    fail(
                        "field `password` must be a secret reference (symvault://, vault://, env://, keychain://)",
                    )
                })?
                .to_owned(),
        ),
    };
    let use_tls = match table.get("tls") {
        None => true,
        Some(value) => value
            .as_bool()
            .ok_or_else(|| fail("field `tls` must be true or false"))?,
    };
    if !use_tls && !is_loopback(&host) {
        return Err(fail(
            "field `tls` can be false only for localhost, 127.0.0.1 or ::1",
        ));
    }
    Ok(Some(MailAccount {
        host,
        port,
        username,
        from,
        password_ref,
        use_tls,
    }))
}

/// The keyring account that the file uses, if its password is in the keyring.
/// Read leniently, so that a file with one broken field still lets the entry be
/// removed.
fn stored_keyring_account(path: &Path) -> Option<String> {
    let table: toml::Table = toml::from_str(&read_text(path).ok()??).ok()?;
    if table.contains_key("password") {
        return None;
    }
    let text = |name: &str| table.get(name).and_then(toml::Value::as_str);
    Some(keyring_account(text("username")?, text("host")?))
}

/// Validates and stores an account. The keyring is written before the file and
/// restored when the file cannot be written; an entry that is no longer used is
/// deleted only after the new file is in place.
pub fn save_account(
    path: &Path,
    keyring: &dyn KeyringBackend,
    host: &str,
    port: i64,
    username: &str,
    from: Option<&str>,
    password: PasswordInput<'_>,
) -> Result<MailAccount, String> {
    let host = host.trim();
    let username = username.trim();
    if !valid_host(host) {
        return Err("--host is required and must be a server name".to_owned());
    }
    if username.is_empty() || !valid_line(username) {
        return Err("--username is required and must be one line".to_owned());
    }
    if !(1..=65535).contains(&port) {
        return Err("--port must be a number from 1 to 65535".to_owned());
    }
    let from = from.map(str::trim).filter(|value| !value.is_empty());
    let from = from.unwrap_or(username);
    if !valid_line(from) || !is_plain_address(from) {
        return Err(
            "--from must be an email address (required when the user name is not one)".to_owned(),
        );
    }
    let old_entry = stored_keyring_account(path);
    let entry = keyring_account(username, host);
    let mut account = MailAccount {
        host: host.to_owned(),
        port,
        username: username.to_owned(),
        from: from.to_owned(),
        password_ref: None,
        use_tls: true,
    };
    // `Some` when the keyring was written: the entry as it was before.
    let mut previous_entry = None;
    match password {
        PasswordInput::Keep => {
            let stored = read_account(path)?
                .filter(|stored| stored.host == host && stored.username == username)
                .ok_or(
                    "a password is required for a new account or a changed server or user name: use --password-stdin or --password-ref",
                )?;
            account.password_ref = stored.password_ref;
            account.use_tls = stored.use_tls;
        }
        PasswordInput::Reference(reference) => {
            if !is_reference(reference) || !valid_line(reference) {
                return Err(
                    "--password-ref must be a secret reference (symvault://, vault://, env://, keychain://); give a password with --password-stdin"
                        .to_owned(),
                );
            }
            account.password_ref = Some(reference.to_owned());
        }
        PasswordInput::Store(secret) => {
            // The keyring trims what it returns, so store what it will return.
            let secret = secret.trim();
            if secret.is_empty() || !valid_line(secret) {
                return Err("the password must be one non-empty line".to_owned());
            }
            let previous = keyring
                .get(KEYRING_SERVICE, &entry)
                .map_err(|_| "cannot read the keychain; nothing was changed")?;
            keyring
                .set(KEYRING_SERVICE, &entry, secret)
                .map_err(|_| "cannot store the password in the keychain; nothing was changed")?;
            previous_entry = Some(previous);
        }
    }
    if let Err(error) = write_account(path, &account) {
        if let Some(previous) = previous_entry {
            let restored = match previous {
                Some(value) => keyring.set(KEYRING_SERVICE, &entry, &value),
                None => keyring.delete(KEYRING_SERVICE, &entry),
            };
            if restored.is_err() {
                return Err(format!(
                    "{error}; the keychain entry could not be restored either"
                ));
            }
        }
        return Err(error);
    }
    if let Some(old) = old_entry
        && (account.password_ref.is_some() || old != entry)
    {
        // The new account is complete; a leftover entry is unused and harmless.
        let _ = keyring.delete(KEYRING_SERVICE, &old);
    }
    Ok(account)
}

fn write_account(path: &Path, account: &MailAccount) -> Result<(), String> {
    let mut table = toml::Table::new();
    table.insert("host".into(), account.host.clone().into());
    table.insert("port".into(), account.port.into());
    table.insert("username".into(), account.username.clone().into());
    table.insert("from".into(), account.from.clone().into());
    if let Some(reference) = &account.password_ref {
        table.insert("password".into(), reference.clone().into());
    }
    if !account.use_tls {
        table.insert("tls".into(), false.into());
    }
    let fail = |_| format!("mail account {}: cannot be written", path.display());
    let text = toml::to_string(&table)
        .map_err(|_| format!("mail account {}: cannot be written", path.display()))?;
    if let Some(directory) = path.parent() {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        builder.create(directory).map_err(fail)?;
    }
    write_private_file(path, text.as_bytes()).map_err(fail)
}

/// Removes the file and its keyring entry. `false` when nothing was stored.
pub fn remove_account(path: &Path, keyring: &dyn KeyringBackend) -> Result<bool, String> {
    if read_text(path)?.is_none() {
        return Ok(false);
    }
    // Keyring first: a failure leaves the file, so the removal can be repeated.
    if let Some(entry) = stored_keyring_account(path) {
        keyring
            .delete(KEYRING_SERVICE, &entry)
            .map_err(|_| "cannot remove the password from the keychain; nothing was changed")?;
    }
    std::fs::remove_file(path)
        .map_err(|_| format!("mail account {}: cannot be removed", path.display()))?;
    Ok(true)
}

/// The sender of a stored account, with its password resolved.
pub(crate) fn smtp_config(
    account: MailAccount,
    environment: &BTreeMap<String, String>,
    keyring: &dyn KeyringBackend,
) -> Result<SmtpConfig, String> {
    let password = match &account.password_ref {
        Some(reference) => SecretResolver::with_environment(OsSecretBackend, environment.clone())
            .resolve(reference)
            .map_err(|error| format!("email: cannot resolve SMTP password: {error}"))?,
        None => keyring
            .get(
                KEYRING_SERVICE,
                &keyring_account(&account.username, &account.host),
            )
            .map_err(|_| "email: cannot read the SMTP password from the keychain".to_owned())?
            .ok_or_else(|| {
                "email: the keychain holds no password for the mail account; run 'symeraseme mail-account set --password-stdin' or enter it in the app's Settings"
                    .to_owned()
            })?,
    };
    if password.is_empty() {
        return Err("email: the SMTP password reference resolves to nothing".to_owned());
    }
    Ok(SmtpConfig {
        host: account.host,
        port: account.port,
        username: account.username,
        password,
        use_tls: account.use_tls,
        from: account.from,
        timeout: Duration::ZERO,
        oauth2: None,
    })
}

/// What `mail-account show` reports. It holds no secret and no reference.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AccountView {
    /// `environment`, `account` or `none`.
    pub source: &'static str,
    pub host: Option<String>,
    pub port: Option<i64>,
    /// `tls` (from the first byte), `starttls` or `none`.
    pub encryption: Option<&'static str>,
    pub username: Option<String>,
    pub from: Option<String>,
    /// `keychain`, `reference` or `environment`: where the password is kept.
    pub password: Option<&'static str>,
}

fn encryption(port: i64, use_tls: bool) -> &'static str {
    match (use_tls, port) {
        (false, _) => "none",
        (true, 465) => "tls",
        (true, _) => "starttls",
    }
}

/// The settings that sending would use. Reads neither the keyring nor any
/// secret reference.
pub fn view(environment: &BTreeMap<String, String>, path: &Path) -> Result<AccountView, String> {
    let set = |name: &str| environment.get(name).filter(|value| !value.is_empty());
    if set(SMTP_HOST_ENV).is_some() {
        // Without the password variable nothing is resolved.
        let mut unresolved = environment.clone();
        unresolved.remove(SMTP_PASSWORD_ENV);
        let config = load_smtp_config_with(&unresolved)?.ok_or("SMTP is not configured")?;
        let from = set(SMTP_FROM_ENV).or_else(|| set(SMTP_USER_ENV)).cloned();
        return Ok(AccountView {
            source: "environment",
            encryption: Some(encryption(config.port, config.use_tls)),
            host: Some(config.host),
            port: Some(config.port),
            username: set(SMTP_USER_ENV).cloned(),
            from,
            password: set(SMTP_PASSWORD_ENV).map(|_| "environment"),
        });
    }
    Ok(match read_account(path)? {
        Some(account) => AccountView {
            source: "account",
            encryption: Some(encryption(account.port, account.use_tls)),
            host: Some(account.host),
            port: Some(account.port),
            username: Some(account.username),
            from: Some(account.from),
            password: Some(if account.password_ref.is_some() {
                "reference"
            } else {
                "keychain"
            }),
        },
        None => AccountView {
            source: "none",
            host: None,
            port: None,
            encryption: None,
            username: None,
            from: None,
            password: None,
        },
    })
}

/// The answer of `mail-account test`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TestReport {
    pub sent: bool,
    pub to: String,
    /// `auth`, `unreachable`, `tls`, `sender`, `timeout` or `other`.
    pub reason: Option<&'static str>,
    pub detail: String,
}

/// Sends one short message from the account to its own sender address.
pub fn send_test_mail(config: SmtpConfig, now: OffsetDateTime) -> Result<TestReport, String> {
    let message = EmailMessage {
        to: config.from.clone(),
        subject: "Symaira EraseMe test mail".to_owned(),
        body: "This test mail shows that Symaira EraseMe can send with your mail account.\nNothing was sent to anyone else.\n"
            .to_owned(),
        cc: String::new(),
        bcc: String::new(),
    };
    let (raw, _) = build_mime_at(&message, &config.from, now, UtcOffset::UTC, "")
        .map_err(|error| error.to_string())?;
    let (host, port, to) = (config.host.clone(), config.port, config.from.clone());
    let outcome =
        NetSmtpTransport::new(config).send_reporting_stage(recipients(&message).as_deref(), &raw);
    let (reason, detail) = match outcome {
        Ok(()) => (None, "The server accepted the test mail.".to_owned()),
        Err((stage, error)) => {
            let reason = failure_reason(stage, &error);
            let plain = match reason {
                "auth" => "The server rejected the user name or password. Several providers need an app password instead of the account password.".to_owned(),
                "unreachable" => format!("The server {host} on port {port} cannot be reached. Check the server name, the port and your connection."),
                "tls" => format!("No secure connection to {host} on port {port} could be set up."),
                "sender" => format!("The server does not accept {to} as sender."),
                "timeout" => format!("The server {host} on port {port} did not answer in time."),
                _ => "The server did not accept the test mail.".to_owned(),
            };
            (Some(reason), format!("{plain} Server answer: {error}"))
        }
    };
    Ok(TestReport {
        sent: reason.is_none(),
        to,
        reason,
        detail,
    })
}

/// Sorts a failed transaction into the reasons the app explains.
fn failure_reason(stage: SmtpStage, error: &str) -> &'static str {
    let timed_out = [
        "timed out",
        "temporarily unavailable",
        "os error 10060",
        "did not properly respond",
    ]
    .iter()
    .any(|text| error.contains(text));
    let code = error.get(..3).and_then(|code| code.parse::<u16>().ok());
    if matches!(code, Some(530 | 534 | 535)) {
        "auth"
    } else if timed_out {
        "timeout"
    } else {
        match stage {
            SmtpStage::Connect => "unreachable",
            // A server that answers with a code is reachable and encrypted.
            SmtpStage::Tls if code.is_none() => "tls",
            SmtpStage::Auth if error == "unencrypted connection" => "tls",
            SmtpStage::Sender if code.is_some() => "sender",
            _ => "other",
        }
    }
}

fn is_reference(value: &str) -> bool {
    [SYMVAULT_PREFIX, VAULT_PREFIX, ENV_PREFIX, KEYCHAIN_PREFIX]
        .iter()
        .any(|prefix| {
            value
                .strip_prefix(prefix)
                .is_some_and(|rest| !rest.is_empty())
        })
}

fn valid_line(value: &str) -> bool {
    !value.is_empty() && !value.contains(['\r', '\n', '\0'])
}

fn is_loopback(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

/// Go accepts the address only when `mail.ParseAddress` round-trips it
/// unchanged: a bare dot-atom local part, `@`, and a dot-atom or bracketed
/// domain literal. Display names and quoted local parts never round-trip.
pub fn is_plain_address(email: &str) -> bool {
    let Some((local, domain)) = email.rsplit_once('@') else {
        return false;
    };
    if !is_dot_atom(local) {
        return false;
    }
    if let Some(literal) = domain.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
        return !literal.is_empty()
            && literal
                .chars()
                .all(|c| c > ' ' && c != '[' && c != ']' && c != '\\' && c != '\u{7f}');
    }
    is_dot_atom(domain)
}

fn is_dot_atom(value: &str) -> bool {
    !value.is_empty()
        && value.split('.').all(|atom| {
            !atom.is_empty()
                && atom.chars().all(|c| {
                    c.is_ascii_alphanumeric() || "!#$%&'*+-/=?^_`{|}~".contains(c) || !c.is_ascii()
                })
        })
}
