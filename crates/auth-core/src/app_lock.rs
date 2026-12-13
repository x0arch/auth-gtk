use crate::{Database, KeyringAdapter, PasswordComponents, StorageKeyError};
use std::time::Duration;
use zeroize::Zeroizing;

const FAILED_UNLOCK_ATTEMPTS_KEY: &str = "failed_unlock_attempts";
const KEYRING_CLEANUP_KEY: &str = "password_keyring_cleanup";
const MAX_RETRY_DELAY_SECS: u64 = 10;

#[derive(Debug)]
pub enum UnlockOutcome {
    Unlocked(Zeroizing<Vec<u8>>),
    Rejected { retry_after: Duration },
}

pub trait KeyStore {
    fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, StorageKeyError>;
    fn save(&self, key: &[u8]) -> Result<(), StorageKeyError>;
    /// Remove the credential. A missing credential is success.
    fn remove(&self) -> Result<(), StorageKeyError>;
}

impl KeyStore for KeyringAdapter {
    fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, StorageKeyError> { self.get_key() }
    fn save(&self, key: &[u8]) -> Result<(), StorageKeyError> { self.set_key(key) }
    fn remove(&self) -> Result<(), StorageKeyError> { self.delete_key() }
}

pub fn verify_unlock(
    db: &Database,
    verifier: &PasswordComponents,
    password: &str,
) -> Result<UnlockOutcome, StorageKeyError> {
    match verifier.verify(password) {
        Ok(key) => {
            db.update_settings(&[(FAILED_UNLOCK_ATTEMPTS_KEY, None)])?;
            Ok(UnlockOutcome::Unlocked(key))
        }
        Err(StorageKeyError::InvalidPassword) => {
            // AEAD authentication also fails when the verifier is damaged.
            let attempts = db
                .get_setting(FAILED_UNLOCK_ATTEMPTS_KEY)?
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0)
                .saturating_add(1)
                .min(MAX_RETRY_DELAY_SECS);
            db.set_setting(FAILED_UNLOCK_ATTEMPTS_KEY, &attempts.to_string())?;
            Ok(UnlockOutcome::Rejected {
                retry_after: Duration::from_secs(attempts),
            })
        }
        Err(other) => Err(other),
    }
}

pub fn password_components(db: &Database) -> Result<Option<PasswordComponents>, StorageKeyError> {
    if db.get_setting("storage_mode")?.as_deref() != Some("password") {
        return Ok(None);
    }
    let value = db.get_setting("password_verifier")?.ok_or(StorageKeyError::MissingVerifier)?;
    Ok(Some(PasswordComponents::from_json(&value)?))
}

pub fn prepare_unlock(
    db: &Database,
    key_store: &impl KeyStore,
) -> Result<Option<PasswordComponents>, StorageKeyError> {
    let components = password_components(db)?;
    if components.is_some() {
        complete_keyring_cleanup(db, key_store)?;
    }
    Ok(components)
}

fn complete_keyring_cleanup(db: &Database, key_store: &impl KeyStore) -> Result<(), StorageKeyError> {
    if db.get_setting(KEYRING_CLEANUP_KEY)?.as_deref() == Some("complete") {
        return Ok(());
    }
    key_store.remove()?;
    db.set_setting(KEYRING_CLEANUP_KEY, "complete")?;
    Ok(())
}

pub fn enable_password(db: &Database, key: &[u8], password: &str, key_store: &impl KeyStore) -> Result<(), StorageKeyError> {
    let components = PasswordComponents::wrap(password, key)?.to_json()?;
    // Commit the wrapped key before removing the keyring copy. A missing cleanup
    // marker also lets startup recover transitions created by earlier versions.
    db.update_settings(&[
        ("storage_mode", Some("password")),
        ("password_verifier", Some(&components)),
        (FAILED_UNLOCK_ATTEMPTS_KEY, None),
        (KEYRING_CLEANUP_KEY, None),
    ])?;
    complete_keyring_cleanup(db, key_store)
}

pub fn disable_password(db: &Database, key: &[u8], password: &str, key_store: &impl KeyStore) -> Result<(), StorageKeyError> {
    let components = password_components(db)?.ok_or(StorageKeyError::MissingVerifier)?;
    if components.verify(password)?.as_slice() != key {
        return Err(StorageKeyError::InvalidKey);
    }
    let old_key = key_store.load()?;
    // A restart must clean up any key saved before the mode change commits.
    db.update_settings(&[(KEYRING_CLEANUP_KEY, None)])?;
    key_store.save(key)?;
    if let Err(error) = db.update_settings(&[
        ("storage_mode", Some("none")),
        ("password_verifier", None),
        (FAILED_UNLOCK_ATTEMPTS_KEY, None),
    ]) {
        let rollback = match old_key { Some(old) => key_store.save(&old), None => key_store.remove() };
        if let Err(rollback_error) = rollback { log::error!("Could not restore key storage after failed app-lock change: {rollback_error}"); }
        return Err(error.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct MemoryKeyStore { key: RefCell<Option<Vec<u8>>>, fail_remove: Cell<bool> }
    impl KeyStore for MemoryKeyStore {
        fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>, StorageKeyError> { Ok(self.key.borrow().clone().map(Zeroizing::new)) }
        fn save(&self, key: &[u8]) -> Result<(), StorageKeyError> { self.key.replace(Some(key.to_vec())); Ok(()) }
        fn remove(&self) -> Result<(), StorageKeyError> {
            if self.fail_remove.get() { return Err(StorageKeyError::Keyring("test failure".into())); }
            self.key.take(); Ok(())
        }
    }

    #[test]
    fn password_roundtrip_preserves_storage_key_and_sync_session() {
        let db = Database::open_in_memory().unwrap();
        let key = crate::generate_encryption_key();
        let store = MemoryKeyStore::default();
        store.save(&key).unwrap();
        let session = crate::encrypt(b"test session", &key, crate::EncryptionTag::SyncSession).unwrap();
        db.set_setting("sync_session", &hex::encode(&session)).unwrap();
        enable_password(&db, &key, "test password", &store).unwrap();
        assert!(store.load().unwrap().is_none());
        let components = password_components(&db).unwrap().unwrap();
        assert!(components.verify("wrong password").is_err());
        let unlocked = components.verify("test password").unwrap();
        assert_eq!(&*unlocked, &*key);
        assert_eq!(crate::decrypt(&session, &unlocked, crate::EncryptionTag::SyncSession).unwrap(), b"test session");
        assert!(disable_password(&db, &key, "wrong password", &store).is_err());
        assert!(store.load().unwrap().is_none());
        disable_password(&db, &key, "test password", &store).unwrap();
        assert_eq!(&*store.load().unwrap().unwrap(), &*key);
        assert!(password_components(&db).unwrap().is_none());
        assert_eq!(db.get_setting("sync_session").unwrap().unwrap(), hex::encode(session));
    }

    #[test]
    fn startup_retries_pending_keyring_cleanup() {
        let test_dir = std::env::temp_dir().join(format!("auth-lock-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&test_dir).unwrap();
        let db_path = test_dir.join("auth.db");
        let db = Database::open(&db_path).unwrap();
        let key = crate::generate_encryption_key();
        let store = MemoryKeyStore::default();
        store.save(&key).unwrap();
        store.fail_remove.set(true);
        assert!(enable_password(&db, &key, "test password", &store).is_err());
        drop(db);

        let db = Database::open(&db_path).unwrap();
        assert!(password_components(&db).unwrap().is_some());
        assert!(db.get_setting(KEYRING_CLEANUP_KEY).unwrap().is_none());
        assert!(prepare_unlock(&db, &store).is_err());
        assert_eq!(&*store.load().unwrap().unwrap(), &*key);

        store.fail_remove.set(false);
        let verifier = prepare_unlock(&db, &store).unwrap().unwrap();
        assert!(store.load().unwrap().is_none());
        assert_eq!(&*verifier.verify("test password").unwrap(), &*key);
        assert_eq!(db.get_setting(KEYRING_CLEANUP_KEY).unwrap().as_deref(), Some("complete"));

        store.fail_remove.set(true);
        assert!(prepare_unlock(&db, &store).unwrap().is_some());

        // The cleanup may have removed the key just before a crash.
        db.update_settings(&[(KEYRING_CLEANUP_KEY, None)]).unwrap();
        store.fail_remove.set(false);
        assert!(prepare_unlock(&db, &store).unwrap().is_some());
        assert_eq!(db.get_setting(KEYRING_CLEANUP_KEY).unwrap().as_deref(), Some("complete"));
        drop(db);
        std::fs::remove_dir_all(test_dir).unwrap();
    }

    #[test]
    fn missing_verifier_cannot_bypass_password_lock() {
        let db = Database::open_in_memory().unwrap();
        let store = MemoryKeyStore::default();
        let key = crate::generate_encryption_key();
        store.save(&key).unwrap();
        db.set_setting("storage_mode", "password").unwrap();
        assert!(matches!(prepare_unlock(&db, &store), Err(StorageKeyError::MissingVerifier)));
        assert_eq!(&*store.load().unwrap().unwrap(), &*key);
    }

    #[test]
    fn corrupted_verifier_preserves_data_after_ten_attempts() {
        let db = Database::open_in_memory().unwrap();
        let key = crate::generate_encryption_key();
        let store = MemoryKeyStore::default();
        store.save(&key).unwrap();
        let item = crate::AuthenticatorItem {
            payload: crate::EntryPayload {
                id: "item-1".into(),
                name: "user@example.test".into(),
                issuer: "Example".into(),
                secret: "JBSWY3DPEHPK3PXP".into(),
                note: String::new(),
                uri: "otpauth://totp/Example:user@example.test?secret=JBSWY3DPEHPK3PXP".into(),
                period: 30,
                digits: 6,
                algorithm: crate::models::HashAlgorithm::Sha1,
                entry_type: crate::models::EntryType::Totp,
            },
            sync_metadata: None,
            local_modify_time: None,
            sort_order: 0,
        };
        db.insert_item(&item, &key).unwrap();
        db.store_remote_key("remote-key", "user", b"sync key", &key).unwrap();
        db.set_setting("sync_session", "test session").unwrap();
        enable_password(&db, &key, "correct-pass", &store).unwrap();
        let verifier = password_components(&db).unwrap().unwrap();

        let mut damaged = verifier.clone();
        damaged.verifier[0] ^= 1;
        db.set_setting("password_verifier", &damaged.to_json().unwrap()).unwrap();
        let damaged = password_components(&db).unwrap().unwrap();
        for attempt in 1..=11 {
            assert!(matches!(
                verify_unlock(&db, &damaged, "correct-pass").unwrap(),
                UnlockOutcome::Rejected { retry_after }
                    if retry_after == Duration::from_secs(attempt.min(MAX_RETRY_DELAY_SECS))
            ));
        }
        assert_eq!(db.list_items(&key).unwrap().len(), 1);
        assert!(db.get_remote_key("remote-key", &key).unwrap().is_some());
        assert_eq!(db.get_setting("sync_session").unwrap().as_deref(), Some("test session"));
        assert!(password_components(&db).unwrap().is_some());

        db.set_setting("password_verifier", &verifier.to_json().unwrap()).unwrap();
        assert!(matches!(
            verify_unlock(&db, &verifier, "correct-pass").unwrap(),
            UnlockOutcome::Unlocked(unlocked) if *unlocked == *key
        ));
        assert!(db.get_setting(FAILED_UNLOCK_ATTEMPTS_KEY).unwrap().is_none());
    }
}
