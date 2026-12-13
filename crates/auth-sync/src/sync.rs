use crate::client::{ProtonApiClient, Session, SyncClientError};
use auth_core::{Database, DbError, AuthenticatorItem, EntryPayload, EntryType, HashAlgorithm, ItemSyncMetadata, SyncState};
use auth_core::crypto::{encrypt, decrypt, EncryptionTag};
use proton_authenticator::{AuthenticatorEntry, AuthenticatorEntryContent};
use proton_authenticator::operations::{calculate_operations_to_perform, AuthenticatorEntryState, AuthenticatorOperation, EntryOperation, LocalEntry, RemoteEntry};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use pgp::{composed::{Deserializable, Message, SignedSecretKey}, types::{PublicKeyTrait, SecretKeyTrait}, ser::Serialize as PgpSerialize};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use zeroize::Zeroizing;

const BULK_BATCH_SIZE: usize = 100;

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error(transparent)] Client(#[from] SyncClientError),
    #[error(transparent)] Db(#[from] DbError),
    #[error(transparent)] Crypto(#[from] auth_core::CryptoError),
    #[error(transparent)] Json(#[from] serde_json::Error),
    #[error("Invalid encrypted data")] Encoding(#[from] base64::DecodeError),
    #[error("{0}")] Protocol(String),
}
fn invalid(message: &str) -> SyncError { SyncError::Protocol(message.into()) }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all="PascalCase")]
pub struct RemoteEntryModel {
    #[serde(rename="EntryID")] pub id: String,
    #[serde(rename="AuthenticatorKeyID")] pub key_id: String,
    pub content: String,
    pub revision: u32,
    pub modify_time: i64,
    pub content_format_version: u32,
}
#[derive(Deserialize)]
#[serde(rename_all="PascalCase")]
struct RemoteKey { #[serde(rename="KeyID")] id: String, #[serde(rename="UserKeyID")] user_id: String, key: String }

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SyncOutcome {
    pub changed: bool,
    pub ui_changed: bool,
    pub needs_resync: bool,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct StoreRemoteResult {
    ui_changed: bool,
    needs_resync: bool,
    orphaned_deleted: bool,
}

fn record_error(outcome: &mut SyncOutcome, context: &str, err: impl std::fmt::Display) {
    let message = err.to_string();
    log::error!("{context}: {message}");
    if outcome.error.is_none() {
        outcome.error = Some(message);
    }
}

fn should_fallback_per_item(err: &SyncError) -> bool {
    matches!(
        err,
        SyncError::Client(SyncClientError::Api { code, .. })
            if *code != 429 && !(500..600).contains(code)
    )
}

pub struct SyncEngine {
    pub client: ProtonApiClient,
    db: Database,
    storage_key: Zeroizing<Vec<u8>>,
    primary_key: Option<String>,
}
impl SyncEngine {
    pub fn new(client: ProtonApiClient, db: Database, storage_key: Zeroizing<Vec<u8>>) -> Self {
        Self { client, db, storage_key, primary_key: None }
    }
    pub fn restore(db: Database, storage_key: Zeroizing<Vec<u8>>) -> Result<Option<Self>,SyncError> {
        let Some(encoded) = db.get_setting("sync_session")?.filter(|s| !s.is_empty()) else { return Ok(None); };
        let data = decrypt(&B64.decode(encoded)?, &storage_key, EncryptionTag::SyncSession)?;
        let session: Session = serde_json::from_slice(&data)?;
        let mut client = ProtonApiClient::default(); client.session = Some(session);
        Ok(Some(Self::new(client,db,storage_key)))
    }
    pub fn persist(&self) -> Result<(),SyncError> {
        let session = self.client.session.as_ref().ok_or(SyncClientError::Unauthorized)?;
        let data = encrypt(&serde_json::to_vec(session)?, &self.storage_key, EncryptionTag::SyncSession)?;
        self.db.set_setting("sync_session", &B64.encode(data))?;
        Ok(())
    }
    async fn authed_request<T: serde::de::DeserializeOwned>(
        &mut self,
        method: Method,
        path: &str,
        data: Option<Value>,
    ) -> Result<T, SyncError> {
        match self.client.request(method.clone(), path, data.clone()).await {
            Err(SyncClientError::Unauthorized) => {
                self.client.refresh().await?;
                self.persist()?;
                Ok(self.client.request(method, path, data).await?)
            }
            Ok(val) => Ok(val),
            Err(e) => Err(e.into()),
        }
    }
    pub async fn connect(&mut self) -> Result<(),SyncError> {
        self.fetch_keys().await?;
        let outcome = self.sync_all().await?;
        self.persist()?;
        if let Some(err) = outcome.error {
            return Err(SyncError::Protocol(err));
        }
        Ok(())
    }
    async fn fetch_keys(&mut self) -> Result<(),SyncError> {
        let response: Value = self.authed_request(Method::GET, "core/v4/users", None).await?;
        let user = &response["User"];
        let session = self.client.session.as_mut().ok_or(SyncClientError::Unauthorized)?;
        if user["ID"].as_str() != Some(&session.user_id) { return Err(invalid("Session user mismatch")); }
        session.email = user["Email"].as_str().or(user["Name"].as_str()).unwrap_or("").into();
        let password = session.key_password.clone();
        let user_keys = user["Keys"].as_array().ok_or_else(||invalid("Missing user keys"))?;
        let mut keys = Vec::new();
        for k in user_keys {
            if k["Active"].as_u64() == Some(0) { continue; }
            let Some(armor) = k["PrivateKey"].as_str() else { continue; };
            let (key,_) = SignedSecretKey::from_string(armor).map_err(|_|invalid("Cannot read account key"))?;
            key.verify().map_err(|_|invalid("Account key verification failed"))?;
            keys.push((k["ID"].as_str().ok_or_else(||invalid("Missing key ID"))?.to_owned(),key,k["Primary"].as_u64()==Some(1)));
        }
        keys.sort_by_key(|k| !k.2);
        let (primary_id, primary,_) = keys.first().ok_or_else(||invalid("No active account key"))?;
        let response: Value = self.authed_request(Method::GET, "authenticator/v1/key", None).await?;
        let remote: Vec<RemoteKey> = serde_json::from_value(response["Keys"]["Keys"].clone())?;
        for remote in &remote {
            let Some((_,key,_))=keys.iter().find(|k|k.0==remote.user_id) else { continue; };
            let bytes = B64.decode(&remote.key)?;
            let message = Message::from_bytes(bytes.as_slice()).map_err(|_|invalid("Cannot read sync key"))?;
            let (message,_) = message.decrypt(||password.clone(), &[key]).map_err(|_|invalid("Cannot decrypt sync key"))?;
            let message = message.decompress().map_err(|_|invalid("Cannot decompress sync key"))?;
            if message.verify(key).is_err() && !key.secret_subkeys.iter().any(|s|message.verify(s).is_ok()) {
                return Err(invalid("Sync key signature verification failed"));
            }
            let content = message.get_content().map_err(|_|invalid("Invalid sync key"))?.ok_or_else(||invalid("Empty sync key"))?;
            if content.len()!=32 {return Err(invalid("Invalid sync key length"));}
            self.db.store_remote_key(&remote.id,&remote.user_id,&content,&self.storage_key)?;
            if &remote.user_id==primary_id {self.primary_key=Some(remote.id.clone());}
        }
        if self.primary_key.is_none() {
            // Never replace an existing key that could not be decrypted.
            if remote.iter().any(|r|&r.user_id==primary_id) {return Err(invalid("Cannot unlock existing sync key"));}
            let raw = auth_core::crypto::generate_encryption_key();
            let signed = Message::new_literal_bytes("", &raw).sign(rand08::thread_rng(),primary,||password.clone(),pgp::crypto::hash::HashAlgorithm::SHA2_256)
                .map_err(|_|invalid("Cannot sign sync key"))?;
            let subkey = primary.secret_subkeys.iter().find(|s|s.is_encryption_key());
            let encrypted = if let Some(subkey)=subkey {
                signed.encrypt_to_keys_seipdv1(rand08::thread_rng(),pgp::crypto::sym::SymmetricKeyAlgorithm::AES256,&[&subkey.public_key()])
            } else {
                signed.encrypt_to_keys_seipdv1(rand08::thread_rng(),pgp::crypto::sym::SymmetricKeyAlgorithm::AES256,&[primary])
            }.map_err(|_|invalid("Cannot encrypt sync key"))?;
            let response: Value = self.authed_request(Method::POST, "authenticator/v1/key", Some(json!({"Key":B64.encode(encrypted.to_bytes().map_err(|_|invalid("Cannot encode sync key"))?)}))).await?;
            let key: RemoteKey=serde_json::from_value(response["Key"].clone())?;
            self.db.store_remote_key(&key.id,&key.user_id,&raw,&self.storage_key)?;
            self.primary_key=Some(key.id);
        }
        Ok(())
    }
    fn decode(&self, remote:&RemoteEntryModel) -> Result<AuthenticatorEntry,SyncError> {
        if remote.content_format_version!=1 {return Err(invalid("Unsupported entry format"));}
        let key=self.db.get_remote_key(&remote.key_id,&self.storage_key)?.ok_or_else(||invalid("Missing sync key"))?;
        let data=decrypt(&B64.decode(&remote.content)?, &key, EncryptionTag::Entry)?;
        AuthenticatorEntry::deserialize(&data).map_err(|_|invalid("Invalid remote entry"))
    }
    async fn decode_with_key_retry(
        &mut self,
        remote: &RemoteEntryModel,
        keys_refreshed: &mut bool,
    ) -> Result<AuthenticatorEntry, SyncError> {
        if remote.content_format_version != 1 {
            return Err(invalid("Unsupported entry format"));
        }
        if self.db.get_remote_key(&remote.key_id, &self.storage_key)?.is_none() && !*keys_refreshed {
            self.fetch_keys().await?;
            *keys_refreshed = true;
        }
        self.decode(remote)
    }
    async fn fetch_entries(&mut self) -> Result<Vec<RemoteEntryModel>, SyncError> {
        let mut entries = Vec::new();
        let mut cursor = String::new();
        let mut seen = HashSet::new();
        loop {
            let path = if cursor.is_empty() {
                "authenticator/v1/entry".into()
            } else {
                format!("authenticator/v1/entry?Since={}", urlencoding::encode(&cursor))
            };
            let value: Value = self.authed_request(Method::GET, &path, None).await?;
            let page = &value["Entries"];
            let total = page["Total"]
                .as_u64()
                .ok_or_else(|| invalid("Missing sync entry count"))? as usize;
            let batch: Vec<RemoteEntryModel> = serde_json::from_value(page["Entries"].clone())?;
            let empty = batch.is_empty();
            entries.extend(batch);
            if empty {
                if entries.len() < total {
                    return Err(invalid("Incomplete sync snapshot"));
                }
                break;
            }
            if entries.len() >= total {
                break;
            }
            let next = page["LastID"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let Some(next) = next else {
                if entries.len() < total {
                    return Err(invalid("Incomplete sync snapshot"));
                }
                break;
            };
            if !seen.insert(next.clone()) {
                return Err(invalid("Invalid sync pagination"));
            }
            cursor = next;
        }
        let mut ids = HashSet::new();
        if entries.iter().any(|e| !ids.insert(&e.id)) {
            return Err(invalid("Duplicate remote entries"));
        }
        Ok(entries)
    }
    pub async fn sync_all(&mut self) -> Result<SyncOutcome,SyncError> {
        let mut keys_refreshed = false;
        if self.primary_key.is_none() {
            self.fetch_keys().await?;
            keys_refreshed = true;
        }
        let remotes=self.fetch_entries().await?;
        // Decode the entire snapshot before applying operations: partial reads must never cause deletions.
        // Deduplicate remote entries sharing the same logical entry.id, keeping highest (modify_time, revision).
        let mut remote_entries: Vec<RemoteEntry> = Vec::new();
        let mut by_remote: HashMap<String, (&RemoteEntryModel, i64)> = HashMap::new();
        let mut index_by_entry_id: HashMap<String, usize> = HashMap::new();
        for (index,remote) in remotes.iter().enumerate() {
            let entry=self.decode_with_key_retry(remote, &mut keys_refreshed).await?;
            if let Some(&existing_idx) = index_by_entry_id.get(&entry.id) {
                let existing = &remote_entries[existing_idx];
                if (remote.modify_time, remote.revision) > (existing.modify_time, existing.revision) {
                    let old_remote_id = existing.remote_id.clone();
                    by_remote.remove(&old_remote_id);
                    remote_entries[existing_idx] = RemoteEntry {
                        remote_id: remote.id.clone(),
                        revision: remote.revision,
                        modify_time: remote.modify_time,
                        entry,
                    };
                    by_remote.insert(remote.id.clone(), (remote, index as i64));
                }
            } else {
                let idx = remote_entries.len();
                index_by_entry_id.insert(entry.id.clone(), idx);
                remote_entries.push(RemoteEntry {
                    remote_id: remote.id.clone(),
                    revision: remote.revision,
                    modify_time: remote.modify_time,
                    entry,
                });
                by_remote.insert(remote.id.clone(), (remote, index as i64));
            }
        }
        let local=self.db.list_items(&self.storage_key)?;
        let local_entries=local.iter().map(|item| Ok(LocalEntry {
            entry: to_entry(item)?,
            state:match item.sync_metadata.as_ref().map(|m|m.state).unwrap_or(SyncState::PendingSync) {
                SyncState::Synced=>AuthenticatorEntryState::Synced,SyncState::PendingSync=>AuthenticatorEntryState::PendingSync,SyncState::PendingToDelete=>AuthenticatorEntryState::PendingToDelete },
            modify_time:item.sync_metadata.as_ref().map(|m|m.modify_time).unwrap_or(0),local_modify_time:item.local_modify_time,
        })).collect::<Result<Vec<_>,SyncError>>()?;

        let mut outcome = SyncOutcome::default();
        let mut upserts = Vec::new();
        let mut local_deletes = Vec::new();
        let mut remote_deletes = Vec::new();
        let mut push_creates = Vec::new();
        let mut push_updates = Vec::new();

        for op in calculate_operations_to_perform(remote_entries, local_entries) {
            match op.operation {
                AuthenticatorOperation::Upsert => upserts.push(op),
                AuthenticatorOperation::DeleteLocal => local_deletes.push(op),
                AuthenticatorOperation::DeleteLocalAndRemote => remote_deletes.push(op),
                AuthenticatorOperation::Push => {
                    if op.remote_id.is_some() {
                        push_updates.push(op);
                    } else {
                        push_creates.push(op);
                    }
                }
            }
        }

        for op in upserts {
            let before = local.iter().find(|i| i.id() == op.entry.id);
            match self.db.get_item(&op.entry.id, &self.storage_key) {
                Ok(current) if current.as_ref() != before => {
                    outcome.needs_resync = true;
                    continue;
                }
                Ok(_) => {}
                Err(e) => {
                    record_error(&mut outcome, &format!("Upsert precheck failed for {}", op.entry.id), e);
                    continue;
                }
            }
            let res: Result<(), SyncError> = (|| {
                let (remote, order) = by_remote
                    .get(op.remote_id.as_ref().ok_or_else(|| invalid("Missing remote ID"))?)
                    .ok_or_else(|| invalid("Missing remote entry"))?;
                let store = self.store_remote(remote, *order, before)?;
                if store.ui_changed { outcome.ui_changed = true; }
                if store.needs_resync { outcome.needs_resync = true; }
                outcome.changed = true;
                Ok(())
            })();
            if let Err(e) = res {
                record_error(&mut outcome, &format!("Upsert failed for {}", op.entry.id), e);
            }
        }

        for op in local_deletes {
            let before = local.iter().find(|i| i.id() == op.entry.id);
            match self.db.get_item(&op.entry.id, &self.storage_key) {
                Ok(current) if current.as_ref() != before => {
                    outcome.needs_resync = true;
                    continue;
                }
                Ok(_) => {}
                Err(e) => {
                    record_error(&mut outcome, &format!("DeleteLocal precheck failed for {}", op.entry.id), e);
                    continue;
                }
            }
            if let Err(e) = self.db.delete_item(&op.entry.id) {
                record_error(&mut outcome, &format!("DeleteLocal failed for {}", op.entry.id), e);
                continue;
            }
            outcome.changed = true;
            outcome.ui_changed = true;
        }

        for chunk in remote_deletes.chunks(BULK_BATCH_SIZE) {
            self.delete_remote_batch(chunk, &local, true, &mut outcome).await;
        }

        let fallback_order = remotes.len() as i64;
        for chunk in push_creates.chunks(BULK_BATCH_SIZE) {
            self.push_create_batch(chunk, &local, fallback_order, true, &mut outcome).await;
        }

        for chunk in push_updates.chunks(BULK_BATCH_SIZE) {
            self.push_update_batch(chunk, &local, &by_remote, fallback_order, true, &mut outcome).await;
        }

        Ok(outcome)
    }
    async fn delete_remote_batch(
        &mut self,
        chunk: &[EntryOperation],
        local: &[AuthenticatorItem],
        allow_fallback: bool,
        outcome: &mut SyncOutcome,
    ) {
        let mut eligible: Vec<(&EntryOperation, Option<&AuthenticatorItem>, String)> = Vec::new();
        for op in chunk {
            let before = local.iter().find(|i| i.id() == op.entry.id);
            match self.db.get_item(&op.entry.id, &self.storage_key) {
                Ok(current) if current.as_ref() != before => {
                    outcome.needs_resync = true;
                    continue;
                }
                Ok(_) => {}
                Err(e) => {
                    record_error(outcome, &format!("DeleteLocalAndRemote precheck failed for {}", op.entry.id), e);
                    continue;
                }
            }
            let Some(remote_id) = op.remote_id.clone() else {
                record_error(outcome, &format!("DeleteLocalAndRemote failed for {}", op.entry.id), invalid("Missing deletion ID"));
                continue;
            };
            eligible.push((op, before, remote_id));
        }
        if eligible.is_empty() {
            return;
        }
        let ids: Vec<&str> = eligible.iter().map(|(_, _, id)| id.as_str()).collect();
        match self.authed_request::<Value>(Method::DELETE, "authenticator/v1/entry/bulk", Some(json!({"EntryIDs": ids}))).await {
            Ok(_) => {
                for (op, before, _) in eligible {
                    match self.db.get_item(&op.entry.id, &self.storage_key) {
                        Ok(current) if current.as_ref() == before => {
                            if let Err(e) = self.db.delete_item(&op.entry.id) {
                                record_error(outcome, &format!("DeleteLocalAndRemote local cleanup failed for {}", op.entry.id), e);
                            } else {
                                outcome.changed = true;
                            }
                        }
                        Ok(_) => {
                            outcome.needs_resync = true;
                        }
                        Err(e) => {
                            record_error(outcome, &format!("DeleteLocalAndRemote postcheck failed for {}", op.entry.id), e);
                        }
                    }
                }
            }
            Err(e) => {
                if allow_fallback && eligible.len() > 1 && should_fallback_per_item(&e) {
                    log::error!("Bulk DeleteLocalAndRemote failed for {} items, retrying individually: {e}", eligible.len());
                    for (op, _, _) in eligible {
                        Box::pin(self.delete_remote_batch(std::slice::from_ref(op), local, false, outcome)).await;
                    }
                } else {
                    let target = eligible.first().map(|(op, _, _)| op.entry.id.as_str()).unwrap_or("batch");
                    record_error(outcome, &format!("DeleteLocalAndRemote failed for {target}"), e);
                }
            }
        }
    }
    async fn push_create_batch(
        &mut self,
        chunk: &[EntryOperation],
        local: &[AuthenticatorItem],
        fallback_order: i64,
        allow_fallback: bool,
        outcome: &mut SyncOutcome,
    ) {
        let Some(primary_key_id) = self.primary_key.clone() else {
            record_error(outcome, "Push create failed", invalid("Missing primary key"));
            return;
        };
        let key = match self.db.get_remote_key(&primary_key_id, &self.storage_key) {
            Ok(Some(key)) => key,
            Ok(None) => {
                record_error(outcome, "Push create failed", invalid("Missing encryption key"));
                return;
            }
            Err(e) => {
                record_error(outcome, "Push create key lookup failed", e);
                return;
            }
        };
        let mut eligible: Vec<(&EntryOperation, Option<&AuthenticatorItem>)> = Vec::new();
        let mut payloads: Vec<Value> = Vec::new();
        for op in chunk {
            let before = local.iter().find(|i| i.id() == op.entry.id);
            match self.db.get_item(&op.entry.id, &self.storage_key) {
                Ok(current) if current.as_ref() != before => {
                    outcome.needs_resync = true;
                    continue;
                }
                Ok(_) => {}
                Err(e) => {
                    record_error(outcome, &format!("Push precheck failed for {}", op.entry.id), e);
                    continue;
                }
            }
            let encoded = match op.entry.clone().serialize() {
                Ok(bytes) => bytes,
                Err(_) => {
                    record_error(outcome, &format!("Push failed for {}", op.entry.id), invalid("Invalid local entry"));
                    continue;
                }
            };
            let encrypted = match encrypt(&encoded, &key, EncryptionTag::Entry) {
                Ok(bytes) => bytes,
                Err(e) => {
                    record_error(outcome, &format!("Push encrypt failed for {}", op.entry.id), e);
                    continue;
                }
            };
            payloads.push(json!({
                "AuthenticatorKeyID": primary_key_id,
                "Content": B64.encode(encrypted),
                "ContentFormatVersion": 1
            }));
            eligible.push((op, before));
        }
        if eligible.is_empty() {
            return;
        }
        let value = match self.authed_request::<Value>(Method::POST, "authenticator/v1/entry/bulk", Some(json!({"Entries": payloads}))).await {
            Ok(v) => v,
            Err(e) => {
                if allow_fallback && eligible.len() > 1 && should_fallback_per_item(&e) {
                    log::error!("Bulk Push create rejected by API for {} items, retrying individually: {e}", eligible.len());
                    for (op, _) in eligible {
                        Box::pin(self.push_create_batch(std::slice::from_ref(op), local, fallback_order, false, outcome)).await;
                    }
                } else {
                    let target = eligible.first().map(|(op, _)| op.entry.id.as_str()).unwrap_or("batch");
                    record_error(outcome, &format!("Push failed for {target}"), e);
                }
                return;
            }
        };
        let response: Vec<RemoteEntryModel> = match serde_json::from_value(value["Entries"].clone()) {
            Ok(r) => r,
            Err(e) => {
                record_error(outcome, "Push create response parse failed", e);
                return;
            }
        };
        let mut matched: HashSet<String> = HashSet::new();
        let mut orphaned: Vec<RemoteEntryModel> = Vec::new();
        for remote in &response {
            let decoded = match self.decode(remote) {
                Ok(entry) => entry,
                Err(e) => {
                    record_error(outcome, &format!("Push create response decode failed for {}", remote.id), e);
                    continue;
                }
            };
            let Some((op, before)) = eligible.iter().find(|(op, _)| op.entry.id == decoded.id).copied() else {
                record_error(outcome, &format!("Push create response mismatch for {}", decoded.id), invalid("Write response identity mismatch"));
                continue;
            };
            matched.insert(op.entry.id.clone());
            match self.store_remote(remote, before.map(|i| i.sort_order).unwrap_or(fallback_order), before) {
                Ok(store) => {
                    outcome.changed = true;
                    if store.ui_changed { outcome.ui_changed = true; }
                    if store.needs_resync { outcome.needs_resync = true; }
                    if store.orphaned_deleted { orphaned.push(remote.clone()); }
                }
                Err(e) => {
                    record_error(outcome, &format!("Push create local store failed for {}", op.entry.id), e);
                }
            }
        }
        if matched.len() != eligible.len() {
            record_error(outcome, "Push create response count mismatch", invalid("Incomplete write response"));
        }
        if !orphaned.is_empty() {
            self.cleanup_orphaned_remotes(&orphaned, fallback_order, outcome).await;
        }
    }
    async fn cleanup_orphaned_remotes(
        &mut self,
        orphaned: &[RemoteEntryModel],
        fallback_order: i64,
        outcome: &mut SyncOutcome,
    ) {
        let orphan_ids: Vec<&str> = orphaned.iter().map(|r| r.id.as_str()).collect();
        if let Err(e) = self.authed_request::<Value>(Method::DELETE, "authenticator/v1/entry/bulk", Some(json!({"EntryIDs": orphan_ids}))).await {
            record_error(outcome, "Orphan remote delete failed after mid-flight local deletion", e);
            // Persist PendingToDelete tombstones so the next sync retries remote deletion without resurrecting in UI.
            for remote in orphaned {
                if let Ok(entry) = self.decode(remote) {
                    if let Ok(mut item) = from_entry(entry, fallback_order) {
                        item.sync_metadata = Some(ItemSyncMetadata {
                            entry_id: remote.id.clone(),
                            key_id: remote.key_id.clone(),
                            revision: remote.revision,
                            modify_time: remote.modify_time,
                            state: SyncState::PendingToDelete,
                        });
                        if self.db.get_item(item.id(), &self.storage_key).ok().flatten().is_none() {
                            let _ = self.db.insert_item(&item, &self.storage_key);
                            outcome.needs_resync = true;
                        }
                    }
                }
            }
        }
    }
    async fn push_update_batch(
        &mut self,
        chunk: &[EntryOperation],
        local: &[AuthenticatorItem],
        by_remote: &HashMap<String, (&RemoteEntryModel, i64)>,
        fallback_order: i64,
        allow_fallback: bool,
        outcome: &mut SyncOutcome,
    ) {
        let mut eligible: Vec<(&EntryOperation, Option<&AuthenticatorItem>)> = Vec::new();
        let mut payloads: Vec<Value> = Vec::new();
        for op in chunk {
            let before = local.iter().find(|i| i.id() == op.entry.id);
            match self.db.get_item(&op.entry.id, &self.storage_key) {
                Ok(current) if current.as_ref() != before => {
                    outcome.needs_resync = true;
                    continue;
                }
                Ok(_) => {}
                Err(e) => {
                    record_error(outcome, &format!("Push update precheck failed for {}", op.entry.id), e);
                    continue;
                }
            }
            let entry_res: Result<Value, SyncError> = (|| {
                let remote_id = op.remote_id.as_ref().ok_or_else(|| invalid("Missing remote ID"))?;
                let revision = op.revision.ok_or_else(|| invalid("Missing revision"))?;
                let key_id = by_remote
                    .get(remote_id)
                    .map(|r| r.0.key_id.clone())
                    .or_else(|| self.primary_key.clone())
                    .ok_or_else(|| invalid("Missing primary key"))?;
                let key = self.db.get_remote_key(&key_id, &self.storage_key)?.ok_or_else(|| invalid("Missing encryption key"))?;
                let encoded = op.entry.clone().serialize().map_err(|_| invalid("Invalid local entry"))?;
                let content = B64.encode(encrypt(&encoded, &key, EncryptionTag::Entry)?);
                Ok(json!({
                    "EntryID": remote_id,
                    "AuthenticatorKeyID": key_id,
                    "Content": content,
                    "ContentFormatVersion": 1,
                    "LastRevision": revision
                }))
            })();
            match entry_res {
                Ok(payload) => {
                    payloads.push(payload);
                    eligible.push((op, before));
                }
                Err(e) => {
                    record_error(outcome, &format!("Push update failed for {}", op.entry.id), e);
                }
            }
        }
        if eligible.is_empty() {
            return;
        }
        let value = match self.authed_request::<Value>(Method::PUT, "authenticator/v1/entry/bulk", Some(json!({"Entries": payloads}))).await {
            Ok(v) => v,
            Err(e) => {
                if allow_fallback && eligible.len() > 1 && should_fallback_per_item(&e) {
                    log::error!("Bulk Push update failed for {} items, retrying individually: {e}", eligible.len());
                    for (op, _) in eligible {
                        Box::pin(self.push_update_batch(std::slice::from_ref(op), local, by_remote, fallback_order, false, outcome)).await;
                    }
                } else {
                    let target = eligible.first().map(|(op, _)| op.entry.id.as_str()).unwrap_or("batch");
                    record_error(outcome, &format!("Push update failed for {target}"), e);
                }
                return;
            }
        };
        let response: Vec<RemoteEntryModel> = match serde_json::from_value(value["Entries"].clone()) {
            Ok(r) => r,
            Err(e) => {
                record_error(outcome, "Push update response parse failed", e);
                return;
            }
        };
        let mut matched: HashSet<String> = HashSet::new();
        let mut orphaned: Vec<RemoteEntryModel> = Vec::new();
        for remote in &response {
            let decoded = match self.decode(remote) {
                Ok(entry) => entry,
                Err(e) => {
                    record_error(outcome, &format!("Push update response decode failed for {}", remote.id), e);
                    continue;
                }
            };
            let Some((op, before)) = eligible.iter().find(|(op, _)| op.entry.id == decoded.id).copied() else {
                record_error(outcome, &format!("Push update response mismatch for {}", decoded.id), invalid("Write response identity mismatch"));
                continue;
            };
            matched.insert(op.entry.id.clone());
            match self.store_remote(remote, before.map(|i| i.sort_order).unwrap_or(fallback_order), before) {
                Ok(store) => {
                    outcome.changed = true;
                    if store.ui_changed { outcome.ui_changed = true; }
                    if store.needs_resync { outcome.needs_resync = true; }
                    if store.orphaned_deleted { orphaned.push(remote.clone()); }
                }
                Err(e) => {
                    record_error(outcome, &format!("Push update local store failed for {}", op.entry.id), e);
                }
            }
        }
        if matched.len() != eligible.len() {
            record_error(outcome, "Push update response count mismatch", invalid("Incomplete write response"));
        }
        if !orphaned.is_empty() {
            self.cleanup_orphaned_remotes(&orphaned, fallback_order, outcome).await;
        }
    }
    fn store_remote(&self,remote:&RemoteEntryModel,order:i64,before:Option<&AuthenticatorItem>)->Result<StoreRemoteResult,SyncError>{
        let entry=self.decode(remote)?;
        let mut item=from_entry(entry,order)?;
        let current=self.db.get_item(item.id(),&self.storage_key)?;
        let changed=current.as_ref()!=before;
        if changed {
            if let Some(current)=current.as_ref(){
                item=current.clone();
            } else {
                return Ok(StoreRemoteResult { ui_changed: false, needs_resync: false, orphaned_deleted: true });
            }
        }
        let pending_delete = changed
            && current
                .as_ref()
                .and_then(|c| c.sync_metadata.as_ref())
                .is_some_and(|m| m.state == SyncState::PendingToDelete);
        item.sync_metadata=Some(ItemSyncMetadata{
            entry_id:remote.id.clone(),
            key_id:remote.key_id.clone(),
            revision:remote.revision,
            modify_time:remote.modify_time,
            state:if pending_delete {
                SyncState::PendingToDelete
            } else if changed {
                SyncState::PendingSync
            } else {
                SyncState::Synced
            },
        });
        if !changed{item.local_modify_time=None;}
        let ui_changed = current.as_ref().map(|c| c.payload != item.payload).unwrap_or(true);
        if current.is_some(){self.db.update_item(&item,&self.storage_key)?;}else{self.db.insert_item(&item,&self.storage_key)?;}
        Ok(StoreRemoteResult { ui_changed, needs_resync: changed, orphaned_deleted: false })
    }
}
fn to_entry(item:&AuthenticatorItem)->Result<AuthenticatorEntry,SyncError>{
    let mut entry = AuthenticatorEntry::from_uri_and_id(
        &item.payload.uri,
        if item.payload.note.is_empty(){None}else{Some(item.payload.note.clone())},
        item.payload.id.clone(),
    ).map_err(|_|invalid("Invalid local entry"))?;
    if let AuthenticatorEntryContent::Steam(ref mut steam) = entry.content {
        let trimmed = item.payload.name.trim();
        if !trimmed.is_empty() {
            steam.set_name(Some(trimmed.to_string()));
        }
    }
    Ok(entry)
}
fn from_entry(entry:AuthenticatorEntry,order:i64)->Result<AuthenticatorItem,SyncError>{
    let params=entry.get_totp_parameters().ok();
    let payload=EntryPayload{id:entry.id.clone(),name:entry.name(),issuer:entry.issuer(),secret:entry.secret(),note:entry.note.clone().unwrap_or_default(),uri:entry.uri(),period:entry.period() as u32,
        digits:params.as_ref().map(|p|p.digits as u32).unwrap_or(5),algorithm:params.as_ref().and_then(|p|HashAlgorithm::parse(&format!("{:?}",p.algorithm))).unwrap_or_default(),
        entry_type:if matches!(entry.content,AuthenticatorEntryContent::Steam(_)){EntryType::Steam}else{EntryType::Totp}};
    Ok(AuthenticatorItem{payload,sync_metadata:None,local_modify_time:None,sort_order:order})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::{Read, Write}, net::TcpListener, thread};

    const KEY: [u8; 32] = [42; 32];

    fn entry(id: &str, name: &str) -> AuthenticatorEntry {
        AuthenticatorEntry::from_uri_and_id(
            &format!("otpauth://totp/Test:{name}?secret=JBSWY3DPEHPK3PXP&issuer=Test&algorithm=SHA1&digits=6&period=30"),
            None, id.into(),
        ).unwrap()
    }

    // Encrypt fixtures with Proton's implementation, independently of the client.
    fn remote(entry: AuthenticatorEntry, revision: u32) -> RemoteEntryModel {
        let content = proton_authenticator::encrypt_entries(vec![entry.clone()], KEY.to_vec()).unwrap().remove(0);
        RemoteEntryModel {
            id: format!("remote-{}", entry.id), key_id: "key-1".into(),
            content: B64.encode(content), revision, modify_time: revision as i64 * 10,
            content_format_version: 1,
        }
    }

    type Response = (&'static str, Value, Option<AuthenticatorEntry>);
    fn server(responses: Vec<Response>) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let worker = thread::spawn(move || {
            for (expected, response, expected_entry) in responses {
                let (mut stream, _) = listener.accept().unwrap();
                stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
                let mut data = Vec::new();
                let end = loop {
                    let mut byte = [0];
                    stream.read_exact(&mut byte).unwrap();
                    data.push(byte[0]);
                    if data.ends_with(b"\r\n\r\n") {break data.len();}
                };
                let headers = String::from_utf8_lossy(&data);
                assert_eq!(headers.lines().next().unwrap(), format!("{expected} HTTP/1.1"));
                let length = headers.lines().find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length").then(|| value.trim().parse::<usize>().unwrap())
                }).unwrap_or(0);
                data.resize(end + length, 0);
                stream.read_exact(&mut data[end..]).unwrap();
                if let Some(expected_entry) = expected_entry {
                    let body: Value = serde_json::from_slice(&data[end..]).unwrap();
                    assert_eq!(body["Entries"][0]["AuthenticatorKeyID"], "key-1");
                    let encrypted = B64.decode(body["Entries"][0]["Content"].as_str().unwrap()).unwrap();
                    let entries = proton_authenticator::decrypt_entries(vec![encrypted], KEY.to_vec()).unwrap();
                    assert_eq!(entries, vec![expected_entry]);
                    if expected.starts_with("PUT") {
                        assert_eq!(body["Entries"][0]["LastRevision"], 1);
                        assert_eq!(body["Entries"][0]["EntryID"], "remote-local");
                    }
                }
                if expected.starts_with("DELETE") {
                    let body: Value = serde_json::from_slice(&data[end..]).unwrap();
                    assert_eq!(body["EntryIDs"], json!(["remote-local"]));
                }
                let response = serde_json::to_vec(&response).unwrap();
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", response.len()).unwrap();
                stream.write_all(&response).unwrap();
            }
        });
        (url, worker)
    }

    fn snapshot(entries: Vec<RemoteEntryModel>) -> Value {
        json!({"Code":1000,"Entries":{"Total":entries.len(),"Entries":entries,"LastID":""}})
    }

    fn engine(url: &str) -> SyncEngine {
        let db = Database::open_in_memory().unwrap();
        db.store_remote_key("key-1", "user-key", &KEY, &KEY).unwrap();
        let mut engine = SyncEngine::new(ProtonApiClient::new(url), db, Zeroizing::new(KEY.to_vec()));
        engine.primary_key = Some("key-1".into());
        engine
    }

    #[tokio::test]
    async fn fork_callback_checks_state_and_restores_encrypted_session() {
        // AES-GCM fixture generated with Python cryptography, pv=3 and AAD "fork".
        let payload = "AAECAwQFBgcICQoLNw8/LeVzQk3tRGmZtp6/oVmP4fu0a9gjW7ircFNbjD6D6QVUjNssjATFJW55mgQ=";
        let (url, worker) = server(vec![(
            "GET /auth/v4/sessions/forks/test-selector",
            json!({"Code":1000,"Payload":payload,"UID":"test-uid","AccessToken":"test-access","RefreshToken":"test-refresh","UserID":"test-user"}),
            None,
        )]);
        let mut client = ProtonApiClient::new(&url);
        let callback = format!("selector=test-selector&state=test-state&sk={}&pv=3", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(KEY));
        assert!(matches!(client.consume_fork(&callback, "wrong-state").await, Err(SyncClientError::InvalidCallback)));
        client.consume_fork(&callback, "test-state").await.unwrap();
        assert_eq!(client.session.as_ref().unwrap().key_password, "test-password");
        let db = Database::open_in_memory().unwrap();
        let engine = SyncEngine::new(client, db.clone(), Zeroizing::new(KEY.to_vec()));
        engine.persist().unwrap();
        assert!(!db.get_setting("sync_session").unwrap().unwrap().contains("test-access"));
        let restored = SyncEngine::restore(db.clone(), Zeroizing::new(KEY.to_vec())).unwrap().unwrap();
        assert_eq!(restored.client.session.unwrap().uid, "test-uid");
        assert!(SyncEngine::restore(db, Zeroizing::new(vec![0; 32])).is_err());
        worker.join().unwrap();
    }

    #[tokio::test]
    async fn create_edit_and_delete_use_proton_encryption_and_revisions() {
        let initial = entry("local", "initial");
        let edited = entry("local", "edited");
        let first = remote(initial.clone(), 1);
        let second = remote(edited.clone(), 2);
        let (url, worker) = server(vec![
            ("GET /authenticator/v1/entry", snapshot(vec![]), None),
            ("POST /authenticator/v1/entry/bulk", json!({"Code":1000,"Entries":[first.clone()]}), Some(initial.clone())),
            ("GET /authenticator/v1/entry", snapshot(vec![first]), None),
            ("PUT /authenticator/v1/entry/bulk", json!({"Code":1000,"Entries":[second.clone()]}), Some(edited.clone())),
            ("GET /authenticator/v1/entry", snapshot(vec![second]), None),
            ("DELETE /authenticator/v1/entry/bulk", json!({"Code":1000}), None),
        ]);
        let mut engine = engine(&url);
        let mut local = from_entry(initial, 0).unwrap();
        local.local_modify_time = Some(1);
        engine.db.insert_item(&local, &KEY).unwrap();
        assert!(engine.sync_all().await.unwrap().changed);
        let stored = engine.db.get_item("local", &KEY).unwrap().unwrap();
        assert_eq!(stored.sync_metadata.as_ref().unwrap().state, SyncState::Synced);
        local = from_entry(edited, 0).unwrap();
        local.sync_metadata = stored.sync_metadata;
        local.sync_metadata.as_mut().unwrap().state = SyncState::PendingSync;
        local.local_modify_time = Some(30);
        engine.db.update_item(&local, &KEY).unwrap();
        assert!(engine.sync_all().await.unwrap().changed);
        local = engine.db.get_item("local", &KEY).unwrap().unwrap();
        assert_eq!(local.payload.name, "edited");
        assert_eq!(local.sync_metadata.as_ref().unwrap().revision, 2);
        local.sync_metadata.as_mut().unwrap().state = SyncState::PendingToDelete;
        engine.db.update_item(&local, &KEY).unwrap();
        assert!(engine.sync_all().await.unwrap().changed);
        assert!(engine.db.get_item("local", &KEY).unwrap().is_none());
        worker.join().unwrap();
    }

    #[tokio::test]
    async fn download_and_corrupt_snapshot_preserve_local_accounts() {
        let downloaded = remote(entry("cloud", "downloaded"), 1);
        let mut corrupt = remote(entry("broken", "broken"), 1);
        corrupt.content = "invalid-ciphertext".into();
        let (url, worker) = server(vec![
            ("GET /authenticator/v1/entry", snapshot(vec![downloaded.clone()]), None),
            ("GET /authenticator/v1/entry", snapshot(vec![corrupt]), None),
        ]);
        let mut engine = engine(&url);
        assert!(engine.sync_all().await.unwrap().changed);
        let before = engine.db.list_items(&KEY).unwrap();
        assert_eq!(before[0].payload.name, "downloaded");
        assert!(engine.sync_all().await.is_err());
        assert_eq!(engine.db.list_items(&KEY).unwrap(), before);
        worker.join().unwrap();
    }

    type ScriptedStep = Box<dyn FnOnce(&str, Value) -> (&'static str, Value) + Send>;

    fn scripted_server(steps: Vec<ScriptedStep>) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let worker = thread::spawn(move || {
            for step in steps {
                let (mut stream, _) = listener.accept().unwrap();
                stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
                let mut data = Vec::new();
                let end = loop {
                    let mut byte = [0];
                    stream.read_exact(&mut byte).unwrap();
                    data.push(byte[0]);
                    if data.ends_with(b"\r\n\r\n") {
                        break data.len();
                    }
                };
                let headers = String::from_utf8_lossy(&data);
                let req_line = headers.lines().next().unwrap().to_owned();
                let length = headers.lines().find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length").then(|| value.trim().parse::<usize>().unwrap())
                }).unwrap_or(0);
                data.resize(end + length, 0);
                stream.read_exact(&mut data[end..]).unwrap();
                let body: Value = if length > 0 {
                    serde_json::from_slice(&data[end..]).unwrap()
                } else {
                    Value::Null
                };
                let (status, response) = step(&req_line, body);
                let response = serde_json::to_vec(&response).unwrap();
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    response.len()
                ).unwrap();
                stream.write_all(&response).unwrap();
            }
        });
        (url, worker)
    }

    #[tokio::test]
    async fn store_remote_preserves_pending_to_delete_during_inflight_push() {
        let initial = entry("race-del", "initial");
        let edited = entry("race-del", "edited");
        let first = remote(initial.clone(), 1);
        let second = remote(edited.clone(), 2);

        let db = Database::open_in_memory().unwrap();
        db.store_remote_key("key-1", "user-key", &KEY, &KEY).unwrap();
        let db_for_server = db.clone();

        let (url, worker) = scripted_server(vec![
            Box::new({
                let first = first.clone();
                move |req, _| {
                    assert_eq!(req, "GET /authenticator/v1/entry HTTP/1.1");
                    ("200 OK", snapshot(vec![first]))
                }
            }),
            Box::new({
                let second = second.clone();
                move |req, _| {
                    assert_eq!(req, "PUT /authenticator/v1/entry/bulk HTTP/1.1");
                    // Simulate user clicking Delete while PUT is in flight.
                    let mut item = db_for_server.get_item("race-del", &KEY).unwrap().unwrap();
                    item.sync_metadata.as_mut().unwrap().state = SyncState::PendingToDelete;
                    db_for_server.update_item(&item, &KEY).unwrap();
                    ("200 OK", json!({"Code": 1000, "Entries": [second]}))
                }
            }),
        ]);

        let mut engine = SyncEngine::new(ProtonApiClient::new(&url), db.clone(), Zeroizing::new(KEY.to_vec()));
        engine.primary_key = Some("key-1".into());
        let mut local = from_entry(edited, 0).unwrap();
        local.sync_metadata = Some(ItemSyncMetadata {
            entry_id: first.id.clone(),
            key_id: "key-1".into(),
            revision: 1,
            modify_time: first.modify_time,
            state: SyncState::PendingSync,
        });
        local.local_modify_time = Some(30);
        db.insert_item(&local, &KEY).unwrap();

        let outcome = engine.sync_all().await.unwrap();
        assert!(outcome.changed);
        assert!(outcome.needs_resync);
        assert!(outcome.error.is_none());

        let stored = db.get_item("race-del", &KEY).unwrap().unwrap();
        let meta = stored.sync_metadata.unwrap();
        assert_eq!(meta.state, SyncState::PendingToDelete);
        assert_eq!(meta.revision, 2);
        assert_eq!(meta.entry_id, second.id);
        worker.join().unwrap();
    }

    #[tokio::test]
    async fn create_deleted_midflight_issues_immediate_remote_cleanup_delete() {
        let created = entry("ephemeral", "ephemeral");
        let created_remote = remote(created.clone(), 1);

        let db = Database::open_in_memory().unwrap();
        db.store_remote_key("key-1", "user-key", &KEY, &KEY).unwrap();
        let db_for_server = db.clone();

        let (url, worker) = scripted_server(vec![
            Box::new(move |req, _| {
                assert_eq!(req, "GET /authenticator/v1/entry HTTP/1.1");
                ("200 OK", snapshot(vec![]))
            }),
            Box::new({
                let created_remote = created_remote.clone();
                move |req, _| {
                    assert_eq!(req, "POST /authenticator/v1/entry/bulk HTTP/1.1");
                    // Simulate user hard-deleting newly created item (sync_metadata was None) while POST is in flight.
                    db_for_server.delete_item("ephemeral").unwrap();
                    ("200 OK", json!({"Code": 1000, "Entries": [created_remote]}))
                }
            }),
            Box::new({
                let remote_id = created_remote.id.clone();
                move |req, body| {
                    assert_eq!(req, "DELETE /authenticator/v1/entry/bulk HTTP/1.1");
                    assert_eq!(body["EntryIDs"], json!([remote_id]));
                    ("200 OK", json!({"Code": 1000}))
                }
            }),
        ]);

        let mut engine = SyncEngine::new(ProtonApiClient::new(&url), db.clone(), Zeroizing::new(KEY.to_vec()));
        engine.primary_key = Some("key-1".into());
        let local = from_entry(created, 0).unwrap();
        db.insert_item(&local, &KEY).unwrap();

        let outcome = engine.sync_all().await.unwrap();
        assert!(outcome.changed);
        assert!(outcome.error.is_none());
        assert!(db.get_item("ephemeral", &KEY).unwrap().is_none());
        worker.join().unwrap();
    }

    #[tokio::test]
    async fn per_op_error_does_not_abort_remaining_ops_and_preserves_ui_changed() {
        let pulled = entry("pulled", "from-phone");
        let pulled_remote = remote(pulled.clone(), 1);
        let del_bad = entry("del-bad", "bad");
        let del_bad_remote = remote(del_bad.clone(), 1);
        let created = entry("new-pc", "created-on-pc");
        let created_remote = remote(created.clone(), 1);

        let (url, worker) = scripted_server(vec![
            Box::new({
                let pulled_remote = pulled_remote.clone();
                let del_bad_remote = del_bad_remote.clone();
                move |req, _| {
                    assert_eq!(req, "GET /authenticator/v1/entry HTTP/1.1");
                    ("200 OK", snapshot(vec![pulled_remote, del_bad_remote]))
                }
            }),
            Box::new(move |req, _| {
                assert_eq!(req, "DELETE /authenticator/v1/entry/bulk HTTP/1.1");
                ("400 Bad Request", json!({"Code": 2501, "Error": "Delete rejected"}))
            }),
            Box::new({
                let created_remote = created_remote.clone();
                move |req, _| {
                    assert_eq!(req, "POST /authenticator/v1/entry/bulk HTTP/1.1");
                    ("200 OK", json!({"Code": 1000, "Entries": [created_remote]}))
                }
            }),
        ]);

        let mut engine = engine(&url);
        let mut bad_local = from_entry(del_bad, 0).unwrap();
        bad_local.sync_metadata = Some(ItemSyncMetadata {
            entry_id: del_bad_remote.id.clone(),
            key_id: "key-1".into(),
            revision: 1,
            modify_time: del_bad_remote.modify_time,
            state: SyncState::PendingToDelete,
        });
        engine.db.insert_item(&bad_local, &KEY).unwrap();
        engine.db.insert_item(&from_entry(created, 1).unwrap(), &KEY).unwrap();

        let outcome = engine.sync_all().await.unwrap();
        assert!(outcome.changed);
        assert!(outcome.ui_changed);
        assert!(outcome.error.as_deref().unwrap().contains("Delete rejected"));
        // Pulled item and newly pushed item both persisted despite delete error.
        assert!(engine.db.get_item("pulled", &KEY).unwrap().is_some());
        assert_eq!(
            engine.db.get_item("new-pc", &KEY).unwrap().unwrap().sync_metadata.unwrap().state,
            SyncState::Synced
        );
        // Failed delete stays PendingToDelete for retry.
        assert_eq!(
            engine.db.get_item("del-bad", &KEY).unwrap().unwrap().sync_metadata.unwrap().state,
            SyncState::PendingToDelete
        );
        worker.join().unwrap();
    }

    #[tokio::test]
    async fn concurrent_local_change_during_ops_sets_needs_resync() {
        let db = Database::open_in_memory().unwrap();
        db.store_remote_key("key-1", "user-key", &KEY, &KEY).unwrap();
        let db_server = db.clone();
        let del_entry = entry("del-first", "del");
        let del_remote = remote(del_entry.clone(), 1);
        let edit_entry = entry("edit-second", "v1");

        let (url, worker) = scripted_server(vec![
            Box::new({
                let del_remote = del_remote.clone();
                move |req, _| {
                    assert_eq!(req, "GET /authenticator/v1/entry HTTP/1.1");
                    ("200 OK", snapshot(vec![del_remote]))
                }
            }),
            Box::new(move |req, _| {
                assert_eq!(req, "DELETE /authenticator/v1/entry/bulk HTTP/1.1");
                // Mutate edit-second while DELETE is in flight; its POST should be skipped with needs_resync=true.
                let mut item = db_server.get_item("edit-second", &KEY).unwrap().unwrap();
                item.payload.note = "concurrently-edited".into();
                db_server.update_item(&item, &KEY).unwrap();
                ("200 OK", json!({"Code": 1000}))
            }),
        ]);
        let mut engine = SyncEngine::new(ProtonApiClient::new(&url), db.clone(), Zeroizing::new(KEY.to_vec()));
        engine.primary_key = Some("key-1".into());
        let mut del_local = from_entry(del_entry, 0).unwrap();
        del_local.sync_metadata = Some(ItemSyncMetadata {
            entry_id: del_remote.id.clone(),
            key_id: "key-1".into(),
            revision: 1,
            modify_time: del_remote.modify_time,
            state: SyncState::PendingToDelete,
        });
        db.insert_item(&del_local, &KEY).unwrap();
        db.insert_item(&from_entry(edit_entry, 1).unwrap(), &KEY).unwrap();

        let outcome = engine.sync_all().await.unwrap();
        assert!(outcome.changed);
        assert!(outcome.needs_resync);
        assert!(outcome.error.is_none());
        assert!(db.get_item("del-first", &KEY).unwrap().is_none());
        assert_eq!(db.get_item("edit-second", &KEY).unwrap().unwrap().payload.note, "concurrently-edited");
        worker.join().unwrap();
    }

    #[tokio::test]
    async fn bulk_delete_and_fallback_isolate_single_failing_item() {
        let e1 = entry("d1", "one");
        let e2 = entry("d2", "two");
        let r1 = remote(e1.clone(), 1);
        let r2 = remote(e2.clone(), 1);

        let (url, worker) = scripted_server(vec![
            Box::new({
                let r1 = r1.clone();
                let r2 = r2.clone();
                move |req, _| {
                    assert_eq!(req, "GET /authenticator/v1/entry HTTP/1.1");
                    ("200 OK", snapshot(vec![r1, r2]))
                }
            }),
            // First call: batched DELETE with both IDs -> fails
            Box::new(move |req, body| {
                assert_eq!(req, "DELETE /authenticator/v1/entry/bulk HTTP/1.1");
                assert_eq!(body["EntryIDs"].as_array().unwrap().len(), 2);
                ("400 Bad Request", json!({"Code": 2501, "Error": "Batch rejected"}))
            }),
            // Fallback individual DELETE 1 -> fails for d1, succeeds for d2 (order may vary)
            Box::new(move |req, body| {
                assert_eq!(req, "DELETE /authenticator/v1/entry/bulk HTTP/1.1");
                let id = body["EntryIDs"][0].as_str().unwrap();
                if id == "remote-d1" {
                    ("400 Bad Request", json!({"Code": 2501, "Error": "d1 failed"}))
                } else {
                    ("200 OK", json!({"Code": 1000}))
                }
            }),
            Box::new(move |req, body| {
                assert_eq!(req, "DELETE /authenticator/v1/entry/bulk HTTP/1.1");
                let id = body["EntryIDs"][0].as_str().unwrap();
                if id == "remote-d1" {
                    ("400 Bad Request", json!({"Code": 2501, "Error": "d1 failed"}))
                } else {
                    ("200 OK", json!({"Code": 1000}))
                }
            }),
        ]);

        let mut engine = engine(&url);
        for (e, r, order) in [(e1, r1, 0), (e2, r2, 1)] {
            let mut item = from_entry(e, order).unwrap();
            item.sync_metadata = Some(ItemSyncMetadata {
                entry_id: r.id,
                key_id: "key-1".into(),
                revision: 1,
                modify_time: r.modify_time,
                state: SyncState::PendingToDelete,
            });
            engine.db.insert_item(&item, &KEY).unwrap();
        }

        let outcome = engine.sync_all().await.unwrap();
        assert!(outcome.changed);
        assert!(outcome.error.as_deref().unwrap().contains("d1 failed"));
        assert!(engine.db.get_item("d2", &KEY).unwrap().is_none());
        assert!(engine.db.get_item("d1", &KEY).unwrap().is_some());
        worker.join().unwrap();
    }

    #[tokio::test]
    async fn steam_entry_preserves_name_on_push_and_does_not_churn() {
        let mut expected_steam = AuthenticatorEntry::from_uri_and_id("steam://STEAMKEY", None, "steam-1".into()).unwrap();
        if let AuthenticatorEntryContent::Steam(ref mut s) = expected_steam.content {
            s.set_name(Some("My Steam".into()));
        }
        let pushed_remote = remote(expected_steam.clone(), 1);

        let (url, worker) = scripted_server(vec![
            Box::new(move |req, _| {
                assert_eq!(req, "GET /authenticator/v1/entry HTTP/1.1");
                ("200 OK", snapshot(vec![]))
            }),
            Box::new({
                let pushed_remote = pushed_remote.clone();
                let expected_steam = expected_steam.clone();
                move |req, body| {
                    assert_eq!(req, "POST /authenticator/v1/entry/bulk HTTP/1.1");
                    let encrypted = B64.decode(body["Entries"][0]["Content"].as_str().unwrap()).unwrap();
                    let entries = proton_authenticator::decrypt_entries(vec![encrypted], KEY.to_vec()).unwrap();
                    assert_eq!(entries, vec![expected_steam]);
                    assert_eq!(entries[0].name(), "My Steam");
                    ("200 OK", json!({"Code": 1000, "Entries": [pushed_remote]}))
                }
            }),
            // Second sync must recognize local == remote and perform zero writes/upserts.
            Box::new({
                let pushed_remote = pushed_remote.clone();
                move |req, _| {
                    assert_eq!(req, "GET /authenticator/v1/entry HTTP/1.1");
                    ("200 OK", snapshot(vec![pushed_remote]))
                }
            }),
        ]);

        let mut engine = engine(&url);
        let local = AuthenticatorItem {
            payload: EntryPayload {
                id: "steam-1".into(),
                name: "My Steam".into(),
                issuer: "Steam".into(),
                secret: "STEAMKEY".into(),
                note: String::new(),
                uri: "steam://STEAMKEY".into(),
                period: 30,
                digits: 5,
                algorithm: HashAlgorithm::Sha1,
                entry_type: EntryType::Steam,
            },
            sync_metadata: None,
            local_modify_time: Some(10),
            sort_order: 0,
        };
        engine.db.insert_item(&local, &KEY).unwrap();

        let first = engine.sync_all().await.unwrap();
        assert!(first.changed);
        assert!(first.error.is_none());
        assert_eq!(engine.db.get_item("steam-1", &KEY).unwrap().unwrap().payload.name, "My Steam");

        let second = engine.sync_all().await.unwrap();
        assert!(!second.changed);
        assert!(!second.ui_changed);
        assert!(second.error.is_none());
        worker.join().unwrap();
    }

    #[tokio::test]
    async fn incomplete_pagination_rejects_snapshot_and_preserves_local_items() {
        let e1 = remote(entry("p1", "page1"), 1);
        let e2 = remote(entry("p2", "page2"), 1);

        let (url, worker) = scripted_server(vec![
            Box::new({
                let e1 = e1.clone();
                move |req, _| {
                    assert_eq!(req, "GET /authenticator/v1/entry HTTP/1.1");
                    ("200 OK", json!({"Code": 1000, "Entries": {"Total": 3, "Entries": [e1], "LastID": "cursor-1"}}))
                }
            }),
            Box::new({
                let e2 = e2.clone();
                move |req, _| {
                    assert_eq!(req, "GET /authenticator/v1/entry?Since=cursor-1 HTTP/1.1");
                    // Truncated snapshot: Total=3, only 2 entries received, LastID=null.
                    ("200 OK", json!({"Code": 1000, "Entries": {"Total": 3, "Entries": [e2], "LastID": null}}))
                }
            }),
        ]);

        let mut engine = engine(&url);
        let mut local = from_entry(entry("keep", "existing"), 0).unwrap();
        local.sync_metadata = Some(ItemSyncMetadata {
            entry_id: "remote-keep".into(),
            key_id: "key-1".into(),
            revision: 1,
            modify_time: 100,
            state: SyncState::Synced,
        });
        engine.db.insert_item(&local, &KEY).unwrap();

        let err = engine.sync_all().await.unwrap_err();
        assert!(matches!(err, SyncError::Protocol(ref msg) if msg.contains("Incomplete sync snapshot")), "unexpected error: {err:?}");
        assert!(engine.db.get_item("keep", &KEY).unwrap().is_some(), "existing local item must survive incomplete snapshot");
        worker.join().unwrap();
    }

    #[tokio::test]
    async fn complete_multipage_pagination_syncs_all_pages() {
        let e1 = remote(entry("p1", "page1"), 1);
        let e2 = remote(entry("p2", "page2"), 1);

        let (url, worker) = scripted_server(vec![
            Box::new({
                let e1 = e1.clone();
                move |req, _| {
                    assert_eq!(req, "GET /authenticator/v1/entry HTTP/1.1");
                    ("200 OK", json!({"Code": 1000, "Entries": {"Total": 2, "Entries": [e1], "LastID": "cursor-1"}}))
                }
            }),
            Box::new({
                let e2 = e2.clone();
                move |req, _| {
                    assert_eq!(req, "GET /authenticator/v1/entry?Since=cursor-1 HTTP/1.1");
                    ("200 OK", json!({"Code": 1000, "Entries": {"Total": 2, "Entries": [e2], "LastID": null}}))
                }
            }),
        ]);

        let mut engine = engine(&url);
        let outcome = engine.sync_all().await.unwrap();
        assert!(outcome.changed);
        assert!(outcome.ui_changed);
        assert!(outcome.error.is_none());
        assert_eq!(engine.db.list_items(&KEY).unwrap().len(), 2);
        worker.join().unwrap();
    }

    #[tokio::test]
    async fn duplicate_remote_entry_ids_deduplicate_by_newest_modify_time_and_revision() {
        let older = entry("dup", "older");
        let newer = entry("dup", "newer");
        let mut r_old = remote(older, 2);
        r_old.id = "remote-dup-1".into();
        r_old.modify_time = 100;
        let mut r_mid = remote(entry("dup", "mid"), 1);
        r_mid.id = "remote-dup-2".into();
        r_mid.modify_time = 200;
        let mut r_new = remote(newer, 2);
        r_new.id = "remote-dup-3".into();
        r_new.modify_time = 200;

        let (url, worker) = scripted_server(vec![Box::new(move |req, _| {
            assert_eq!(req, "GET /authenticator/v1/entry HTTP/1.1");
            ("200 OK", snapshot(vec![r_old, r_mid, r_new]))
        })]);

        let mut engine = engine(&url);
        let outcome = engine.sync_all().await.unwrap();
        assert!(outcome.changed);
        assert!(outcome.ui_changed);
        assert!(outcome.error.is_none());
        let stored = engine.db.get_item("dup", &KEY).unwrap().unwrap();
        assert_eq!(stored.payload.name, "newer");
        assert_eq!(stored.sync_metadata.unwrap().entry_id, "remote-dup-3");
        worker.join().unwrap();
    }

    #[tokio::test]
    async fn unknown_remote_key_id_triggers_single_fetch_keys_retry() {
        use pgp::composed::{KeyType, SecretKeyParamsBuilder, SubkeyParamsBuilder};
        use pgp::crypto::sym::SymmetricKeyAlgorithm;

        let key2 = [99u8; 32];
        let mut rng = rand08::thread_rng();
        let params = SecretKeyParamsBuilder::default()
            .key_type(KeyType::EdDSALegacy)
            .can_certify(true)
            .can_sign(true)
            .primary_user_id("test@example.com".into())
            .passphrase(Some("test-pass".into()))
            .subkey(
                SubkeyParamsBuilder::default()
                    .key_type(KeyType::ECDH(pgp::crypto::ecc_curve::ECCCurve::Curve25519))
                    .can_encrypt(true)
                    .build()
                    .unwrap(),
            )
            .build()
            .unwrap();
        let secret_key = params.generate(&mut rng).unwrap();
        let signed_key = secret_key.sign(&mut rng, || "test-pass".to_string()).unwrap();
        let armor = signed_key.to_armored_string(Default::default()).unwrap();

        let signed_msg = Message::new_literal_bytes("", &key2)
            .sign(&mut rng, &signed_key, || "test-pass".to_string(), pgp::crypto::hash::HashAlgorithm::SHA2_256)
            .unwrap();
        let subkey = signed_key.secret_subkeys.iter().find(|s| s.is_encryption_key()).unwrap();
        let encrypted_key = signed_msg
            .encrypt_to_keys_seipdv1(&mut rng, SymmetricKeyAlgorithm::AES256, &[&subkey.public_key()])
            .unwrap()
            .to_bytes()
            .unwrap();

        let rotated = entry("rotated", "from-new-key");
        let content = proton_authenticator::encrypt_entries(vec![rotated.clone()], key2.to_vec()).unwrap().remove(0);
        let remote_rotated = RemoteEntryModel {
            id: "remote-rotated".into(),
            key_id: "key-2".into(),
            content: B64.encode(content),
            revision: 1,
            modify_time: 100,
            content_format_version: 1,
        };

        let (url, worker) = scripted_server(vec![
            Box::new({
                let remote_rotated = remote_rotated.clone();
                move |req, _| {
                    assert_eq!(req, "GET /authenticator/v1/entry HTTP/1.1");
                    ("200 OK", snapshot(vec![remote_rotated]))
                }
            }),
            Box::new(move |req, _| {
                assert_eq!(req, "GET /core/v4/users HTTP/1.1");
                ("200 OK", json!({
                    "Code": 1000,
                    "User": {
                        "ID": "user-1",
                        "Email": "test@example.com",
                        "Keys": [{"ID": "uk-1", "Active": 1, "Primary": 1, "PrivateKey": armor}]
                    }
                }))
            }),
            Box::new(move |req, _| {
                assert_eq!(req, "GET /authenticator/v1/key HTTP/1.1");
                ("200 OK", json!({
                    "Code": 1000,
                    "Keys": {"Keys": [{"KeyID": "key-2", "UserKeyID": "uk-1", "Key": B64.encode(&encrypted_key)}]}
                }))
            }),
        ]);

        let mut engine = engine(&url);
        engine.client.session = Some(Session {
            uid: "uid-1".into(),
            access_token: "at".into(),
            refresh_token: "rt".into(),
            key_password: "test-pass".into(),
            email: "test@example.com".into(),
            user_id: "user-1".into(),
        });
        let outcome = engine.sync_all().await.unwrap();
        assert!(outcome.changed);
        assert!(outcome.ui_changed);
        assert!(outcome.error.is_none());
        assert_eq!(engine.db.get_item("rotated", &KEY).unwrap().unwrap().payload.name, "from-new-key");
        assert_eq!(engine.primary_key.as_deref(), Some("key-2"));
        worker.join().unwrap();
    }

    #[tokio::test]
    async fn bulk_delete_does_not_fallback_on_5xx_or_429() {
        for (status, body) in [
            ("503 Service Unavailable", json!({"Code": 503, "Error": "Backend unavailable"})),
            ("429 Too Many Requests", json!({"Code": 429, "Error": "Rate limited"})),
        ] {
            let e1 = entry("t1", "one");
            let e2 = entry("t2", "two");
            let r1 = remote(e1.clone(), 1);
            let r2 = remote(e2.clone(), 1);
            let (url, worker) = scripted_server(vec![
                Box::new({
                    let r1 = r1.clone();
                    let r2 = r2.clone();
                    move |req, _| {
                        assert_eq!(req, "GET /authenticator/v1/entry HTTP/1.1");
                        ("200 OK", snapshot(vec![r1, r2]))
                    }
                }),
                // Must only receive ONE batched DELETE and NOT retry per item.
                Box::new(move |req, req_body| {
                    assert_eq!(req, "DELETE /authenticator/v1/entry/bulk HTTP/1.1");
                    assert_eq!(req_body["EntryIDs"].as_array().unwrap().len(), 2);
                    (status, body)
                }),
            ]);
            let mut engine = engine(&url);
            for (e, r, order) in [(e1, r1, 0), (e2, r2, 1)] {
                let mut item = from_entry(e, order).unwrap();
                item.sync_metadata = Some(ItemSyncMetadata {
                    entry_id: r.id,
                    key_id: "key-1".into(),
                    revision: 1,
                    modify_time: r.modify_time,
                    state: SyncState::PendingToDelete,
                });
                engine.db.insert_item(&item, &KEY).unwrap();
            }
            let outcome = engine.sync_all().await.unwrap();
            assert!(!outcome.changed);
            assert!(outcome.error.is_some());
            worker.join().unwrap();
        }
    }

    #[tokio::test]
    async fn update_deleted_midflight_issues_immediate_remote_cleanup_delete() {
        let initial = entry("relinked", "old");
        let edited = entry("relinked", "new");
        let first = remote(initial, 1);
        let second = remote(edited.clone(), 2);

        let db = Database::open_in_memory().unwrap();
        db.store_remote_key("key-1", "user-key", &KEY, &KEY).unwrap();
        let db_for_server = db.clone();

        let (url, worker) = scripted_server(vec![
            Box::new({
                let first = first.clone();
                move |req, _| {
                    assert_eq!(req, "GET /authenticator/v1/entry HTTP/1.1");
                    ("200 OK", snapshot(vec![first]))
                }
            }),
            Box::new({
                let second = second.clone();
                move |req, _| {
                    assert_eq!(req, "PUT /authenticator/v1/entry/bulk HTTP/1.1");
                    // Item had sync_metadata: None (e.g. after reconnect/import), so UI hard-deletes it while PUT is in flight.
                    db_for_server.delete_item("relinked").unwrap();
                    ("200 OK", json!({"Code": 1000, "Entries": [second]}))
                }
            }),
            Box::new({
                let remote_id = second.id.clone();
                move |req, body| {
                    assert_eq!(req, "DELETE /authenticator/v1/entry/bulk HTTP/1.1");
                    assert_eq!(body["EntryIDs"], json!([remote_id]));
                    ("200 OK", json!({"Code": 1000}))
                }
            }),
        ]);

        let mut engine = SyncEngine::new(ProtonApiClient::new(&url), db.clone(), Zeroizing::new(KEY.to_vec()));
        engine.primary_key = Some("key-1".into());
        let mut local = from_entry(edited, 0).unwrap();
        local.sync_metadata = None;
        local.local_modify_time = Some(first.modify_time + 10);
        db.insert_item(&local, &KEY).unwrap();

        let outcome = engine.sync_all().await.unwrap();
        assert!(outcome.changed);
        assert!(outcome.error.is_none());
        assert!(db.get_item("relinked", &KEY).unwrap().is_none());
        worker.join().unwrap();
    }
}
