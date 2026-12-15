use crate::models::{AuthenticatorItem, EntryPayload, EntryType, HashAlgorithm};
use proton_authenticator::entry::{export_entries, export_entries_with_password};
use proton_authenticator::{AuthenticatorEntry, AuthenticatorEntryContent};
use proton_authenticator::{
    ImportResult, ThirdPartyImportError, parse_2fas_file, parse_aegis_json, parse_aegis_txt,
    parse_bitwarden_csv, parse_bitwarden_json, parse_ente_encrypted, parse_ente_txt,
    parse_google_authenticator_totp, parse_lastpass_json, parse_pass_zip,
    parse_proton_authenticator_export, parse_proton_authenticator_export_with_password,
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum BackupError {
    #[error("Proton serialization/crypto error: {0:?}")]
    Proton(String),
    #[error("Password required for encrypted backup")]
    PasswordRequired,
    #[error("Invalid password")]
    WrongPassword,
    #[error("Unsupported or corrupted backup format: {0:?}")]
    ImportFailed(ThirdPartyImportError),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Database error: {0}")]
    Database(#[from] crate::DbError),
    #[error("Encryption error: {0}")]
    Crypto(#[from] crate::CryptoError),
    #[error("{0}")]
    Configuration(String),
}

pub struct BackupManager;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportSource {
    TwoFas,
    Aegis,
    Bitwarden,
    Ente,
    LastPass,
    Google,
    ProtonAuthenticator,
    ProtonPass,
}

impl BackupManager {
    /// Export items to standard Proton Authenticator unencrypted JSON
    pub fn export_plain_json(items: &[AuthenticatorItem]) -> Result<String, BackupError> {
        let entries = items_to_entries(items)?;
        export_entries(entries).map_err(|e| BackupError::Proton(format!("{e:?}")))
    }

    /// Export items to standard Proton Authenticator password-encrypted JSON (AES-256-GCM + Argon2id)
    pub fn export_encrypted_json(
        items: &[AuthenticatorItem],
        password: &str,
    ) -> Result<String, BackupError> {
        let entries = items_to_entries(items)?;
        export_entries_with_password(entries, password)
            .map_err(|e| BackupError::Proton(format!("{e:?}")))
    }

    pub fn import_from(
        source: ImportSource,
        data: &[u8],
        filename: Option<&str>,
        password: Option<&str>,
    ) -> Result<Vec<AuthenticatorItem>, BackupError> {
        Self::import_with_skips(Some(source), data, filename, password).map(|(items, _)| items)
    }

    /// Retain the number of skipped entries without exposing parser diagnostics in the UI.
    pub fn import_with_skips(
        source: Option<ImportSource>,
        data: &[u8],
        filename: Option<&str>,
        password: Option<&str>,
    ) -> Result<(Vec<AuthenticatorItem>, usize), BackupError> {
        let Some(source) = source else {
            return Self::detect_with_skips(data, filename, password);
        };
        let parsed: Result<ImportResult, ThirdPartyImportError> =
            if source == ImportSource::ProtonPass {
                parse_pass_zip(data).map_err(Into::into)
            } else {
                let text = std::str::from_utf8(data)
                    .map_err(|_| BackupError::ImportFailed(ThirdPartyImportError::BadContent))?;
                let extension = filename
                    .and_then(|name| std::path::Path::new(name).extension())
                    .and_then(|ext| ext.to_str())
                    .unwrap_or("");
                match source {
                    ImportSource::ProtonAuthenticator => match password {
                        Some(password) => {
                            parse_proton_authenticator_export_with_password(text, password)
                        }
                        None => parse_proton_authenticator_export(text),
                    },
                    ImportSource::TwoFas => {
                        parse_2fas_file(text, password.map(str::to_string)).map_err(Into::into)
                    }
                    ImportSource::Aegis if extension.eq_ignore_ascii_case("txt") => {
                        parse_aegis_txt(text).map_err(Into::into)
                    }
                    ImportSource::Aegis => {
                        parse_aegis_json(text, password.map(str::to_string)).map_err(Into::into)
                    }
                    ImportSource::Bitwarden if extension.eq_ignore_ascii_case("csv") => {
                        parse_bitwarden_csv(text).map_err(Into::into)
                    }
                    ImportSource::Bitwarden => parse_bitwarden_json(text).map_err(Into::into),
                    ImportSource::Ente => match password {
                        Some(password) => parse_ente_encrypted(text, password).map_err(Into::into),
                        None => parse_ente_txt(text).map_err(Into::into),
                    },
                    ImportSource::LastPass => parse_lastpass_json(text).map_err(Into::into),
                    ImportSource::Google => {
                        parse_google_authenticator_totp(text.trim()).map_err(Into::into)
                    }
                    ImportSource::ProtonPass => unreachable!(),
                }
            };
        let result = parsed.map_err(|error| match error {
            ThirdPartyImportError::MissingPassword => BackupError::PasswordRequired,
            ThirdPartyImportError::BadPassword | ThirdPartyImportError::DecryptionFailed => {
                BackupError::WrongPassword
            }
            other => BackupError::ImportFailed(other),
        })?;
        if result.entries.is_empty() && !result.errors.is_empty() {
            return Err(BackupError::Configuration(
                "No supported authenticator codes found in this file".into(),
            ));
        }
        let skipped = result.errors.len();
        Ok((convert_import_result(result), skipped))
    }

    /// Auto-detect an export and preserve password errors so the UI can retry.
    pub fn import_data(
        data: &[u8],
        filename: Option<&str>,
        password: Option<&str>,
    ) -> Result<Vec<AuthenticatorItem>, BackupError> {
        Self::detect_with_skips(data, filename, password).map(|(items, _)| items)
    }

    fn detect_with_skips(
        data: &[u8],
        filename: Option<&str>,
        password: Option<&str>,
    ) -> Result<(Vec<AuthenticatorItem>, usize), BackupError> {
        for source in [
            ImportSource::ProtonPass,
            ImportSource::ProtonAuthenticator,
            ImportSource::TwoFas,
            ImportSource::Aegis,
            ImportSource::Bitwarden,
            ImportSource::LastPass,
            ImportSource::Google,
        ] {
            match Self::import_with_skips(Some(source), data, filename, password) {
                Ok(items) => return Ok(items),
                Err(error @ (BackupError::PasswordRequired | BackupError::WrongPassword)) => {
                    return Err(error);
                }
                Err(_) => {}
            }
        }
        if filename.is_some_and(|name| name.to_ascii_lowercase().ends_with(".txt"))
            || std::str::from_utf8(data).is_ok_and(|text| {
                text.trim_start().starts_with("otpauth://")
                    || text.trim_start().starts_with("steam://")
            })
        {
            return Self::import_with_skips(Some(ImportSource::Ente), data, filename, password);
        }
        Err(BackupError::ImportFailed(ThirdPartyImportError::BadContent))
    }
}

fn items_to_entries(items: &[AuthenticatorItem]) -> Result<Vec<AuthenticatorEntry>, BackupError> {
    items
        .iter()
        .filter(|it| {
            it.sync_metadata
                .as_ref()
                .is_none_or(|meta| meta.state != crate::SyncState::PendingToDelete)
        })
        .map(|it| {
            let note = if it.payload.note.is_empty() {
                None
            } else {
                Some(it.payload.note.clone())
            };
            AuthenticatorEntry::from_uri_and_id(&it.payload.uri, note, it.payload.id.clone())
                .map_err(|_| {
                    BackupError::Proton("An account has an invalid authenticator URI".into())
                })
        })
        .collect()
}

fn convert_import_result(result: ImportResult) -> Vec<AuthenticatorItem> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    result
        .entries
        .into_iter()
        .map(|entry: AuthenticatorEntry| {
            let note = entry.note.clone().unwrap_or_default();
            let uri = entry.uri();
            let payload = match entry.content {
                AuthenticatorEntryContent::Totp(t) => {
                    let algo = match t.algorithm.unwrap_or(proton_pass_totp::Algorithm::SHA1) {
                        proton_pass_totp::Algorithm::SHA1 => HashAlgorithm::Sha1,
                        proton_pass_totp::Algorithm::SHA256 => HashAlgorithm::Sha256,
                        proton_pass_totp::Algorithm::SHA512 => HashAlgorithm::Sha512,
                    };
                    EntryPayload {
                        id: entry.id.clone(),
                        name: t.label.unwrap_or_default(),
                        issuer: t.issuer.unwrap_or_default(),
                        secret: t.secret,
                        note,
                        uri,
                        period: t.period.unwrap_or(30) as u32,
                        digits: t.digits.unwrap_or(6) as u32,
                        algorithm: algo,
                        entry_type: EntryType::Totp,
                    }
                }
                AuthenticatorEntryContent::Steam(s) => EntryPayload {
                    id: entry.id.clone(),
                    name: s.name(),
                    issuer: "Steam".to_string(),
                    secret: s.secret(),
                    note,
                    uri,
                    period: 30,
                    digits: 5,
                    algorithm: HashAlgorithm::Sha1,
                    entry_type: EntryType::Steam,
                },
            };

            AuthenticatorItem {
                payload,
                sync_metadata: None,
                local_modify_time: Some(now),
                sort_order: 0,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_item(id: &str, issuer: &str, name: &str, secret: &str) -> AuthenticatorItem {
        AuthenticatorItem {
            payload: EntryPayload {
                id: id.to_string(),
                issuer: issuer.to_string(),
                name: name.to_string(),
                secret: secret.to_string(),
                note: String::new(),
                uri: format!(
                    "otpauth://totp/{}:{}?secret={}&issuer={}",
                    issuer, name, secret, issuer
                ),
                period: 30,
                digits: 6,
                algorithm: HashAlgorithm::Sha1,
                entry_type: EntryType::Totp,
            },
            sync_metadata: None,
            local_modify_time: Some(1000),
            sort_order: 0,
        }
    }

    #[test]
    fn test_official_plain_export_import_roundtrip() {
        let item = create_test_item("item-1", "Proton", "user@proton.me", "JBSWY3DPEHPK3PXP");

        let json = BackupManager::export_plain_json(&[item.clone()]).expect("Export failed");
        let imported =
            BackupManager::import_data(json.as_bytes(), None, None).expect("Import failed");

        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].payload.issuer, "Proton");
        assert_eq!(imported[0].payload.secret, "JBSWY3DPEHPK3PXP");
    }

    #[test]
    fn test_official_encrypted_export_import_roundtrip() {
        let item = create_test_item(
            "item-2",
            "GitHub",
            "developer",
            "HXDMVJECJJWSRB3HWIZR4IFUGFTMXBOZ",
        );

        let password = "SuperSecretPassword123!";
        let encrypted_json =
            BackupManager::export_encrypted_json(&[item.clone()], password).expect("Export failed");

        // Fails with wrong password
        let fail = BackupManager::import_data(encrypted_json.as_bytes(), None, Some("WrongPass"));
        assert!(fail.is_err());

        // Fails with no password
        let fail_none = BackupManager::import_data(encrypted_json.as_bytes(), None, None);
        assert!(fail_none.is_err());

        // Succeeds with correct password
        let imported = BackupManager::import_data(encrypted_json.as_bytes(), None, Some(password))
            .expect("Import failed");
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].payload.issuer, "GitHub");
    }

    #[test]
    fn third_party_encrypted_exports_prompt_and_retry() {
        for (source, filename, data, count) in [
            (ImportSource::TwoFas, "export.2fas", include_bytes!("../../../vendor/proton-authenticator/test_data/authenticator/2fas/encrypted.2fas").as_slice(), 2),
            (ImportSource::Aegis, "export.json", include_bytes!("../../../vendor/proton-authenticator/test_data/authenticator/aegis/aegis-json-encrypted-test.json").as_slice(), 3),
        ] {
            assert!(matches!(BackupManager::import_from(source, data, Some(filename), None), Err(BackupError::PasswordRequired)));
            assert!(matches!(BackupManager::import_data(data, Some(filename), None), Err(BackupError::PasswordRequired)));
            assert!(matches!(BackupManager::import_from(source, data, Some(filename), Some("wrong")), Err(BackupError::WrongPassword)));
            let items = BackupManager::import_from(source, data, Some(filename), Some("test")).unwrap();
            assert_eq!(items.len(), count);
            assert_eq!(BackupManager::import_data(data, Some(filename), Some("test")).unwrap().len(), count);
        }
    }

    #[test]
    fn mixed_import_counts_skips_for_explicit_and_detected_sources() {
        let data = b"otpauth://totp/Example?secret=JBSWY3DPEHPK3PXP\ninvalid entry";
        for source in [Some(ImportSource::Ente), None] {
            let (items, skipped) =
                BackupManager::import_with_skips(source, data, Some("codes.txt"), None).unwrap();
            assert_eq!((items.len(), skipped), (1, 1));
        }
    }

    #[test]
    fn provider_selection_imports_ente_and_rejects_unrelated_files() {
        let ente = include_bytes!(
            "../../../vendor/proton-authenticator/test_data/authenticator/ente/plain.txt"
        );
        let items =
            BackupManager::import_from(ImportSource::Ente, ente, Some("codes.txt"), None).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].payload.name, "MyLabel256_8_15");
        assert_eq!(items[0].payload.period, 15);
        assert_eq!(items[0].payload.digits, 8);
        assert!(
            BackupManager::import_from(ImportSource::Bitwarden, ente, Some("codes.txt"), None)
                .is_err()
        );
        let bad = b"this file contains no authenticator entries";
        assert!(BackupManager::import_data(bad, Some("codes.txt"), None).is_err());
    }
}
