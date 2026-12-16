//! Read-only monitoring and footprint MCP tools (#1448-#1461).
//!
//! Reads project the real store through a private SQLite copy, so listing
//! assets or footprint data never creates monitor/footprint tables, seeds
//! profiles or changes data in the canonical store. Writes use the real store
//! and require explicit confirmation for every action. All footprint reads
//! force `summary: false`; no MCP tool performs a breach lookup.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Map, Value};
use symeraseme_core::footprint;
use symeraseme_core::identity::{ProfileError, load_profile};
use symeraseme_core::monitor::Monitor;
use symeraseme_core::storage::Store;

use super::envelope::sanitize_error;
use super::handler::{ContractHandler, ToolError};

static PROJECTION_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn error(message: impl ToString) -> ToolError {
    ToolError(sanitize_error(&message.to_string()))
}

fn tool_names(name: &str) -> bool {
    matches!(
        name,
        "monitor_assets_list"
            | "monitor_assets_update"
            | "monitor_alerts_list"
            | "monitor_alerts_show"
            | "monitor_alerts_update"
            | "footprint_overview"
            | "footprint_profiles_list"
            | "footprint_timeline"
    )
}

pub(crate) fn handles(name: &str) -> bool {
    tool_names(name)
}

fn arg_str<'a>(arguments: &'a Map<String, Value>, key: &str) -> &'a str {
    arguments.get(key).and_then(Value::as_str).unwrap_or("")
}

pub(crate) fn profile_emails(handler: &ContractHandler) -> Result<Vec<String>, ToolError> {
    let (paths, mut keys) = handler.identity_resolvers();
    match load_profile(Path::new(""), &paths, &mut keys) {
        Ok(profile) => Ok(profile.email_addresses),
        Err(ProfileError::NotFound) => Ok(Vec::new()),
        Err(profile_error) => Err(error(profile_error)),
    }
}

fn unix_now(handler: &ContractHandler) -> Result<i64, ToolError> {
    Ok(handler.recorded_instant()?.unix_timestamp())
}

/// A private temporary directory holding a SQLite copy of the store. Drop
/// removes it, including after errors.
struct ProjectionCopy {
    directory: PathBuf,
    database: PathBuf,
}

impl ProjectionCopy {
    fn empty() -> Result<Self, ToolError> {
        let base = std::env::temp_dir();
        for _ in 0..32 {
            let sequence = PROJECTION_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let directory = base.join(format!(
                "symeraseme-mcp-projection-{}-{sequence}",
                std::process::id()
            ));
            match std::fs::create_dir(&directory) {
                Ok(()) => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = std::fs::set_permissions(
                            &directory,
                            std::fs::Permissions::from_mode(0o700),
                        );
                    }
                    let database = directory.join("projection.db");
                    return Ok(Self {
                        directory,
                        database,
                    });
                }
                Err(io_error) if io_error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(io_error) => {
                    return Err(error(format!(
                        "cannot create private projection directory: {io_error}"
                    )));
                }
            }
        }
        Err(error(
            "cannot create private projection directory: name collision",
        ))
    }

    fn from_store(source: &Store) -> Result<Self, ToolError> {
        let base = std::env::temp_dir();
        let mut last_error = None;
        for _ in 0..32 {
            let sequence = PROJECTION_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let directory = base.join(format!(
                "symeraseme-mcp-projection-{}-{sequence}",
                std::process::id()
            ));
            match std::fs::create_dir(&directory) {
                Ok(()) => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = std::fs::set_permissions(
                            &directory,
                            std::fs::Permissions::from_mode(0o700),
                        );
                    }
                    let database = directory.join("projection.db");
                    let result = {
                        let path = database
                            .to_str()
                            .ok_or_else(|| error("projection path is not UTF-8"))?;
                        source
                            .connection()
                            .execute("VACUUM INTO ?1", [path])
                            .map_err(error)
                    };
                    match result {
                        Ok(_) => {
                            #[cfg(unix)]
                            {
                                use std::os::unix::fs::PermissionsExt;
                                if database.exists() {
                                    let _ = std::fs::set_permissions(
                                        &database,
                                        std::fs::Permissions::from_mode(0o600),
                                    );
                                }
                            }
                            return Ok(Self {
                                directory,
                                database,
                            });
                        }
                        Err(projection_error) => {
                            let _ = std::fs::remove_dir_all(&directory);
                            return Err(projection_error);
                        }
                    }
                }
                Err(io_error) if io_error.kind() == std::io::ErrorKind::AlreadyExists => {
                    last_error = Some(io_error);
                    continue;
                }
                Err(io_error) => {
                    return Err(error(format!(
                        "cannot create private projection directory: {io_error}"
                    )));
                }
            }
        }
        Err(error(format!(
            "cannot create private projection directory: {}",
            last_error
                .map(|io_error| io_error.to_string())
                .unwrap_or_else(|| "name collision".to_owned())
        )))
    }

    fn database(&self) -> &Path {
        &self.database
    }
}

impl Drop for ProjectionCopy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn finish_projection(
    copy: ProjectionCopy,
    store: Store,
    result: Result<Value, ToolError>,
) -> Result<Value, ToolError> {
    let close = store.close();
    drop(copy);
    match (result, close) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(operation_error), Ok(())) => Err(operation_error),
        (Ok(_), Err(close_error)) => Err(error(format!("eventstore: close: {close_error}"))),
        (Err(operation_error), Err(close_error)) => Err(error(format!(
            "{}; eventstore: close: {close_error}",
            operation_error
        ))),
    }
}

fn with_projection(
    handler: &ContractHandler,
    operation: impl FnOnce(&Store) -> Result<Value, ToolError>,
) -> Result<Value, ToolError> {
    let config = handler
        .config
        .as_ref()
        .ok_or_else(|| error("the store-backed tools need a configuration"))?;
    let storage = symeraseme_core::config::resolve_storage(config).map_err(error)?;
    if !storage.db_path.exists() {
        let copy = ProjectionCopy::empty()?;
        let store = Store::open(copy.database()).map_err(error)?;
        let result = operation(&store);
        return finish_projection(copy, store, result);
    }
    handler.with_open_store(|source| {
        let copy = ProjectionCopy::from_store(source)?;
        let store = Store::open(copy.database()).map_err(error)?;
        let result = operation(&store);
        finish_projection(copy, store, result)
    })
}

fn monitor_assets(
    handler: &ContractHandler,
    _arguments: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let emails = profile_emails(handler)?;
    with_projection(handler, |store| {
        let monitor = Monitor::open(store, &emails).map_err(error)?;
        monitor.assets().map_err(error)
    })
}

fn monitor_assets_update(
    handler: &ContractHandler,
    arguments: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let arguments = Value::Object(arguments.clone());
    Monitor::require_confirmation(&arguments).map_err(error)?;
    let emails = profile_emails(handler)?;
    handler.with_open_store(|store| {
        let monitor = Monitor::open(store, &emails).map_err(error)?;
        monitor.update(&arguments).map_err(error)
    })
}

fn monitor_alerts_list(
    handler: &ContractHandler,
    arguments: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let emails = profile_emails(handler)?;
    let state = arg_str(arguments, "state");
    let sort = arg_str(arguments, "sort");
    with_projection(handler, |store| {
        let monitor = Monitor::open(store, &emails).map_err(error)?;
        monitor.alerts(state, sort).map_err(error)
    })
}

fn monitor_alerts_show(
    handler: &ContractHandler,
    arguments: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let emails = profile_emails(handler)?;
    let id = arg_str(arguments, "id");
    with_projection(handler, |store| {
        let monitor = Monitor::open(store, &emails).map_err(error)?;
        monitor.show(id).map_err(error)
    })
}

fn monitor_alerts_update(
    handler: &ContractHandler,
    arguments: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let arguments = Value::Object(arguments.clone());
    Monitor::require_confirmation(&arguments).map_err(error)?;
    let emails = profile_emails(handler)?;
    let now = unix_now(handler)?;
    handler.with_open_store(|store| {
        let monitor = Monitor::open(store, &emails).map_err(error)?;
        monitor.update_alert(&arguments, now).map_err(error)
    })
}

fn monitor_alerts_all(store: &Store, emails: &[String]) -> Result<Vec<Value>, ToolError> {
    let monitor = Monitor::open(store, emails).map_err(error)?;
    let listed = monitor.alerts("", "date").map_err(error)?;
    Ok(listed["alerts"].as_array().cloned().unwrap_or_default())
}

fn footprint_read(
    handler: &ContractHandler,
    action: &str,
    arguments: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let emails = profile_emails(handler)?;
    let now = unix_now(handler)?;
    with_projection(handler, |store| {
        let alerts = monitor_alerts_all(store, &emails)?;
        let mut footprint_arguments = Map::new();
        // Never allow an MCP read to request a summary model call.
        footprint_arguments.insert("summary".to_owned(), Value::Bool(false));
        if let ("timeline", Some(kind)) = (action, arguments.get("type")) {
            footprint_arguments.insert("type".to_owned(), kind.clone());
        }
        let arguments = Value::Object(footprint_arguments);
        footprint::execute(store, action, &arguments, &alerts, now).map_err(error)
    })
}

pub(crate) fn call(
    handler: &ContractHandler,
    name: &str,
    arguments: &Map<String, Value>,
) -> Result<Value, ToolError> {
    match name {
        "monitor_assets_list" => monitor_assets(handler, arguments),
        "monitor_assets_update" => monitor_assets_update(handler, arguments),
        "monitor_alerts_list" => monitor_alerts_list(handler, arguments),
        "monitor_alerts_show" => monitor_alerts_show(handler, arguments),
        "monitor_alerts_update" => monitor_alerts_update(handler, arguments),
        "footprint_overview" => footprint_read(handler, "overview", arguments),
        "footprint_profiles_list" => footprint_read(handler, "list", arguments),
        "footprint_timeline" => footprint_read(handler, "timeline", arguments),
        _ => Err(ToolError(format!(
            "tool {name} is not implemented in this slice"
        ))),
    }
}

/// Dashboard projection added only to explicit non-compact responses. The
/// compact default stays byte-stable for historical comparisons and the
/// summary-only response stays minimal.
pub(crate) fn monitoring_projection(source: &Store, emails: &[String]) -> Result<Value, ToolError> {
    let copy = ProjectionCopy::from_store(source)?;
    let store = Store::open(copy.database()).map_err(error)?;
    let result = {
        let monitor = Monitor::open(&store, emails).map_err(error)?;
        monitor
            .assets()
            .map_err(error)
            .map(|assets| assets.get("monitoring").cloned().unwrap_or(Value::Null))
    };
    let close = store.close();
    drop(copy);
    match (result, close) {
        (Ok(monitoring), Ok(())) => Ok(monitoring),
        (Err(operation_error), Ok(())) => Err(operation_error),
        (Ok(_), Err(close_error)) => Err(error(format!("eventstore: close: {close_error}"))),
        (Err(operation_error), Err(close_error)) => Err(error(format!(
            "{}; eventstore: close: {close_error}",
            operation_error
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::handler::ToolHandler;
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::fs;
    use symeraseme_core::config::ConfigContext;
    use symeraseme_core::identity::{MASTER_KEY_ENV, Profile, encrypt_profile};
    use symeraseme_core::storage::{clear_master_key, open_encrypted, set_master_key};
    use time::OffsetDateTime;

    const KEY_BYTES: [u8; 32] = [0x42; 32];
    const KEY_HEX: &str = "4242424242424242424242424242424242424242424242424242424242424242";

    fn now() -> OffsetDateTime {
        symeraseme_core::timeutil::parse_rfc3339("2026-08-05T12:00:00+00:00").unwrap()
    }

    fn setup(root: &Path, profile: Option<Profile>) -> (std::path::PathBuf, ContractHandler) {
        let data = root.join("data");
        fs::create_dir_all(&data).unwrap();
        let store = Store::open(data.join("symeraseme.db")).unwrap();
        store.close().unwrap();
        if let Some(profile) = profile {
            let plain = serde_json::to_vec(&profile).unwrap();
            let encrypted = encrypt_profile(&plain, &KEY_BYTES).unwrap();
            fs::write(data.join("identity.encrypted"), encrypted).unwrap();
        }
        let mut environment = BTreeMap::new();
        environment.insert(
            "SYMERASEME_DATA_DIR".to_owned(),
            data.to_string_lossy().into_owned(),
        );
        environment.insert(MASTER_KEY_ENV.to_owned(), KEY_HEX.to_owned());
        let handler = ContractHandler::new(root).with_store(
            ConfigContext::new(root.to_path_buf(), root.to_path_buf(), environment),
            now(),
        );
        (data, handler)
    }

    fn profile() -> Profile {
        Profile {
            full_name: "Alice Example".to_owned(),
            email_addresses: vec!["alice@example.invalid".to_owned()],
            ..Profile::default()
        }
    }

    fn call(handler: &ContractHandler, name: &str, arguments: Value) -> Result<Value, ToolError> {
        let Value::Object(map) = arguments else {
            panic!("arguments must be an object");
        };
        handler.call(name, &map)
    }

    fn seed_alert(data: &Path) {
        let store = Store::open(data.join("symeraseme.db")).unwrap();
        let monitor = Monitor::open(&store, &["alice@example.invalid".to_owned()]).unwrap();
        let assets = monitor.assets().unwrap();
        let asset_id = assets["assets"][0]["id"].as_str().unwrap().to_owned();
        let finding = json!({
            "breach": "Example Breach",
            "domain": "example.invalid",
            "classes": ["Passwords"],
            "sources": ["xposedornot"],
            "records": 10,
            "breach_date": "2026-01-02",
            "description": "recorded example",
            "password_risk": "high"
        })
        .to_string();
        store
            .connection()
            .execute(
                "INSERT INTO monitor_alerts(id,asset_id,finding,discovered,resolved) VALUES(?1,?2,?3,100,NULL)",
                ["alert-1", asset_id.as_str(), finding.as_str()],
            )
            .unwrap();
        store.close().unwrap();
    }

    #[test]
    fn read_only_assets_and_footprint_never_persist_tables_or_seed_data() {
        let dir = tempfile::tempdir().unwrap();
        let (data, handler) = setup(dir.path(), Some(profile()));

        let listed = call(&handler, "monitor_assets_list", json!({})).unwrap();
        assert_eq!(listed["assets"].as_array().unwrap().len(), 1);
        assert_eq!(listed["assets"][0]["value"], "alice@example.invalid");
        assert_eq!(listed["assets"][0]["kind"], "email");
        assert_eq!(listed["assets"][0]["source"], "profile");
        assert_eq!(listed["assets"][0]["primary"], false);
        assert_eq!(listed["assets"][0]["enabled"], false);
        assert_eq!(listed["assets"][0]["unresolved"], 0);
        assert_eq!(listed["settings"]["enabled"], false);
        assert_eq!(listed["settings"]["email_notifications"], false);
        assert_eq!(listed["settings"]["mac_notifications"], false);
        assert_eq!(listed["settings"]["monthly"], false);
        assert_eq!(listed["monitoring"]["enabled"], false);
        assert_eq!(listed["monitoring"]["unresolved"], 0);
        assert_eq!(listed["monitoring"]["resolved"], 0);
        assert_eq!(listed["monitoring"]["by_kind"]["email"], 0);
        assert_eq!(listed["monitoring"]["by_kind"]["username"], 0);
        assert_eq!(listed["notifications"], json!([]));

        let store = Store::open(data.join("symeraseme.db")).unwrap();
        assert!(
            !store
                .connection()
                .table_exists(None, "monitor_assets")
                .unwrap()
        );
        assert!(
            !store
                .connection()
                .table_exists(None, "footprint_profiles")
                .unwrap()
        );
        drop(store);

        let overview = call(&handler, "footprint_overview", json!({})).unwrap();
        assert_eq!(overview["score"], 0);
        assert_eq!(overview["level"], "low");
        assert_eq!(overview["profiles"], json!([]));
        assert_eq!(overview["activity"], json!([]));
        assert_eq!(overview["timeline"], json!([]));
        assert_eq!(overview["locations"], json!([]));
        assert!(
            overview["report_html"]
                .as_str()
                .unwrap()
                .contains("Footprint")
        );
        let profiles = call(&handler, "footprint_profiles_list", json!({})).unwrap();
        assert_eq!(profiles, json!({"profiles": []}));
        let timeline = call(&handler, "footprint_timeline", json!({"type": "data_leak"})).unwrap();
        assert_eq!(timeline, json!({"timeline": []}));

        let store = Store::open(data.join("symeraseme.db")).unwrap();
        for table in [
            "monitor_assets",
            "monitor_alerts",
            "footprint_profiles",
            "footprint_activity",
            "monitor_tasks",
        ] {
            assert!(
                !store.connection().table_exists(None, table).unwrap(),
                "read-only MCP persisted {table}"
            );
        }
    }

    #[test]
    fn read_only_on_a_missing_store_does_not_create_the_database() {
        let dir = tempfile::tempdir().unwrap();
        let (data, handler) = setup(dir.path(), Some(profile()));
        fs::remove_file(data.join("symeraseme.db")).unwrap();
        let listed = call(&handler, "monitor_assets_list", json!({})).unwrap();
        assert_eq!(listed["assets"][0]["value"], "alice@example.invalid");
        let overview = call(&handler, "footprint_overview", json!({})).unwrap();
        assert_eq!(overview["score"], 0);
        assert!(
            !data.join("symeraseme.db").exists(),
            "read-only MCP created the canonical store"
        );
    }

    #[test]
    fn denied_writes_do_not_create_or_change_the_canonical_store() {
        let dir = tempfile::tempdir().unwrap();
        let (data, handler) = setup(dir.path(), None);
        let path = data.join("symeraseme.db");
        fs::remove_file(&path).unwrap();
        assert!(
            call(
                &handler,
                "monitor_assets_update",
                json!({"action": "add", "value": "added@example.invalid"})
            )
            .unwrap_err()
            .to_string()
            .contains("confirmation")
        );
        assert!(
            !path.exists(),
            "denied asset write created the canonical store"
        );
        assert!(
            call(
                &handler,
                "monitor_alerts_update",
                json!({"action": "resolve", "id": "alert-1"})
            )
            .unwrap_err()
            .to_string()
            .contains("confirmation")
        );
        assert!(
            !path.exists(),
            "denied alert write created the canonical store"
        );

        seed_alert(&data);
        let before = fs::read(&path).unwrap();
        assert!(
            call(
                &handler,
                "monitor_assets_update",
                json!({"action": "settings", "enabled": true})
            )
            .is_err()
        );
        assert!(
            call(
                &handler,
                "monitor_alerts_update",
                json!({"action": "resolve", "id": "alert-1"})
            )
            .is_err()
        );
        assert_eq!(
            fs::read(&path).unwrap(),
            before,
            "denied write changed the canonical store"
        );
    }

    #[test]
    fn every_write_requires_confirm_and_alerts_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let (data, handler) = setup(dir.path(), Some(profile()));

        assert!(
            call(
                &handler,
                "monitor_assets_update",
                json!({"action": "add", "value": "added@example.invalid"})
            )
            .unwrap_err()
            .to_string()
            .contains("confirmation")
        );
        assert!(
            call(
                &handler,
                "monitor_assets_update",
                json!({"action": "settings", "enabled": true})
            )
            .is_err()
        );
        let added = call(
            &handler,
            "monitor_assets_update",
            json!({"action": "add", "value": "added@example.invalid", "confirm": true}),
        )
        .unwrap();
        assert_eq!(added["assets"].as_array().unwrap().len(), 2);
        assert_eq!(added["assets"][1]["source"], "user");
        let added_id = added["assets"][1]["id"].as_str().unwrap().to_owned();
        let enabled = call(
            &handler,
            "monitor_assets_update",
            json!({"action": "enable", "id": added_id, "confirm": true}),
        )
        .unwrap();
        assert_eq!(enabled["assets"][1]["enabled"], true);
        let settings = call(
            &handler,
            "monitor_assets_update",
            json!({"action": "settings", "enabled": true, "mac_notifications": true, "confirm": true}),
        )
        .unwrap();
        assert_eq!(settings["settings"]["enabled"], true);
        assert_eq!(settings["settings"]["mac_notifications"], true);
        assert_eq!(settings["monitoring"]["enabled"], true);
        assert_eq!(settings["monitoring"]["by_kind"]["email"], 1);
        assert_eq!(settings["monitoring"]["unresolved"], 0);

        seed_alert(&data);
        let listed = call(
            &handler,
            "monitor_alerts_list",
            json!({"state": "unresolved", "sort": "risk"}),
        )
        .unwrap();
        assert_eq!(listed["unresolved"], 1);
        assert_eq!(listed["resolved"], 0);
        let alert = &listed["alerts"][0];
        for key in [
            "id",
            "asset_id",
            "address",
            "breach",
            "domain",
            "breach_date",
            "classes",
            "password_risk",
            "records",
            "description",
            "sources",
            "risk",
            "state",
            "discovered_at",
            "steps",
            "ready_to_resolve",
        ] {
            assert!(alert.get(key).is_some(), "alert missing {key}");
        }
        assert_eq!(alert["id"], "alert-1");
        assert_eq!(alert["address"], "alice@example.invalid");
        assert_eq!(alert["risk"], "high");
        assert_eq!(alert["state"], "unresolved");
        assert_eq!(alert["discovered_at"], 100);
        assert_eq!(alert["steps"].as_array().unwrap().len(), 4);

        let shown = call(&handler, "monitor_alerts_show", json!({"id": "alert-1"})).unwrap();
        assert_eq!(shown["id"], "alert-1");
        let path = data.join("symeraseme.db");
        let before = fs::read(&path).unwrap();
        let unchanged = call(&handler, "monitor_alerts_list", json!({})).unwrap();
        assert_eq!(unchanged["alerts"].as_array().unwrap().len(), 1);
        assert_eq!(
            fs::read(&path).unwrap(),
            before,
            "read-only alert list changed store bytes"
        );

        assert!(
            call(
                &handler,
                "monitor_alerts_update",
                json!({"action": "resolve", "id": "alert-1"})
            )
            .unwrap_err()
            .to_string()
            .contains("confirmation")
        );
        let resolved = call(
            &handler,
            "monitor_alerts_update",
            json!({"action": "resolve", "id": "alert-1", "note": "rotated", "confirm": true}),
        )
        .unwrap();
        assert_eq!(resolved["state"], "resolved");
        assert_eq!(resolved["resolved_at"], now().unix_timestamp());
        assert_eq!(
            resolved["history"].as_array().unwrap().last().unwrap()["action"],
            "resolve"
        );
        let reopened = call(
            &handler,
            "monitor_alerts_update",
            json!({"action": "reopen", "id": "alert-1", "confirm": true}),
        )
        .unwrap();
        assert_eq!(reopened["state"], "unresolved");
        assert!(reopened["resolved_at"].is_null());
        let tasks = call(
            &handler,
            "monitor_alerts_update",
            json!({"action": "create_tasks", "id": "alert-1", "confirm": true}),
        )
        .unwrap();
        assert_eq!(tasks["ready_to_resolve"], false);
        let store = Store::open(data.join("symeraseme.db")).unwrap();
        let count: i64 = store
            .connection()
            .query_row("SELECT count(*) FROM monitor_tasks", [], |row| row.get(0))
            .unwrap();
        drop(store);
        assert!(
            call(
                &handler,
                "monitor_alerts_update",
                json!({"action": "create_tasks", "id": "alert-1", "confirm": true})
            )
            .is_ok()
        );
        let store = Store::open(data.join("symeraseme.db")).unwrap();
        let after: i64 = store
            .connection()
            .query_row("SELECT count(*) FROM monitor_tasks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(after, count, "duplicate create_tasks rows");
    }

    #[test]
    fn footprint_reads_seed_alerts_only_in_the_private_projection() {
        let dir = tempfile::tempdir().unwrap();
        let (data, handler) = setup(dir.path(), Some(profile()));
        seed_alert(&data);
        let path = data.join("symeraseme.db");
        let before = fs::read(&path).unwrap();

        let overview = call(&handler, "footprint_overview", json!({"summary": true})).unwrap();
        assert!(!overview["profiles"].as_array().unwrap().is_empty());
        assert_eq!(
            overview["timeline"].as_array().unwrap()[0]["type"],
            "data_leak"
        );
        assert!(
            overview["report_html"]
                .as_str()
                .unwrap()
                .contains("Example Breach")
        );
        assert!(
            !overview["report_html"]
                .as_str()
                .unwrap()
                .contains("alice@example.invalid")
        );
        let profiles = call(&handler, "footprint_profiles_list", json!({})).unwrap();
        assert_eq!(profiles["profiles"][0]["state"], "likely_account");
        let timeline = call(&handler, "footprint_timeline", json!({"type": "data_leak"})).unwrap();
        assert_eq!(timeline["timeline"].as_array().unwrap().len(), 1);
        assert_eq!(timeline["timeline"][0]["type"], "data_leak");
        assert!(call(&handler, "footprint_timeline", json!({"type": "bogus"})).is_err());
        assert_eq!(
            fs::read(&path).unwrap(),
            before,
            "footprint read persisted projection data"
        );
        let store = Store::open(&path).unwrap();
        assert!(
            !store
                .connection()
                .table_exists(None, "footprint_profiles")
                .unwrap()
        );
    }

    #[test]
    fn encrypted_state_projection_and_dashboard_shape() {
        let _guard = MASTER_KEY_LOCK.lock().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (data, handler) = setup(dir.path(), Some(profile()));
        let path = data.join("symeraseme.db");

        // Seed through MCP, then verify the compact default dashboard remains
        // unchanged while an explicit non-compact response carries the same
        // monitoring summary fields as monitor_assets_list.
        let compact = call(&handler, "get_dashboard_data", json!({})).unwrap();
        assert!(compact.get("monitoring").is_none());
        let summary = call(
            &handler,
            "get_dashboard_data",
            json!({"summary_only": true, "limit": 0, "include_requests": true}),
        )
        .unwrap();
        assert!(summary.get("monitoring").is_none());
        let monitoring_only = call(
            &handler,
            "get_dashboard_data",
            json!({"include_monitoring": true}),
        )
        .unwrap();
        assert!(monitoring_only["monitoring"].is_object());
        let full = call(
            &handler,
            "get_dashboard_data",
            json!({"limit": 0, "include_requests": true}),
        )
        .unwrap();
        let assets = call(&handler, "monitor_assets_list", json!({})).unwrap();
        assert_eq!(full["monitoring"], assets["monitoring"]);

        // The projection path reads encrypted stores through the same
        // decrypted connection without exposing raw values or plaintext.
        set_master_key(KEY_BYTES);
        let encrypted = dir.path().join("encrypted.db");
        let work = dir.path().join("work");
        let source = open_encrypted(&encrypted, &work).unwrap();
        let monitor = Monitor::open(&source, &[]).unwrap();
        monitor
            .update(&json!({"action": "add", "value": "cipher@example.invalid", "confirm": true}))
            .unwrap();
        monitor
            .update(&json!({"action": "enable", "id": monitor.assets().unwrap()["assets"][0]["id"], "confirm": true}))
            .unwrap();
        let projected = monitoring_projection(&source, &[]).unwrap();
        assert_eq!(projected["by_kind"]["email"], 1);
        source.close().unwrap();
        let raw = fs::read(&encrypted).unwrap();
        assert!(
            !raw.windows(b"cipher@example.invalid".len())
                .any(|window| { window == b"cipher@example.invalid" })
        );
        clear_master_key();

        // Plain read projection never writes tables into the canonical store.
        let before = fs::read(&path).unwrap();
        let _ = call(&handler, "monitor_assets_list", json!({})).unwrap();
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    static MASTER_KEY_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
}
