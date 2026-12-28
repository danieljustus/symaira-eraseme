//! Configuration precedence and storage-path resolution.
//!
//! The loader is intentionally context-based: callers provide the home
//! directory, current directory, and environment instead of making the core
//! library depend on process-global state. This keeps configuration tests
//! deterministic and leaves process integration to a later CLI slice.

use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use toml::Value;

const DEFAULT_DATA_DIR: &str = "~/.local/share/symeraseme";
const DEFAULT_PORT: i32 = 8000;
const CONFIG_DIR: &str = "symeraseme";
const CONFIG_FILE: &str = "config.toml";
const PROJECT_FILE: &str = ".symeraseme.toml";
const PROJECT_CONSENT: &str = "SYMERASEME_PROJECT_CONFIG";
const DATABASE_FILE: &str = "symeraseme.db";

/// Inputs used by [`load`] and [`resolve_storage`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConfigContext {
    pub home_dir: PathBuf,
    pub current_dir: PathBuf,
    pub environment: BTreeMap<String, String>,
}

impl ConfigContext {
    /// Creates a context from explicit home, current-directory, and env data.
    pub fn new(
        home_dir: impl Into<PathBuf>,
        current_dir: impl Into<PathBuf>,
        environment: BTreeMap<String, String>,
    ) -> Self {
        Self {
            home_dir: home_dir.into(),
            current_dir: current_dir.into(),
            environment,
        }
    }
}

/// Effective persistent configuration.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Config {
    pub data_dir: String,
    pub db_dir: String,
    pub encrypt_db: bool,
    /// Whether a file or variable set `encrypt_db`; the default decides nothing.
    #[serde(skip)]
    pub encrypt_db_set: bool,
    pub port: i32,
    pub allow_remote: bool,
}

impl Config {
    /// Returns the documented defaults.
    pub fn defaults() -> Self {
        defaults()
    }

    /// Loads this configuration using an explicit context.
    pub fn load(context: &ConfigContext) -> Result<Self, ConfigError> {
        load(context)
    }

    /// Resolves the effective storage paths using an explicit context.
    pub fn resolve_storage(context: &ConfigContext) -> Result<Storage, ConfigError> {
        resolve_storage(context)
    }
}

/// Validated absolute storage configuration.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Storage {
    pub data_dir: PathBuf,
    pub db_dir: PathBuf,
    pub db_path: PathBuf,
    pub temp_dir: PathBuf,
    /// The explicit setting. Without one a database keeps the mode it has.
    pub encrypt_db: Option<bool>,
}

/// A configuration failure with an optional supported-field classification.
#[derive(Debug)]
pub enum ConfigError {
    Context(&'static str),
    Io {
        scope: &'static str,
    },
    Parse {
        scope: &'static str,
    },
    Field {
        scope: &'static str,
        field: &'static str,
        message: &'static str,
    },
    Validation {
        field: &'static str,
        message: &'static str,
    },
}

impl ConfigError {
    /// Returns the supported configuration field associated with this error.
    pub fn field(&self) -> Option<&'static str> {
        match self {
            Self::Field { field, .. } | Self::Validation { field, .. } => Some(field),
            Self::Context(_) | Self::Io { .. } | Self::Parse { .. } => None,
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Context(message) => write!(formatter, "configuration context: {message}"),
            Self::Io { scope } => write!(formatter, "{scope} configuration could not be read"),
            Self::Parse { scope } => write!(formatter, "{scope} configuration is malformed TOML"),
            Self::Field {
                scope,
                field,
                message,
            } => write!(
                formatter,
                "{scope} configuration field {field:?}: {message}"
            ),
            Self::Validation { field, message } => {
                write!(formatter, "configuration field {field:?}: {message}")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

/// Returns the documented persistent configuration.
pub fn defaults() -> Config {
    Config {
        data_dir: DEFAULT_DATA_DIR.to_owned(),
        db_dir: String::new(),
        encrypt_db: false,
        encrypt_db_set: false,
        port: DEFAULT_PORT,
        allow_remote: false,
    }
}

/// Loads configuration in the order defaults, global file, project file, env.
/// The project file counts only with consent, see [`skipped_project_file`].
pub fn load(context: &ConfigContext) -> Result<Config, ConfigError> {
    validate_context(context)?;
    let mut config = defaults();

    let global_path = global_config_path(context);
    merge_file(&mut config, &global_path, "global")?;

    // The working directory may be somebody else's checkout. Its file could move
    // the database or switch its encryption off.
    if project_consent(context)? == Some(true) {
        let project_path = context.current_dir.join(PROJECT_FILE);
        merge_file(&mut config, &project_path, "project")?;
    }

    apply_environment(&mut config, context)?;
    validate_config(&config)?;
    Ok(config)
}

/// The user's decision about the project file, `None` as long as there is none.
fn project_consent(context: &ConfigContext) -> Result<Option<bool>, ConfigError> {
    match context.environment.get(PROJECT_CONSENT) {
        Some(value) if !value.is_empty() => parse_bool(&Value::String(value.clone()))
            .map(Some)
            .map_err(|message| ConfigError::Field {
                scope: PROJECT_CONSENT,
                field: "project_config",
                message,
            }),
        _ => Ok(None),
    }
}

/// The note for a project file that is skipped because nobody decided about it.
pub fn skipped_project_file(context: &ConfigContext) -> Option<String> {
    let skipped = matches!(project_consent(context), Ok(None))
        && context.current_dir.join(PROJECT_FILE).exists();
    skipped.then(|| {
        format!(
            "note: ignoring {PROJECT_FILE} in this directory; if it is yours, set {PROJECT_CONSENT}=true to use it"
        )
    })
}

/// Resolves all persistent paths and a user-scoped encrypted temp directory.
pub fn resolve_storage(context: &ConfigContext) -> Result<Storage, ConfigError> {
    let config = load(context)?;
    let data_dir = resolve_path(&config.data_dir, "data_dir", context)?;
    let db_dir = if config.db_dir.is_empty() {
        data_dir.clone()
    } else {
        resolve_path(&config.db_dir, "db_dir", context)?
    };
    let temp_dir = default_encrypted_temp_dir(context)?;

    Ok(Storage {
        db_path: db_dir.join(DATABASE_FILE),
        data_dir,
        db_dir,
        temp_dir,
        encrypt_db: config.encrypt_db_set.then_some(config.encrypt_db),
    })
}

/// Returns the user-scoped directory used for encrypted database copies.
pub fn default_encrypted_temp_dir(context: &ConfigContext) -> Result<PathBuf, ConfigError> {
    validate_context(context)?;
    let cache_root = user_cache_dir(context)?;
    Ok(clean_absolute(
        &cache_root.join(CONFIG_DIR).join("database"),
    ))
}

fn validate_context(context: &ConfigContext) -> Result<(), ConfigError> {
    if context.home_dir.as_os_str().is_empty() || !context.home_dir.is_absolute() {
        return Err(ConfigError::Context("home directory must be absolute"));
    }
    if context.current_dir.as_os_str().is_empty() || !context.current_dir.is_absolute() {
        return Err(ConfigError::Context("current directory must be absolute"));
    }
    if context.home_dir.to_string_lossy().contains('\0')
        || context.current_dir.to_string_lossy().contains('\0')
    {
        return Err(ConfigError::Context(
            "directories must not contain NUL bytes",
        ));
    }
    Ok(())
}

fn global_config_path(context: &ConfigContext) -> PathBuf {
    match context.environment.get("XDG_CONFIG_HOME") {
        Some(path) if !path.is_empty() && Path::new(path).is_absolute() => {
            PathBuf::from(path).join(CONFIG_DIR).join(CONFIG_FILE)
        }
        _ => context
            .home_dir
            .join(".config")
            .join(CONFIG_DIR)
            .join(CONFIG_FILE),
    }
}

fn merge_file(config: &mut Config, path: &Path, scope: &'static str) -> Result<(), ConfigError> {
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(ConfigError::Io { scope }),
    };
    let document = toml::from_str::<Value>(&contents).map_err(|_| ConfigError::Parse { scope })?;
    let Some(table) = document.as_table() else {
        return Err(ConfigError::Parse { scope });
    };

    for (key, value) in table {
        if is_supported_key(key) {
            apply_value(config, key, value, scope)?;
        }
    }
    Ok(())
}

fn apply_environment(config: &mut Config, context: &ConfigContext) -> Result<(), ConfigError> {
    const ENV_FIELDS: [(&str, &str); 5] = [
        ("SYMERASEME_DATA_DIR", "data_dir"),
        ("SYMERASEME_DB_DIR", "db_dir"),
        ("SYMERASEME_ENCRYPT_DB", "encrypt_db"),
        ("SYMERASEME_PORT", "port"),
        ("SYMERASEME_ALLOW_REMOTE", "allow_remote"),
    ];

    for (environment_name, field) in ENV_FIELDS {
        let Some(value) = context.environment.get(environment_name) else {
            continue;
        };
        if value.is_empty() {
            continue;
        }
        apply_value(config, field, &Value::String(value.clone()), "environment").map_err(
            |error| match error {
                ConfigError::Field { field, message, .. } => ConfigError::Field {
                    scope: environment_name,
                    field,
                    message,
                },
                other => other,
            },
        )?;
    }
    Ok(())
}

fn is_supported_key(key: &str) -> bool {
    matches!(
        key,
        "data_dir" | "db_dir" | "encrypt_db" | "port" | "allow_remote"
    )
}

fn apply_value(
    config: &mut Config,
    key: &str,
    value: &Value,
    scope: &'static str,
) -> Result<(), ConfigError> {
    match key {
        "data_dir" | "db_dir" => {
            let Value::String(value) = value else {
                return Err(field_error(scope, key, "must be a string"));
            };
            if value.trim().is_empty() {
                return Err(field_error(scope, key, "must not be empty"));
            }
            if key == "data_dir" {
                config.data_dir = value.clone();
            } else {
                config.db_dir = value.clone();
            }
        }
        "encrypt_db" | "allow_remote" => {
            let parsed = parse_bool(value).map_err(|message| field_error(scope, key, message))?;
            if key == "encrypt_db" {
                config.encrypt_db = parsed;
                config.encrypt_db_set = true;
            } else {
                config.allow_remote = parsed;
            }
        }
        "port" => {
            config.port = parse_int(value).map_err(|message| field_error(scope, key, message))?;
        }
        _ => return Err(field_error(scope, key, "unknown field")),
    }
    Ok(())
}

fn field_error(scope: &'static str, field: &str, message: &'static str) -> ConfigError {
    let field = match field {
        "data_dir" => "data_dir",
        "db_dir" => "db_dir",
        "encrypt_db" => "encrypt_db",
        "port" => "port",
        "allow_remote" => "allow_remote",
        _ => "unknown",
    };
    ConfigError::Field {
        scope,
        field,
        message,
    }
}

fn parse_bool(value: &Value) -> Result<bool, &'static str> {
    match value {
        Value::Boolean(value) => Ok(*value),
        Value::Integer(value) => match value {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err("integer boolean must be 0 or 1"),
        },
        Value::String(value) => match value.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Ok(true),
            "0" | "false" | "no" | "off" => Ok(false),
            _ => Err("boolean must be true/false, yes/no, on/off, or 1/0"),
        },
        _ => Err("must be a boolean"),
    }
}

fn parse_int(value: &Value) -> Result<i32, &'static str> {
    let parsed = match value {
        Value::Integer(value) => *value,
        Value::String(value) => value
            .trim()
            .parse::<i64>()
            .map_err(|_| "must be an integer")?,
        _ => return Err("must be an integer"),
    };
    i32::try_from(parsed).map_err(|_| "must be an integer")
}

fn validate_config(config: &Config) -> Result<(), ConfigError> {
    if !(1..=65_535).contains(&config.port) {
        return Err(ConfigError::Validation {
            field: "port",
            message: "must be within 1..65535",
        });
    }
    validate_raw_path(&config.data_dir, "data_dir")?;
    if !config.db_dir.is_empty() {
        validate_raw_path(&config.db_dir, "db_dir")?;
    }
    Ok(())
}

fn validate_raw_path(raw: &str, field: &'static str) -> Result<(), ConfigError> {
    if raw.trim().is_empty() {
        return Err(ConfigError::Validation {
            field,
            message: "must not be empty",
        });
    }
    if raw.contains('\0') {
        return Err(ConfigError::Validation {
            field,
            message: "must not contain a NUL byte",
        });
    }
    Ok(())
}

fn resolve_path(
    raw: &str,
    field: &'static str,
    context: &ConfigContext,
) -> Result<PathBuf, ConfigError> {
    validate_raw_path(raw, field)?;
    let path = if raw == "~" {
        context.home_dir.clone()
    } else if let Some(rest) = raw.strip_prefix("~/") {
        context.home_dir.join(rest)
    } else {
        PathBuf::from(raw)
    };
    let path = if path.is_absolute() {
        path
    } else {
        context.current_dir.join(path)
    };
    Ok(clean_absolute(&path))
}

fn user_cache_dir(context: &ConfigContext) -> Result<PathBuf, ConfigError> {
    #[cfg(target_os = "macos")]
    {
        Ok(context.home_dir.join("Library").join("Caches"))
    }

    #[cfg(not(target_os = "macos"))]
    {
        if let Some(xdg_cache_home) = context.environment.get("XDG_CACHE_HOME")
            && !xdg_cache_home.is_empty()
            && Path::new(xdg_cache_home).is_absolute()
        {
            return Ok(PathBuf::from(xdg_cache_home));
        }
        Ok(context.home_dir.join(".cache"))
    }
}

fn clean_absolute(path: &Path) -> PathBuf {
    let mut cleaned = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => cleaned.push(prefix.as_os_str()),
            Component::RootDir => cleaned.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                let _ = cleaned.pop();
            }
            Component::Normal(part) => cleaned.push(part),
        }
    }
    cleaned
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_absolute_is_lexical() {
        let root = std::env::temp_dir().join("symeraseme-clean-root");
        assert_eq!(
            clean_absolute(&root.join("symeraseme/../data")),
            root.join("data")
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn native_cache_root_matches_macos_contract() {
        let root = std::env::temp_dir().join("symeraseme-native-cache-macos");
        let home = root.join("home");
        let context = ConfigContext::new(home.clone(), root, BTreeMap::new());
        assert_eq!(
            user_cache_dir(&context).unwrap(),
            home.join("Library/Caches")
        );
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn native_cache_root_matches_xdg_and_unix_fallback_contract() {
        let root = std::env::temp_dir().join("symeraseme-native-cache-unix");
        let home = root.join("home");
        let xdg = root.join("xdg-cache");
        let context = ConfigContext::new(
            home.clone(),
            root.clone(),
            BTreeMap::from([(
                "XDG_CACHE_HOME".to_owned(),
                xdg.to_string_lossy().into_owned(),
            )]),
        );
        assert_eq!(user_cache_dir(&context).unwrap(), xdg);

        let fallback = ConfigContext::new(home.clone(), root, BTreeMap::new());
        assert_eq!(user_cache_dir(&fallback).unwrap(), home.join(".cache"));
    }
}
