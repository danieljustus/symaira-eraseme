//! Identity key and secret-resolution primitives.

mod consent;
mod gate;
mod keyring;
mod profile;
mod resolve;
mod secrets;

pub(crate) use profile::write_private_file;

pub use consent::{
    CONSENT_DIR_MODE, CONSENT_FILE_MODE, ConsentError, ConsentRecord, ConsentStore, ConsentToken,
    DEFAULT_TOKEN_TTL, GrantOptions, GrantOutcome, default_consent_directory,
};
pub use gate::{ConsentOptions, read_consent_file};
pub use keyring::{FakeKeyring, KeyringBackend, KeyringError, OsKeyring, SERVICE_NAME, USERNAME};
pub use profile::{
    Envelope, Profile, ProfileAddress, ProfileError, ProfilePaths, canonical_generic_json,
    canonical_json, decrypt_profile_with_key, encrypt_profile, hash_profile, init_profile,
    load_profile, profile_exists, save_profile,
};
pub use resolve::{
    ENV_PREFIX, KEYCHAIN_PREFIX, OsSecretBackend, SYMVAULT_PREFIX, SecretBackend,
    SecretBackendError, SecretResolutionError, SecretResolver, VAULT_PREFIX, is_secret_reference,
};
pub use secrets::{
    KEY_LENGTH, MASTER_KEY_ENV, MasterKey, MasterKeyError, MasterKeyResolver, PASSPHRASE_SALT,
    SYMVAULT_PASSPHRASE_ENV, generate_master_key,
};
