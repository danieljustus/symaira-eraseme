use std::fs::File;
use std::io::Read;
use std::path::Path;
use symeraseme_core::config::{ConfigContext, resolve_storage};
use symeraseme_core::identity::MasterKeyResolver;
use symeraseme_core::storage::encryption::detect_version;
use symeraseme_core::storage::{EncryptedStoreError, Store, open_configured, set_master_key};

/// A real `schedule install` runs from launchd, systemd or cron, outside any
/// checkout: install only the daily `tick`, with its wrappers and working
/// directory under the data directory (#1374).
pub(crate) fn prepare_installed_schedule(
    options: &mut symeraseme_engine::scheduler::install::InstallOptions<'_>,
    context: &ConfigContext,
) -> Result<(), String> {
    let storage = resolve_storage(context).map_err(|error| error.to_string())?;
    options.config.output_dir = storage
        .data_dir
        .join("schedules")
        .to_string_lossy()
        .into_owned();
    options.config.project_dir = storage.data_dir.to_string_lossy().into_owned();
    options.tick_only = true;
    Ok(())
}

pub(crate) fn open(context: &ConfigContext) -> Result<Store, String> {
    let storage = resolve_storage(context).map_err(|error| error.to_string())?;
    std::fs::create_dir_all(&storage.db_dir)
        .map_err(|error| format!("eventstore: create database directory: {error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&storage.db_dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|error| format!("eventstore: secure database directory: {error}"))?;
    }

    if storage.encrypt_db == Some(true) || encrypted_header(&storage.db_path)? {
        let mut keys = MasterKeyResolver::from_process();
        let key = keys.resolve_existing().map_err(|error| error.to_string())?;
        set_master_key(*key.as_bytes());
    }

    open_configured(
        &storage.db_path,
        Some(&storage.temp_dir),
        storage.encrypt_db,
    )
    .map_err(|error| match &error {
        // The actual Go driver reports SQLITE_NOTADB at the initial ping.
        // Preserve that public error class without adding a SQLite marker
        // that would change MCP's source-bound sanitization decision.
        EncryptedStoreError::Sqlite(sqlite)
            if sqlite
                .sqlite_error()
                .is_some_and(|code| code.extended_code == 26) =>
        {
            "eventstore: ping: file is not a database (26)".to_owned()
        }
        _ => error.to_string(),
    })
}

#[must_use = "close the store and handle its finalization error"]
pub(crate) fn with_store<T>(
    store: Store,
    operation: impl FnOnce(&Store) -> T,
) -> (T, Result<(), EncryptedStoreError>) {
    let result = operation(&store);
    let close = store.close();
    (result, close)
}

fn encrypted_header(path: &Path) -> Result<bool, String> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(format!("eventstore: inspect database encryption: {error}")),
    };
    let mut header = [0_u8; 33];
    let read = file
        .read(&mut header)
        .map_err(|error| format!("eventstore: inspect database encryption: {error}"))?;
    Ok(detect_version(&header[..read]).is_some())
}
