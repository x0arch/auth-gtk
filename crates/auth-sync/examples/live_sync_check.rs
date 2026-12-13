use auth_core::{AuthenticatorClient, AuthenticatorItem, Database, EntryPayload, EntryType, HashAlgorithm, KeyringAdapter, SyncState};
use auth_sync::{ProtonApiClient, RemoteEntryModel, SyncEngine};
use reqwest::Method;
use serde_json::{json, Value};
use std::{collections::BTreeMap, error::Error};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

async fn snapshot(client: &ProtonApiClient) -> Result<Vec<RemoteEntryModel>> {
    let mut entries = Vec::new();
    let mut cursor = String::new();
    loop {
        let path = if cursor.is_empty() { "authenticator/v1/entry".into() }
            else { format!("authenticator/v1/entry?Since={}", urlencoding::encode(&cursor)) };
        let response: Value = client.request(Method::GET, &path, None).await?;
        let page = &response["Entries"];
        let batch: Vec<RemoteEntryModel> = serde_json::from_value(page["Entries"].clone())?;
        if batch.is_empty() && entries.len() < page["Total"].as_u64().unwrap_or(0) as usize {
            return Err("Incomplete snapshot".into());
        }
        entries.extend(batch);
        if entries.len() >= page["Total"].as_u64().ok_or("Missing count")? as usize { break; }
        let next = page["LastID"].as_str().ok_or("Missing cursor")?;
        if next.is_empty() || next == cursor { return Err("Invalid cursor".into()); }
        cursor = next.into();
    }
    Ok(entries)
}

fn fingerprint(entries: &[RemoteEntryModel]) -> Result<BTreeMap<String, Value>> {
    entries.iter().map(|e| Ok((e.id.clone(), serde_json::to_value(e)?))).collect()
}

async fn check(engine: &mut SyncEngine, db: &Database, key: &[u8], marker: &str, remote_id: &mut Option<String>) -> Result<()> {
    engine.connect().await?;
    let baseline = snapshot(&engine.client).await?;
    println!("Live connection, account key verification and decryption: OK ({} entries)", baseline.len());
    let uri = format!(
        "otpauth://totp/Temporary%20sync%20verification:{}?secret=JBSWY3DPEHPK3PXP&issuer=Temporary%20sync%20verification", marker
    );
    AuthenticatorClient::new().entry_from_uri(uri.clone())?;
    let test = AuthenticatorItem {
        payload: EntryPayload { id: marker.into(), name: marker.into(), issuer: "Temporary sync verification".into(),
            secret: "JBSWY3DPEHPK3PXP".into(), note: String::new(), uri, period: 30, digits: 6,
            algorithm: HashAlgorithm::Sha1, entry_type: EntryType::Totp },
        sync_metadata: None, local_modify_time: None, sort_order: baseline.len() as i64,
    };
    // The local identity is unique. All real entries are already Synced in this isolated DB.
    db.insert_item(&test, key)?;
    let outcome = engine.sync_all().await?;
    if let Some(err) = outcome.error { return Err(err.into()); }
    let saved = db.get_item(marker, key)?.ok_or("Upload missing")?;
    let metadata = saved.sync_metadata.as_ref().ok_or("Upload metadata missing")?;
    *remote_id = Some(metadata.entry_id.clone());
    if metadata.state != SyncState::Synced { return Err("Upload pending".into()); }
    let revision = metadata.revision;

    // A second independent database behaves like another device.
    let second_db = Database::open_in_memory()?;
    second_db.set_setting("sync_session", &db.get_setting("sync_session")?.ok_or("No session")?)?;
    let mut second = SyncEngine::restore(second_db.clone(), zeroize::Zeroizing::new(key.to_vec()))?.ok_or("No second session")?;
    second.connect().await?;
    let received = second_db.get_item(marker, key)?.ok_or("Second device did not receive entry")?;
    if received.payload.uri != saved.payload.uri { return Err("Downloaded content mismatch".into()); }
    println!("Upload and download into independent device database: OK");

    let mut edited = saved;
    edited.payload.note = "Temporary verification updated".into();
    edited.local_modify_time = Some(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs() as i64 + 1);
    edited.sync_metadata.as_mut().unwrap().state = SyncState::PendingSync;
    db.update_item(&edited, key)?;
    let outcome = engine.sync_all().await?;
    if let Some(err) = outcome.error { return Err(err.into()); }
    let outcome = second.sync_all().await?;
    if let Some(err) = outcome.error { return Err(err.into()); }
    let received = second_db.get_item(marker, key)?.ok_or("Updated entry missing")?;
    if received.payload.note != edited.payload.note || received.sync_metadata.as_ref().unwrap().revision <= revision {
        return Err("Update or revision mismatch".into());
    }
    println!("Edit, revision increment and second-device update: OK");

    let mut deleted = received;
    deleted.sync_metadata.as_mut().unwrap().state = SyncState::PendingToDelete;
    second_db.update_item(&deleted, key)?;
    let outcome = second.sync_all().await?;
    if let Some(err) = outcome.error { return Err(err.into()); }
    let outcome = engine.sync_all().await?;
    if let Some(err) = outcome.error { return Err(err.into()); }
    if second_db.get_item(marker, key)?.is_some() || db.get_item(marker, key)?.is_some() {
        return Err("Deletion did not propagate".into());
    }
    let after = snapshot(&engine.client).await?;
    if fingerprint(&baseline)? != fingerprint(&after)? { return Err("Cloud snapshot changed after cleanup".into()); }
    *remote_id = None;
    println!("Deletion propagation, temporary-entry cleanup, real entries unchanged: OK");
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let db_path = std::env::var_os("PROTON_AUTH_DB")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(auth_core::db::default_db_path);
    let source = Database::open(&db_path)?;
    let key = KeyringAdapter::default().get_key()?.ok_or("Storage key unavailable")?;
    let db = Database::open_in_memory()?;
    db.set_setting("sync_session", &source.get_setting("sync_session")?.ok_or("Sign-in required")?)?;
    let mut engine = SyncEngine::restore(db.clone(), zeroize::Zeroizing::new(key.to_vec()))?.ok_or("No session")?;
    let marker = format!("live-sync-check-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos());
    let mut remote_id = None;
    let result = check(&mut engine, &db, &key, &marker, &mut remote_id).await;
    if result.is_err() {
        // A response may be lost after a successful write; recover only our unique identity.
        if remote_id.is_none() {
            let recovery_db = Database::open_in_memory()?;
            engine.persist()?;
            recovery_db.set_setting("sync_session", &db.get_setting("sync_session")?.ok_or("No recovery session")?)?;
            let mut recovery = SyncEngine::restore(recovery_db.clone(), zeroize::Zeroizing::new(key.to_vec()))?.ok_or("No recovery engine")?;
            recovery.connect().await?;
            remote_id = recovery_db.get_item(&marker, &key)?.and_then(|i| i.sync_metadata.map(|m| m.entry_id));
        }
        if let Some(id) = &remote_id {
            let _: Value = engine.client.request(Method::DELETE, "authenticator/v1/entry/bulk", Some(json!({"EntryIDs":[id]}))).await?;
            if snapshot(&engine.client).await?.iter().any(|e| &e.id == id) { return Err("Temporary cleanup failed".into()); }
            println!("Temporary entry removed after failed verification");
        }
    }
    // Keep any refreshed credentials, without touching the user's cards.
    engine.persist()?;
    source.set_setting("sync_session", &db.get_setting("sync_session")?.ok_or("No saved session")?)?;
    result
}
