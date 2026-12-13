use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use rand::{Rng, rngs::ThreadRng};
use zeroize::Zeroizing;

pub const KEY_LENGTH: usize = 32;
pub const NONCE_LENGTH: usize = 12;
pub const OFFLINE_SALT_LENGTH: usize = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EncryptionTag {
    /// Remote Protobuf sync entry payload: `b"entrycontent"`
    Entry,
    SyncSession,
    /// Local SQLite item entity payload: `b"authenticator;item"`
    LocalItem,
    /// Master password verification token: `b"authenticator;offline_verifier"`
    OfflineVerifier,
    StorageKey,
    BackupPassword,
    /// Encrypted JSON export: `b"proton.authenticator.export.v1"`
    PasswordExport,
}

impl EncryptionTag {
    pub fn aad(&self) -> &'static [u8] {
        match self {
            Self::SyncSession => b"authenticator;sync_session",
            Self::Entry => b"entrycontent",
            Self::LocalItem => b"authenticator;item",
            Self::OfflineVerifier => b"authenticator;offline_verifier",
            Self::StorageKey => b"authenticator;wrapped_storage_key",
            Self::BackupPassword => b"authenticator;backup_password",
            Self::PasswordExport => b"proton.authenticator.export.v1",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CryptoError {
    #[error("AES-GCM encryption error")]
    Encryption,
    #[error("AES-GCM decryption error: invalid key, tag or corrupted ciphertext")]
    Decryption,
    #[error("Ciphertext too short: expected at least {NONCE_LENGTH} bytes")]
    CiphertextTooShort,
    #[error("Argon2 error: {0}")]
    Argon2(String),
}

/// Generates a random 32-byte encryption key.
pub fn generate_encryption_key() -> Zeroizing<Vec<u8>> {
    let mut key = vec![0u8; KEY_LENGTH];
    let mut rng = ThreadRng::default();
    rng.fill_bytes(&mut key);
    Zeroizing::new(key)
}

/// Generates random bytes of given length.
pub fn random_bytes(len: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; len];
    let mut rng = ThreadRng::default();
    rng.fill_bytes(&mut bytes);
    bytes
}

/// Encrypts plaintext with AES-256-GCM, prepending 12-byte nonce to ciphertext.
pub fn encrypt(data: &[u8], key: &[u8], tag: EncryptionTag) -> Result<Vec<u8>, CryptoError> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| CryptoError::Encryption)?;
    let nonce_bytes = random_bytes(NONCE_LENGTH);
    let nonce = Nonce::try_from(nonce_bytes.as_slice()).map_err(|_| CryptoError::Encryption)?;

    let payload = Payload {
        msg: data,
        aad: tag.aad(),
    };
    let ciphertext = cipher.encrypt(&nonce, payload).map_err(|_| CryptoError::Encryption)?;

    let mut result = Vec::with_capacity(NONCE_LENGTH + ciphertext.len());
    result.extend_from_slice(&nonce_bytes);
    result.extend_from_slice(&ciphertext);
    Ok(result)
}

/// Decrypts ciphertext (12-byte nonce + AES-256-GCM payload) with AAD tag.
pub fn decrypt(ciphertext: &[u8], key: &[u8], tag: EncryptionTag) -> Result<Vec<u8>, CryptoError> {
    if ciphertext.len() < NONCE_LENGTH {
        return Err(CryptoError::CiphertextTooShort);
    }

    let (nonce_bytes, data) = ciphertext.split_at(NONCE_LENGTH);
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| CryptoError::Decryption)?;
    let nonce = Nonce::try_from(nonce_bytes).map_err(|_| CryptoError::Decryption)?;

    let payload = Payload {
        msg: data,
        aad: tag.aad(),
    };
    cipher.decrypt(&nonce, payload).map_err(|_| CryptoError::Decryption)
}

/// Derives a 32-byte key from password and salt using Argon2id with Proton recommended parameters.
/// (m_cost: 65536 KiB = 64 MiB, t_cost: 3 iterations, p_cost: 4 threads).
pub fn derive_argon2id_key(password: &str, salt: &[u8]) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    let params = Params::new(65536, 3, 4, Some(KEY_LENGTH))
        .map_err(|e| CryptoError::Argon2(e.to_string()))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);

    let mut out = vec![0u8; KEY_LENGTH];
    argon2
        .hash_password_into(password.as_bytes(), salt, &mut out)
        .map_err(|e| CryptoError::Argon2(e.to_string()))?;

    Ok(Zeroizing::new(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encryption_roundtrip_all_tags() {
        let key = generate_encryption_key();
        let data = b"Proton Authenticator Native Rust 2026";

        for tag in [
            EncryptionTag::Entry,
            EncryptionTag::LocalItem,
            EncryptionTag::OfflineVerifier,
            EncryptionTag::PasswordExport,
        ] {
            let enc = encrypt(data, &key, tag).expect("encrypt should succeed");
            assert!(enc.len() > NONCE_LENGTH);
            let dec = decrypt(&enc, &key, tag).expect("decrypt should succeed");
            assert_eq!(dec, data);

            // Mismatched tag should fail authentication
            let wrong_tag = if tag == EncryptionTag::Entry {
                EncryptionTag::LocalItem
            } else {
                EncryptionTag::Entry
            };
            assert!(decrypt(&enc, &key, wrong_tag).is_err());
        }
    }

    #[test]
    fn test_argon2id_derivation_deterministic() {
        let password = "TestMasterPassword123!";
        let salt = random_bytes(OFFLINE_SALT_LENGTH);

        let k1 = derive_argon2id_key(password, &salt).unwrap();
        let k2 = derive_argon2id_key(password, &salt).unwrap();
        assert_eq!(k1.as_slice(), k2.as_slice());

        let wrong_k = derive_argon2id_key("WrongPassword", &salt).unwrap();
        assert_ne!(k1.as_slice(), wrong_k.as_slice());
    }
}
