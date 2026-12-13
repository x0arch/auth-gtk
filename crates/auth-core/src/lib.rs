pub mod app_lock;
pub mod backup;
pub mod codes;
pub mod crypto;
pub mod daily_backups;
pub mod db;
pub mod models;
pub mod storage_key;

pub use backup::{BackupError, BackupManager, ImportSource};
pub use crypto::{CryptoError, EncryptionTag, decrypt, encrypt, generate_encryption_key};
pub use db::{Database, DbError};
pub use models::{
    AuthenticatorItem, EntryPayload, EntryType, HashAlgorithm, ItemSyncMetadata, SyncState,
};
pub use storage_key::{KeyringAdapter, PasswordComponents, StorageKeyError, StorageKeyMode};

// Re-export core Proton Authenticator domain types & parser
pub use proton_authenticator::{
    AuthenticatorClient, AuthenticatorCodeResponse, AuthenticatorEntry, AuthenticatorError,
    ImportError, ImportResult, ThirdPartyImportError,
};

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
