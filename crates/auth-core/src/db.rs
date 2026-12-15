use crate::crypto::{CryptoError, EncryptionTag, decrypt, encrypt};
use crate::models::{AuthenticatorItem, EntryPayload, ItemSyncMetadata, SyncState};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use zeroize::Zeroizing;

#[cfg(unix)]
fn enforce_private_dir(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if std::fs::create_dir_all(dir).is_ok() {
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
}

#[cfg(unix)]
fn enforce_private_db_files(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let base = path.to_string_lossy();
    for suffix in ["", "-wal", "-shm"] {
        let target = format!("{base}{suffix}");
        if Path::new(&target).exists() {
            let _ = std::fs::set_permissions(target, std::fs::Permissions::from_mode(0o600));
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("Database connection lock is poisoned")]
    LockPoisoned,
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("Crypto error: {0}")]
    Crypto(#[from] CryptoError),
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("Item not found: {0}")]
    NotFound(String),
    #[error("Account order contains duplicates")]
    InvalidOrder,
}

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, DbError> {
        let path = path.as_ref();
        #[cfg(unix)]
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                enforce_private_dir(parent);
            }
        }
        let conn = Connection::open(path)?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        #[cfg(unix)]
        enforce_private_db_files(path);
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self, DbError> {
        let conn = Connection::open_in_memory()?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn connection(&self) -> Result<MutexGuard<'_, Connection>, DbError> {
        self.conn.lock().map_err(|_| DbError::LockPoisoned)
    }

    fn init_schema(&self) -> Result<(), DbError> {
        let conn = self.connection()?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS items (
                id TEXT PRIMARY KEY,
                encrypted_data BLOB NOT NULL,
                sync_state INTEGER NOT NULL DEFAULT 1,
                remote_id TEXT,
                key_id TEXT,
                revision INTEGER DEFAULT 0,
                modify_time INTEGER NOT NULL DEFAULT 0,
                local_modify_time INTEGER,
                sort_order INTEGER NOT NULL DEFAULT 0
            );

            CREATE INDEX IF NOT EXISTS idx_items_sort ON items (sort_order ASC);
            CREATE INDEX IF NOT EXISTS idx_items_sync_state ON items (sync_state);
            CREATE INDEX IF NOT EXISTS idx_items_remote_id ON items (remote_id);

            CREATE TABLE IF NOT EXISTS remote_keys (
                key_id TEXT PRIMARY KEY,
                user_key_id TEXT NOT NULL,
                encrypted_key_bytes BLOB NOT NULL
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            "#,
        )?;
        Ok(())
    }

    pub fn insert_item(&self, item: &AuthenticatorItem, storage_key: &[u8]) -> Result<(), DbError> {
        let serialized_payload = Zeroizing::new(serde_json::to_vec(&item.payload)?);
        let encrypted = encrypt(&serialized_payload, storage_key, EncryptionTag::LocalItem)?;

        let (sync_state, remote_id, key_id, revision, modify_time) = match &item.sync_metadata {
            Some(m) => (
                m.state as i64,
                Some(m.entry_id.as_str()),
                Some(m.key_id.as_str()),
                m.revision as i64,
                m.modify_time,
            ),
            None => (SyncState::PendingSync as i64, None, None, 0, 0),
        };

        let conn = self.connection()?;
        conn.execute(
            r#"
            INSERT INTO items (
                id, encrypted_data, sync_state, remote_id, key_id, revision,
                modify_time, local_modify_time, sort_order
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
            "#,
            params![
                item.id(),
                encrypted,
                sync_state,
                remote_id,
                key_id,
                revision,
                modify_time,
                item.local_modify_time,
                item.sort_order,
            ],
        )?;

        Ok(())
    }

    pub fn update_item(&self, item: &AuthenticatorItem, storage_key: &[u8]) -> Result<(), DbError> {
        let serialized_payload = Zeroizing::new(serde_json::to_vec(&item.payload)?);
        let encrypted = encrypt(&serialized_payload, storage_key, EncryptionTag::LocalItem)?;

        let (sync_state, remote_id, key_id, revision, modify_time) = match &item.sync_metadata {
            Some(m) => (
                m.state as i64,
                Some(m.entry_id.as_str()),
                Some(m.key_id.as_str()),
                m.revision as i64,
                m.modify_time,
            ),
            None => (SyncState::PendingSync as i64, None, None, 0, 0),
        };

        let conn = self.connection()?;
        conn.execute(
            r#"
            UPDATE items SET
                encrypted_data = ?2,
                sync_state = ?3,
                remote_id = ?4,
                key_id = ?5,
                revision = ?6,
                modify_time = ?7,
                local_modify_time = ?8,
                sort_order = ?9
            WHERE id = ?1
            "#,
            params![
                item.id(),
                encrypted,
                sync_state,
                remote_id,
                key_id,
                revision,
                modify_time,
                item.local_modify_time,
                item.sort_order,
            ],
        )?;

        Ok(())
    }

    pub fn delete_item(&self, id: &str) -> Result<(), DbError> {
        let conn = self.connection()?;
        conn.execute("DELETE FROM items WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Save local ordering without touching encrypted payloads or sync metadata.
    pub fn set_item_order(&self, ids: &[String]) -> Result<(), DbError> {
        let mut conn = self.connection()?;
        let transaction = conn.transaction()?;
        let mut seen = std::collections::HashSet::new();
        for (order, id) in ids.iter().enumerate() {
            if !seen.insert(id) {
                return Err(DbError::InvalidOrder);
            }
            if transaction.execute("UPDATE items SET sort_order = ?1 WHERE id = ?2", params![order as i64, id])? != 1 {
                return Err(DbError::NotFound(id.clone()));
            }
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn get_item(&self, id: &str, storage_key: &[u8]) -> Result<Option<AuthenticatorItem>, DbError> {
        let conn = self.connection()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT
                id, encrypted_data, sync_state, remote_id, key_id, revision,
                modify_time, local_modify_time, sort_order
            FROM items WHERE id = ?1
            "#,
        )?;

        let row = stmt
            .query_row(params![id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Vec<u8>>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, i64>(6)?,
                    row.get::<_, Option<i64>>(7)?,
                    row.get::<_, i64>(8)?,
                ))
            })
            .optional()?;

        match row {
            Some((_id, enc, sync_state, rem_id, k_id, rev, mod_time, loc_mod, order)) => {
                let decrypted = Zeroizing::new(decrypt(&enc, storage_key, EncryptionTag::LocalItem)?);
                let payload: EntryPayload = serde_json::from_slice(&decrypted)?;

                let sync_metadata = match (rem_id, k_id) {
                    (Some(entry_id), Some(key_id)) => Some(ItemSyncMetadata {
                        entry_id,
                        key_id,
                        revision: rev as u32,
                        modify_time: mod_time,
                        state: SyncState::from_i64(sync_state),
                    }),
                    _ => None,
                };

                Ok(Some(AuthenticatorItem {
                    payload,
                    sync_metadata,
                    local_modify_time: loc_mod,
                    sort_order: order,
                }))
            }
            None => Ok(None),
        }
    }

    pub fn list_items(&self, storage_key: &[u8]) -> Result<Vec<AuthenticatorItem>, DbError> {
        let conn = self.connection()?;
        let mut stmt = conn.prepare(
            r#"
            SELECT
                id, encrypted_data, sync_state, remote_id, key_id, revision,
                modify_time, local_modify_time, sort_order
            FROM items ORDER BY sort_order ASC
            "#,
        )?;

        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Vec<u8>>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, Option<i64>>(7)?,
                row.get::<_, i64>(8)?,
            ))
        })?;

        let mut items = Vec::new();
        for r in rows {
            let (_id, enc, sync_state, rem_id, k_id, rev, mod_time, loc_mod, order) = r?;
            let decrypted = Zeroizing::new(decrypt(&enc, storage_key, EncryptionTag::LocalItem)?);
            let payload: EntryPayload = serde_json::from_slice(&decrypted)?;

            let sync_metadata = match (rem_id, k_id) {
                (Some(entry_id), Some(key_id)) => Some(ItemSyncMetadata {
                    entry_id,
                    key_id,
                    revision: rev as u32,
                    modify_time: mod_time,
                    state: SyncState::from_i64(sync_state),
                }),
                _ => None,
            };

            items.push(AuthenticatorItem {
                payload,
                sync_metadata,
                local_modify_time: loc_mod,
                sort_order: order,
            });
        }

        Ok(items)
    }

    pub fn clear_sync(&self) -> Result<(), DbError> {
        let mut conn = self.connection()?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM settings WHERE key IN ('sync_session','sync_email')", [])?;
        tx.execute("DELETE FROM remote_keys", [])?;
        tx.execute("UPDATE items SET remote_id=NULL, key_id=NULL, revision=0, modify_time=0, sync_state=1", [])?;
        tx.commit()?;
        Ok(())
    }

    pub fn erase_all_data(&self) -> Result<(), DbError> {
        let mut conn = self.connection()?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM items", [])?;
        tx.execute("DELETE FROM remote_keys", [])?;
        tx.execute("DELETE FROM settings", [])?;
        tx.commit()?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, DbError> {
        let conn = self.connection()?;
        let mut stmt = conn.prepare("SELECT value FROM settings WHERE key = ?1")?;
        let val = stmt
            .query_row(params![key], |row| row.get::<_, String>(0))
            .optional()?;
        Ok(val)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), DbError> {
        let conn = self.connection()?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
            params![key, value],
        )?;
        Ok(())
    }

    /// Commit related settings together; `None` removes a setting.
    pub fn update_settings(&self, values: &[(&str, Option<&str>)]) -> Result<(), DbError> {
        let mut conn = self.connection()?;
        let transaction = conn.transaction()?;
        for (key, value) in values {
            if let Some(value) = value {
                transaction.execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
                    params![key, value],
                )?;
            } else {
                transaction.execute("DELETE FROM settings WHERE key = ?1", params![key])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn has_items(&self) -> Result<bool, DbError> {
        Ok(self.connection()?.query_row("SELECT EXISTS(SELECT 1 FROM items)", [], |row| row.get(0))?)
    }

    /// Import as one transaction. Existing IDs and their sync metadata are preserved.
    pub fn import_items(&self, items: &[AuthenticatorItem], storage_key: &[u8]) -> Result<usize, DbError> {
        let (added, updated) = self.import_items_with_counts(items, storage_key)?;
        Ok(added + updated)
    }

    /// Return (added, updated). Existing sync identities and positions belong to this vault.
    pub fn import_items_with_counts(
        &self,
        items: &[AuthenticatorItem],
        storage_key: &[u8],
    ) -> Result<(usize, usize), DbError> {
        let payloads = items.iter().map(|item| {
            let serialized = Zeroizing::new(serde_json::to_vec(&item.payload)?);
            Ok((item.id(), encrypt(&serialized, storage_key, EncryptionTag::LocalItem)?))
        }).collect::<Result<Vec<_>, DbError>>()?;
        let mut conn = self.connection()?;
        let transaction = conn.transaction()?;
        let mut order: i64 = transaction.query_row("SELECT COALESCE(MAX(sort_order), -1) + 1 FROM items", [], |row| row.get(0))?;
        let now = chrono::Utc::now().timestamp();
        let mut added = 0;
        for (id, encrypted) in payloads {
            let updated = transaction.execute(
                "UPDATE items SET encrypted_data = ?2, local_modify_time = ?3, sync_state = ?4 WHERE id = ?1",
                params![id, encrypted, now, SyncState::PendingSync as i64],
            )?;
            if updated == 0 {
                transaction.execute(
                    "INSERT INTO items (id, encrypted_data, local_modify_time, sort_order) VALUES (?1, ?2, ?3, ?4)",
                    params![id, encrypted, now, order],
                )?;
                added += 1;
                order += 1;
            }
        }
        transaction.commit()?;
        Ok((added, items.len() - added))
    }

    pub fn store_remote_key(
        &self,
        key_id: &str,
        user_key_id: &str,
        raw_key: &[u8],
        storage_key: &[u8],
    ) -> Result<(), DbError> {
        let encrypted = encrypt(raw_key, storage_key, EncryptionTag::LocalItem)?;
        let conn = self.connection()?;
        conn.execute(
            "INSERT INTO remote_keys (key_id, user_key_id, encrypted_key_bytes) VALUES (?1, ?2, ?3) ON CONFLICT(key_id) DO UPDATE SET user_key_id = ?2, encrypted_key_bytes = ?3",
            params![key_id, user_key_id, encrypted],
        )?;
        Ok(())
    }

    pub fn get_remote_key(&self, key_id: &str, storage_key: &[u8]) -> Result<Option<Vec<u8>>, DbError> {
        let conn = self.connection()?;
        let mut stmt = conn.prepare("SELECT encrypted_key_bytes FROM remote_keys WHERE key_id = ?1")?;
        let enc: Option<Vec<u8>> = stmt
            .query_row(params![key_id], |row| row.get(0))
            .optional()?;

        match enc {
            Some(enc_bytes) => {
                let dec = decrypt(&enc_bytes, storage_key, EncryptionTag::LocalItem)?;
                Ok(Some(dec))
            }
            None => Ok(None),
        }
    }
}

pub fn default_db_path() -> std::path::PathBuf {
    let mut path = dirs::data_local_dir().unwrap_or_else(|| std::path::PathBuf::from("~/.local/share"));
    path.push("proton-authenticator");
    path.push("authenticator.db");
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::generate_encryption_key;
    use crate::models::{EntryType, HashAlgorithm};

    #[test]
    fn poisoned_connection_returns_an_error() {
        let db = Database::open_in_memory().unwrap();
        let other = db.clone();
        assert!(std::thread::spawn(move || {
            let _guard = other.connection().unwrap();
            panic!("interrupted database operation");
        }).join().is_err());
        assert!(matches!(db.has_items(), Err(DbError::LockPoisoned)));
    }

    #[test]
    fn test_db_item_crud_with_encryption() {
        let db = Database::open_in_memory().unwrap();
        let key = generate_encryption_key();

        let item = AuthenticatorItem {
            payload: EntryPayload {
                id: "test-uuid-1".to_string(),
                name: "user@proton.me".to_string(),
                issuer: "Proton".to_string(),
                secret: "JBSWY3DPEHPK3PXP".to_string(),
                note: "My secret note".to_string(),
                uri: "otpauth://totp/Proton:user@proton.me?secret=JBSWY3DPEHPK3PXP".to_string(),
                period: 30,
                digits: 6,
                algorithm: HashAlgorithm::Sha1,
                entry_type: EntryType::Totp,
            },
            sync_metadata: Some(ItemSyncMetadata {
                entry_id: "remote-id-1".to_string(),
                key_id: "key-id-1".to_string(),
                revision: 1,
                modify_time: 1700000000,
                state: SyncState::Synced,
            }),
            local_modify_time: None,
            sort_order: 10,
        };

        // Insert
        db.insert_item(&item, &key).unwrap();

        // Retrieve
        let retrieved = db.get_item("test-uuid-1", &key).unwrap().expect("item should exist");
        assert_eq!(retrieved.payload.name, "user@proton.me");
        assert_eq!(retrieved.payload.secret, "JBSWY3DPEHPK3PXP");
        assert_eq!(retrieved.payload.note, "My secret note");
        assert_eq!(retrieved.sort_order, 10);
        assert_eq!(retrieved.sync_metadata.unwrap().entry_id, "remote-id-1");

        // Wrong key must fail decryption
        let wrong_key = generate_encryption_key();
        assert!(db.get_item("test-uuid-1", &wrong_key).is_err());

        // List
        let list = db.list_items(&key).unwrap();
        assert_eq!(list.len(), 1);

        // Delete
        db.delete_item("test-uuid-1").unwrap();
        assert!(db.get_item("test-uuid-1", &key).unwrap().is_none());
    }

    #[test]
    fn test_settings_storage() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("theme", "dark").unwrap();
        assert_eq!(db.get_setting("theme").unwrap().as_deref(), Some("dark"));

        db.set_setting("theme", "light").unwrap();
        assert_eq!(db.get_setting("theme").unwrap().as_deref(), Some("light"));
    }

    fn ordered_item(id: &str, order: i64) -> AuthenticatorItem {
        AuthenticatorItem {
            payload: EntryPayload {
                id: id.into(), name: "example@example.test".into(), issuer: "Example".into(),
                secret: "JBSWY3DPEHPK3PXP".into(), note: "test note".into(), uri: String::new(),
                period: 30, digits: 6, algorithm: HashAlgorithm::Sha1, entry_type: EntryType::Totp,
            },
            sync_metadata: Some(ItemSyncMetadata { entry_id: format!("remote-{id}"), key_id: "test-key".into(), revision: 7, modify_time: 100, state: SyncState::Synced }),
            local_modify_time: Some(99), sort_order: order,
        }
    }

    #[test]
    fn reimport_preserves_order_and_remote_identity_and_queues_changes() {
        let db = Database::open_in_memory().unwrap();
        let key = generate_encryption_key();
        let original = ordered_item("a", 10);
        db.insert_item(&original, &key).unwrap();
        let mut deleted = ordered_item("b", 20);
        deleted.sync_metadata.as_mut().unwrap().state = SyncState::PendingToDelete;
        db.insert_item(&deleted, &key).unwrap();

        let mut replacement = ordered_item("a", 0);
        replacement.payload.name = "updated".into();
        replacement.sync_metadata = None;
        let batch = [ordered_item("b", 0), replacement, ordered_item("c", 0)];
        assert_eq!(db.import_items_with_counts(&batch, &key).unwrap(), (1, 2));
        let items = db.list_items(&key).unwrap();
        assert_eq!(items.iter().map(|i| (i.id(), i.sort_order)).collect::<Vec<_>>(),
                   [("a", 10), ("b", 20), ("c", 21)]);
        assert_eq!(items[0].payload.name, "updated");
        for (item, old) in items.iter().zip([original, deleted]) {
            let mut expected = old.sync_metadata.unwrap();
            expected.state = SyncState::PendingSync;
            assert_eq!(item.sync_metadata.as_ref(), Some(&expected));
            assert!(item.local_modify_time > old.local_modify_time);
        }
        assert!(items[2].sync_metadata.is_none());
        assert_eq!(db.import_items(&batch, &key).unwrap(), 3);
        assert_eq!(db.list_items(&key).unwrap().len(), 3);
    }

    #[test]
    fn reordering_preserves_accounts_and_sync_metadata() {
        let db = Database::open_in_memory().unwrap();
        let key = generate_encryption_key();
        let items = [ordered_item("a", 10), ordered_item("b", 20), ordered_item("c", 30)];
        for item in &items { db.insert_item(item, &key).unwrap(); }
        db.set_item_order(&["c".into(), "a".into(), "b".into()]).unwrap();
        let reloaded = db.list_items(&key).unwrap();
        assert_eq!(reloaded.iter().map(|item| item.id()).collect::<Vec<_>>(), ["c", "a", "b"]);
        for item in reloaded {
            let original = items.iter().find(|original| original.id() == item.id()).unwrap();
            assert_eq!(item.payload, original.payload);
            assert_eq!(item.sync_metadata, original.sync_metadata);
            assert_eq!(item.local_modify_time, original.local_modify_time);
        }
    }

    #[test]
    fn invalid_order_rolls_back_all_changes() {
        let db = Database::open_in_memory().unwrap();
        let key = generate_encryption_key();
        for item in [ordered_item("a", 10), ordered_item("b", 20)] { db.insert_item(&item, &key).unwrap(); }
        let original = db.list_items(&key).unwrap();
        assert!(db.set_item_order(&["b".into(), "missing".into()]).is_err());
        assert_eq!(db.list_items(&key).unwrap(), original);
        assert!(db.set_item_order(&["b".into(), "b".into()]).is_err());
        assert_eq!(db.list_items(&key).unwrap(), original);
    }

    #[test]
    fn erase_all_data_clears_items_keys_and_settings() {
        let db = Database::open_in_memory().unwrap();
        let key = generate_encryption_key();
        db.insert_item(&ordered_item("a", 0), &key).unwrap();
        db.store_remote_key("k1", "u1", b"secret", &key).unwrap();
        db.set_setting("storage_mode", "password").unwrap();

        db.erase_all_data().unwrap();

        assert!(!db.has_items().unwrap());
        assert!(db.get_remote_key("k1", &key).unwrap().is_none());
        assert!(db.get_setting("storage_mode").unwrap().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn file_database_enforces_private_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("authgtk-db-perm-{}", std::process::id()));
        let db_path = dir.join("auth.db");
        let _db = Database::open(&db_path).unwrap();
        let dir_mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        let file_mode = std::fs::metadata(&db_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700);
        assert_eq!(file_mode, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
