use crate::{BackupError, BackupManager, Database, EncryptionTag, decrypt, encrypt};
use chrono::{DateTime, NaiveDate, Utc};
use std::{fs, io::Write, path::{Path, PathBuf}};
use zeroize::Zeroizing;

const PREFIX: &str = "proton-authenticator-auto-";
const KEEP: usize = 5;

pub fn default_directory() -> PathBuf {
    crate::db::default_db_path().parent().expect("database directory").join("backups")
}

fn filename(now: i64) -> Result<String, BackupError> {
    let date = DateTime::<Utc>::from_timestamp(now, 0)
        .ok_or_else(|| BackupError::Configuration("Invalid backup date".into()))?;
    Ok(format!("{PREFIX}{}.json", date.format("%Y-%m-%d")))
}

/// Atomic replacement leaves an existing backup intact if writing fails.
pub fn write_private_file(path: &Path, data: &[u8]) -> Result<(), BackupError> {
    let parent = path.parent().ok_or_else(|| BackupError::Configuration("Invalid backup path".into()))?;
    let temporary = parent.join(format!(".proton-backup-{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)] {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary)?;
        file.write_all(data)?;
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        fs::File::open(parent)?.sync_all()?;
        Ok::<_, std::io::Error>(())
    })();
    if result.is_err() { let _ = fs::remove_file(&temporary); }
    result.map_err(Into::into)
}

fn write_daily(db: &Database, key: &[u8], password: &str, directory: &Path, now: i64) -> Result<PathBuf, BackupError> {
    let items = db.list_items(key)?;
    let json = Zeroizing::new(BackupManager::export_encrypted_json(&items, password)?);
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)] {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(directory)?;
    let path = directory.join(filename(now)?);
    write_private_file(&path, json.as_bytes())?;
    prune(directory)?;
    Ok(path)
}

fn prune(directory: &Path) -> Result<(), BackupError> {
    let mut backups = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() { continue; }
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue; };
        let Some(date) = name.strip_prefix(PREFIX).and_then(|value| value.strip_suffix(".json")) else { continue; };
        if date.len() == 10 && NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok() {
            backups.push(entry.path());
        }
    }
    backups.sort();
    let excess = backups.len().saturating_sub(KEEP);
    for path in backups.into_iter().take(excess) { fs::remove_file(path)?; }
    Ok(())
}

pub fn enable(db: &Database, key: &[u8], password: &str, directory: &Path, now: i64) -> Result<PathBuf, BackupError> {
    if password.is_empty() { return Err(BackupError::Configuration("Enter a backup password".into())); }
    let encoded_password = hex::encode(encrypt(password.as_bytes(), key, EncryptionTag::BackupPassword)?);
    let directory_text = directory.to_str().ok_or_else(|| BackupError::Configuration("Invalid backup folder name".into()))?;
    let path = write_daily(db, key, password, directory, now)?;
    db.update_settings(&[
        ("auto_backup", Some("true")),
        ("backup_password", Some(&encoded_password)),
        ("backup_directory", Some(directory_text)),
        ("last_backup_epoch", Some(&now.to_string())),
    ])?;
    Ok(path)
}

pub fn disable(db: &Database) -> Result<(), BackupError> {
    db.update_settings(&[("auto_backup", Some("false")), ("backup_password", None)])?;
    Ok(())
}

fn password(db: &Database, key: &[u8]) -> Result<Zeroizing<String>, BackupError> {
    let value = db.get_setting("backup_password")?
        .ok_or_else(|| BackupError::Configuration("Set up a password for automatic backups".into()))?;
    let bytes = hex::decode(value).map_err(|_| BackupError::Configuration("Invalid backup settings".into()))?;
    let decrypted = decrypt(&bytes, key, EncryptionTag::BackupPassword)?;
    String::from_utf8(decrypted).map(Zeroizing::new)
        .map_err(|_| BackupError::Configuration("Invalid backup password data".into()))
}

pub fn change_directory(db: &Database, key: &[u8], directory: &Path, now: i64) -> Result<PathBuf, BackupError> {
    let password = password(db, key)?;
    enable(db, key, &password, directory, now)
}

pub fn run_due(db: &Database, key: &[u8], now: i64) -> Result<Option<PathBuf>, BackupError> {
    if db.get_setting("auto_backup")?.as_deref() != Some("true") { return Ok(None); }
    let directory = db.get_setting("backup_directory")?
        .map(PathBuf::from).ok_or_else(|| BackupError::Configuration("Choose a backup folder".into()))?;
    let last = db.get_setting("last_backup_epoch")?.and_then(|value| value.parse::<i64>().ok());
    let path = directory.join(filename(now)?);
    if last.is_some_and(|last| last.div_euclid(86400) == now.div_euclid(86400)) && path.is_file() {
        return Ok(None);
    }
    let password = password(db, key)?;
    let path = write_daily(db, key, &password, &directory, now)?;
    db.set_setting("last_backup_epoch", &now.to_string())?;
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_daily_backups_keep_five_and_preserve_other_files() {
        let directory = std::env::temp_dir().join(format!("proton-backups-test-{}", uuid::Uuid::new_v4()));
        let db = Database::open_in_memory().unwrap();
        let key = crate::generate_encryption_key();
        let now = 1_794_096_000; // 2026-11-08 UTC
        let item = BackupManager::import_data(b"{\"version\":1,\"entries\":[]}", None, None);
        let _ = item; // Empty vaults are valid backups too.
        let first = enable(&db, &key, "backup test password", &directory, now).unwrap();
        let encrypted = fs::read(&first).unwrap();
        assert!(BackupManager::import_data(&encrypted, None, None).is_err());
        assert!(BackupManager::import_data(&encrypted, None, Some("wrong password")).is_err());
        assert!(BackupManager::import_data(&encrypted, None, Some("backup test password")).unwrap().is_empty());
        assert!(!db.get_setting("backup_password").unwrap().unwrap().contains("backup test password"));
        assert!(run_due(&db, &key, now + 60).unwrap().is_none());
        for days in 1..=6 {
            fs::write(directory.join(filename(now - days * 86400).unwrap()), &encrypted).unwrap();
        }
        fs::write(directory.join("keep-this.json"), b"unrelated").unwrap();
        assert!(run_due(&db, &key, now + 86400).unwrap().is_some());
        let files: Vec<_> = fs::read_dir(&directory).unwrap().map(Result::unwrap).collect();
        assert_eq!(files.len(), KEEP + 1);
        assert_eq!(fs::read(directory.join("keep-this.json")).unwrap(), b"unrelated");
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&first).unwrap().permissions().mode() & 0o777, 0o600);
        }
        disable(&db).unwrap();
        assert!(run_due(&db, &key, now + 2 * 86400).unwrap().is_none());
        assert!(db.get_setting("backup_password").unwrap().is_none());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn failed_backup_does_not_enable_automatic_backups() {
        let directory = std::env::temp_dir().join(format!("proton-backup-failure-{}", uuid::Uuid::new_v4()));
        fs::write(&directory, b"not a directory").unwrap();
        let db = Database::open_in_memory().unwrap();
        assert!(enable(&db, &[42; 32], "password", &directory, 1_794_096_000).is_err());
        assert!(db.get_setting("auto_backup").unwrap().is_none());
        fs::remove_file(directory).unwrap();
    }
}
