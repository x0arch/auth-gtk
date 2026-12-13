use crate::crypto::{
    CryptoError, EncryptionTag, KEY_LENGTH, OFFLINE_SALT_LENGTH, decrypt, derive_argon2id_key,
    encrypt, generate_encryption_key, random_bytes,
};
use keyring::Entry;
use zeroize::Zeroizing;

const SERVICE_NAME: &str = "com.proton.authenticator";
const DEFAULT_KEY_ID: &str = "storage_key";

#[derive(Debug, thiserror::Error)]
pub enum StorageKeyError {
    #[error("Crypto failure: {0}")]
    Crypto(#[from] CryptoError),
    #[error("Keyring platform error: {0}")]
    Keyring(String),
    #[error("Invalid master password")]
    InvalidPassword,
    #[error("Offline verifier corrupted or missing")]
    MissingVerifier,
    #[error("Encryption key is missing or invalid")]
    InvalidKey,
    #[error("Password must not be empty")]
    EmptyPassword,
    #[error("Could not update app lock: {0}")]
    Database(#[from] crate::db::DbError),
    #[error("Invalid app lock configuration: {0}")]
    Serialization(#[from] serde_json::Error),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StorageKeyMode {
    Keyring,
    Password,
    Fallback,
}

#[derive(Clone)]
pub struct KeyringAdapter {
    service: String,
    key_id: String,
}

impl Default for KeyringAdapter {
    fn default() -> Self {
        Self {
            service: SERVICE_NAME.to_string(),
            key_id: DEFAULT_KEY_ID.to_string(),
        }
    }
}

impl KeyringAdapter {
    pub fn new(service: &str, key_id: &str) -> Self {
        Self {
            service: service.to_string(),
            key_id: key_id.to_string(),
        }
    }

    /// Retrieves existing encryption key from the OS Keyring, or generates and stores a new one.
    pub fn get_or_create_key(&self) -> Result<Zeroizing<Vec<u8>>, StorageKeyError> {
        if let Some(key) = self.get_key()? {
            return Ok(key);
        }
        let new_key = generate_encryption_key();
        self.set_key(&new_key)?;
        Ok(new_key)
    }

    pub fn get_key(&self) -> Result<Option<Zeroizing<Vec<u8>>>, StorageKeyError> {
        let entry = Entry::new(&self.service, &self.key_id)
            .map_err(|e| StorageKeyError::Keyring(e.to_string()))?;
        match entry.get_secret() {
            Ok(secret) if secret.len() == KEY_LENGTH => Ok(Some(Zeroizing::new(secret))),
            Ok(_) => Err(StorageKeyError::InvalidKey),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(StorageKeyError::Keyring(error.to_string())),
        }
    }

    pub fn set_key(&self, key: &[u8]) -> Result<(), StorageKeyError> {
        if key.len() != KEY_LENGTH {
            return Err(StorageKeyError::InvalidKey);
        }
        let entry = Entry::new(&self.service, &self.key_id)
            .map_err(|e| StorageKeyError::Keyring(e.to_string()))?;
        entry
            .set_secret(key)
            .map_err(|e| StorageKeyError::Keyring(e.to_string()))
    }

    pub fn delete_key(&self) -> Result<(), StorageKeyError> {
        let entry = Entry::new(&self.service, &self.key_id)
            .map_err(|e| StorageKeyError::Keyring(e.to_string()))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(StorageKeyError::Keyring(error.to_string())),
        }
    }
}

/// Offline master password verification components.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PasswordComponents {
    pub salt: Vec<u8>,
    pub verifier: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrapped_key: Option<Vec<u8>>,
}

impl PasswordComponents {
    /// Creates a new password verifier token from master password.
    pub fn create(password: &str) -> Result<(Self, Zeroizing<Vec<u8>>), StorageKeyError> {
        if password.is_empty() {
            return Err(StorageKeyError::EmptyPassword);
        }
        let salt = random_bytes(OFFLINE_SALT_LENGTH);
        let key = derive_argon2id_key(password, &salt)?;

        // Verifier token: random 32 bytes encrypted with the derived key using OfflineVerifier tag
        let random_token = random_bytes(KEY_LENGTH);
        let verifier = encrypt(&random_token, &key, EncryptionTag::OfflineVerifier)?;

        Ok((Self { salt, verifier, wrapped_key: None }, key))
    }

    /// Protect the existing storage key, so accounts and sync data keep the same key.
    pub fn wrap(password: &str, storage_key: &[u8]) -> Result<Self, StorageKeyError> {
        if storage_key.len() != KEY_LENGTH {
            return Err(StorageKeyError::InvalidKey);
        }
        let (mut components, password_key) = Self::create(password)?;
        components.wrapped_key = Some(encrypt(storage_key, &password_key, EncryptionTag::StorageKey)?);
        Ok(components)
    }

    /// Verifies master password against the saved verifier. Returns derived key on success.
    pub fn verify(&self, password: &str) -> Result<Zeroizing<Vec<u8>>, StorageKeyError> {
        let key = derive_argon2id_key(password, &self.salt)?;
        match decrypt(&self.verifier, &key, EncryptionTag::OfflineVerifier) {
            Ok(token) if token.len() == KEY_LENGTH => match &self.wrapped_key {
                Some(wrapped) => {
                    let storage_key = decrypt(wrapped, &key, EncryptionTag::StorageKey)?;
                    if storage_key.len() != KEY_LENGTH { return Err(StorageKeyError::InvalidKey); }
                    Ok(Zeroizing::new(storage_key))
                }
                None => Ok(key), // Existing password-encrypted databases remain readable.
            },
            _ => Err(StorageKeyError::InvalidPassword),
        }
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_password_components_verification() {
        let password = "SuperSecretPassword2026!";
        let (components, key) = PasswordComponents::create(password).unwrap();

        // Valid password returns identical key
        let verified_key = components.verify(password).unwrap();
        assert_eq!(key.as_slice(), verified_key.as_slice());

        // Invalid password fails
        assert!(components.verify("WrongPassword").is_err());
    }
}
