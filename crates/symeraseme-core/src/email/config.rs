//! IMAP configuration from `IMAP_*` variables. Ported from
//! `internal/email/config.go`, including the rule that a resolved OAuth2 token
//! suppresses password resolution (the raw value is still carried).
//!
//! The loader takes the environment explicitly so callers and parity tests
//! measure the same code, and [`load_imap_config_with_options`] is the
//! process-environment wrapper production uses.

use crate::config::ConfigContext;
use crate::email::account::{self, account_path, read_account};
use crate::email::smtp::SmtpConfig;
use crate::email::types::{ImapConfig, OAuth2Token};
use crate::identity::{KeyringBackend, OsKeyring, OsSecretBackend, SecretResolver};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

/// Explicit transport overrides. An OAuth2 override is resolved before any
/// password and never falls back to its environment token.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImapConfigOptions {
    pub oauth2_access_token: Option<String>,
    pub oauth2_username: Option<String>,
}

/// Why nothing can be sent when [`load_smtp_config`] finds no host.
pub const SMTP_NOT_CONFIGURED: &str = "SMTP is not configured: run 'symeraseme mail-account set' or enter the mail account in the app's Settings, or set SYMERASEME_SMTP_HOST, SYMERASEME_SMTP_USER and SYMERASEME_SMTP_PASSWORD (a symvault:// reference works)";

pub const PASSWORD_ENV: &str = "IMAP_PASSWORD";
pub const OAUTH2_ENV: &str = "IMAP_OAUTH2_ACCESS_TOKEN";
pub const DEFAULT_IMAP_HOST: &str = "imap.gmail.com";
pub const DEFAULT_IMAP_PORT: i64 = 993;

/// Reads the process environment. Prefer [`load_imap_config_with`] where the
/// environment is already known.
pub fn load_imap_config_with_options(options: ImapConfigOptions) -> Result<ImapConfig, String> {
    load_imap_config_with(options, &process_environment())
}

pub fn process_environment() -> BTreeMap<String, String> {
    std::env::vars().collect()
}

pub fn load_imap_config_with(
    options: ImapConfigOptions,
    environment: &BTreeMap<String, String>,
) -> Result<ImapConfig, String> {
    let port = env_port("IMAP_PORT", DEFAULT_IMAP_PORT, environment)?;
    let username = env_value("IMAP_USERNAME", environment).unwrap_or_default();
    let mut oauth_username = env_value("IMAP_OAUTH2_USERNAME", environment).unwrap_or_default();
    if oauth_username.is_empty() {
        oauth_username = username.clone();
    }
    if let Some(explicit) = options
        .oauth2_username
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        oauth_username = explicit.to_string();
    }

    let mut access_token = env_value(OAUTH2_ENV, environment).unwrap_or_default();
    let mut explicit_token = false;
    if let Some(explicit) = options
        .oauth2_access_token
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        access_token = explicit.to_string();
        explicit_token = true;
    }
    let oauth2 =
        resolve_imap_oauth2_from(&access_token, &oauth_username, explicit_token, environment)?;

    let mut password = env_value(PASSWORD_ENV, environment).unwrap_or_default();
    if oauth2.is_none() && !password.is_empty() {
        let mut resolver = SecretResolver::with_environment(OsSecretBackend, environment.clone());
        resolver.set_env_fallback(PASSWORD_ENV);
        resolver.set_keyring_service("symeraseme-imap");
        resolver.set_keyring_username(PASSWORD_ENV);
        password = resolver
            .resolve(&password)
            .map_err(|error| format!("email: cannot resolve IMAP password: {error}"))?;
    }

    Ok(ImapConfig {
        host: env_default("IMAP_HOST", DEFAULT_IMAP_HOST, environment),
        port,
        username,
        password,
        use_tls: env_bool("IMAP_SSL", true, environment),
        folder: env_default("IMAP_FOLDER", "INBOX", environment),
        since_days: env_int("IMAP_SINCE_DAYS", 14, environment),
        max_messages: env_int("IMAP_MAX_MESSAGES", 50, environment),
        oauth2,
        // Go's LoadIMAPConfig leaves both at their zero values: it reads no
        // environment variable for them, and the transport applies its own
        // 30-second default when the timeout is unset.
        timeout_seconds: 0,
        allow_insecure_cleartext_auth: false,
    })
}

/// Outbound SMTP settings, named as in `.env.example`.
pub const SMTP_HOST_ENV: &str = "SYMERASEME_SMTP_HOST";
pub const SMTP_PORT_ENV: &str = "SYMERASEME_SMTP_PORT";
pub const SMTP_USER_ENV: &str = "SYMERASEME_SMTP_USER";
pub const SMTP_PASSWORD_ENV: &str = "SYMERASEME_SMTP_PASSWORD";
pub const SMTP_FROM_ENV: &str = "SYMERASEME_SMTP_FROM";
pub const SMTP_TLS_ENV: &str = "SYMERASEME_SMTP_TLS";

/// The sender that this process uses, see [`load_smtp_config_for`]. It is read
/// on every call, so a running server sees a changed mail account.
pub fn load_smtp_config() -> Result<Option<SmtpConfig>, String> {
    let environment = process_environment();
    let home = environment.get("HOME").cloned().unwrap_or_default();
    let current = std::env::current_dir().unwrap_or_default();
    load_smtp_config_for(&ConfigContext::new(home, current, environment))
}

/// [`load_smtp_config_from`] with the account of the context's data directory
/// and the OS keyring.
pub fn load_smtp_config_for(context: &ConfigContext) -> Result<Option<SmtpConfig>, String> {
    // The variables decide alone, so a broken data directory cannot matter.
    if !env_default(SMTP_HOST_ENV, "", &context.environment).is_empty() {
        return load_smtp_config_with(&context.environment);
    }
    load_smtp_config_from(&context.environment, &account_path(context)?, &OsKeyring)
}

/// With `SYMERASEME_SMTP_HOST` set, the variables decide alone. Otherwise the
/// account file at `account_file` decides alone, and without one the result is
/// `Ok(None)`. Parts of the two sources are never mixed.
pub fn load_smtp_config_from(
    environment: &BTreeMap<String, String>,
    account_file: &Path,
    keyring: &dyn KeyringBackend,
) -> Result<Option<SmtpConfig>, String> {
    if !env_default(SMTP_HOST_ENV, "", environment).is_empty() {
        return load_smtp_config_with(environment);
    }
    read_account(account_file)?
        .map(|account| account::smtp_config(account, environment, keyring))
        .transpose()
}

/// Reads the SMTP sender from `SYMERASEME_SMTP_*` alone. Sending is opt-in:
/// without a host the result is `Ok(None)` and nothing can be sent. The password may be
/// a secret reference (`symvault://`, `keychain://`, `env://`); it is resolved
/// here and never logged. STARTTLS is on unless `SYMERASEME_SMTP_TLS` turns it
/// off, and the transport refuses to authenticate in clear text to a remote
/// host either way.
pub fn load_smtp_config_with(
    environment: &BTreeMap<String, String>,
) -> Result<Option<SmtpConfig>, String> {
    let host = env_default(SMTP_HOST_ENV, "", environment);
    if host.is_empty() {
        return Ok(None);
    }
    let port = env_port(SMTP_PORT_ENV, 587, environment)?;
    let username = env_value(SMTP_USER_ENV, environment).unwrap_or_default();
    let from = env_default(SMTP_FROM_ENV, &username, environment);
    if from.is_empty() {
        return Err(format!(
            "email: {SMTP_FROM_ENV} or {SMTP_USER_ENV} must name the sender address"
        ));
    }
    let reference = env_value(SMTP_PASSWORD_ENV, environment).unwrap_or_default();
    let password = if reference.is_empty() {
        String::new()
    } else {
        let mut resolver = SecretResolver::with_environment(OsSecretBackend, environment.clone());
        resolver.set_keyring_service("symeraseme-smtp");
        if !username.is_empty() {
            resolver.set_keyring_username(username.clone());
        }
        resolver
            .resolve(&reference)
            .map_err(|error| format!("email: cannot resolve SMTP password: {error}"))?
    };
    Ok(Some(SmtpConfig {
        host,
        port,
        username,
        password,
        use_tls: env_bool(SMTP_TLS_ENV, true, environment),
        from,
        timeout: Duration::ZERO,
        oauth2: None,
    }))
}

/// A secret reference resolves through the shared resolver; a literal token is
/// accepted for compatibility. An explicit argument never falls back to the
/// environment token.
fn resolve_imap_oauth2_from(
    access_token: &str,
    username: &str,
    explicit_token: bool,
    environment: &BTreeMap<String, String>,
) -> Result<Option<OAuth2Token>, String> {
    if access_token.is_empty() {
        return Ok(None);
    }
    let mut resolver = SecretResolver::with_environment(OsSecretBackend, environment.clone());
    resolver.set_keyring_service("symeraseme-oauth2");
    resolver.set_keyring_username(format!("oauth2:{username}:access_token"));
    if !explicit_token {
        resolver.set_env_fallback(OAUTH2_ENV);
    }
    let resolved = resolver
        .resolve(access_token)
        .map_err(|error| format!("email: cannot resolve IMAP OAuth2 access token: {error}"))?;
    if resolved.is_empty() {
        return Err("email: cannot resolve IMAP OAuth2 access token: empty value".to_string());
    }
    Ok(Some(OAuth2Token {
        username: username.to_string(),
        access_token: resolved,
    }))
}

/// The OAuth2 SASL payload. It embeds the token, so it is a secret too.
pub fn xoauth2_payload(username: &str, token: &str) -> String {
    format!("user={username}\u{1}auth=Bearer {token}\u{1}\u{1}")
}

fn env_value(name: &str, environment: &BTreeMap<String, String>) -> Option<String> {
    environment.get(name).cloned()
}

fn env_default(name: &str, fallback: &str, environment: &BTreeMap<String, String>) -> String {
    match environment.get(name).filter(|value| !value.is_empty()) {
        Some(value) => value.clone(),
        None => fallback.to_string(),
    }
}

fn env_bool(name: &str, fallback: bool, environment: &BTreeMap<String, String>) -> bool {
    let Some(value) = environment.get(name) else {
        return fallback;
    };
    match value.trim().to_lowercase().as_str() {
        "" => fallback,
        "1" | "true" | "yes" | "on" => true,
        "0" | "false" | "no" | "off" => false,
        _ => fallback,
    }
}

fn env_int(name: &str, fallback: i64, environment: &BTreeMap<String, String>) -> i64 {
    match environment.get(name).map(|value| value.parse::<i64>()) {
        Some(Ok(value)) if value >= 0 => value,
        _ => fallback,
    }
}

fn env_port(
    name: &str,
    fallback: i64,
    environment: &BTreeMap<String, String>,
) -> Result<i64, String> {
    let Some(value) = environment.get(name).filter(|value| !value.is_empty()) else {
        return Ok(fallback);
    };
    match value.parse::<i64>() {
        Ok(port) if (1..=65535).contains(&port) => Ok(port),
        _ => Err(format!("email: {name} must be a valid TCP port")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn smtp_is_unconfigured_without_a_host() {
        let config = load_smtp_config_with(&environment(&[(SMTP_USER_ENV, "me@example.test")]));
        assert!(config.unwrap().is_none());
    }

    #[test]
    fn smtp_defaults_to_starttls_on_587_and_the_user_as_sender() {
        let config = load_smtp_config_with(&environment(&[
            (SMTP_HOST_ENV, "smtp.example.test"),
            (SMTP_USER_ENV, "me@example.test"),
            (SMTP_PASSWORD_ENV, "literal-secret"),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(config.host, "smtp.example.test");
        assert_eq!(config.port, 587);
        assert!(config.use_tls);
        assert_eq!(config.username, "me@example.test");
        assert_eq!(config.from, "me@example.test");
        assert_eq!(config.password, "literal-secret");
    }

    #[test]
    fn smtp_password_reference_is_resolved_and_overrides_apply() {
        let config = load_smtp_config_with(&environment(&[
            (SMTP_HOST_ENV, "127.0.0.1"),
            (SMTP_PORT_ENV, "2525"),
            (SMTP_USER_ENV, "login"),
            (SMTP_FROM_ENV, "sender@example.test"),
            (SMTP_PASSWORD_ENV, "env://OTHER_SECRET"),
            ("OTHER_SECRET", "resolved-secret"),
            (SMTP_TLS_ENV, "0"),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(config.port, 2525);
        assert!(!config.use_tls);
        assert_eq!(config.from, "sender@example.test");
        assert_eq!(config.password, "resolved-secret");
    }

    #[test]
    fn smtp_errors_name_the_setting_and_never_the_secret() {
        let missing_sender =
            load_smtp_config_with(&environment(&[(SMTP_HOST_ENV, "smtp.example.test")]))
                .unwrap_err();
        assert!(missing_sender.contains(SMTP_FROM_ENV), "{missing_sender}");

        let bad_port = load_smtp_config_with(&environment(&[
            (SMTP_HOST_ENV, "smtp.example.test"),
            (SMTP_USER_ENV, "me@example.test"),
            (SMTP_PORT_ENV, "70000"),
        ]))
        .unwrap_err();
        assert!(bad_port.contains(SMTP_PORT_ENV), "{bad_port}");

        let unresolved = load_smtp_config_with(&environment(&[
            (SMTP_HOST_ENV, "smtp.example.test"),
            (SMTP_USER_ENV, "me@example.test"),
            (SMTP_PASSWORD_ENV, "env://UNSET_SMTP_SECRET"),
        ]))
        .unwrap_err();
        assert!(unresolved.starts_with("email: cannot resolve SMTP password"));
        assert!(unresolved.contains("UNSET_SMTP_SECRET"));
    }
}
