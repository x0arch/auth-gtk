use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum EntryType {
    Totp,
    Steam,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum HashAlgorithm {
    #[serde(rename = "SHA1")]
    Sha1,
    #[serde(rename = "SHA256")]
    Sha256,
    #[serde(rename = "SHA512")]
    Sha512,
}

impl Default for HashAlgorithm {
    fn default() -> Self {
        Self::Sha1
    }
}

impl HashAlgorithm {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Sha1 => "SHA1",
            Self::Sha256 => "SHA256",
            Self::Sha512 => "SHA512",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_uppercase().as_str() {
            "SHA1" | "SHA-1" => Some(Self::Sha1),
            "SHA256" | "SHA-256" => Some(Self::Sha256),
            "SHA512" | "SHA-512" => Some(Self::Sha512),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum SyncState {
    Synced = 0,
    PendingSync = 1,
    PendingToDelete = 2,
}

impl SyncState {
    pub fn from_i64(v: i64) -> Self {
        match v {
            0 => Self::Synced,
            1 => Self::PendingSync,
            2 => Self::PendingToDelete,
            _ => Self::PendingSync,
        }
    }
}

/// Metadata tracked for synchronization with the Proton server.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ItemSyncMetadata {
    pub entry_id: String,
    pub key_id: String,
    pub revision: u32,
    pub modify_time: i64,
    pub state: SyncState,
}

/// Decrypted payload of an authenticator entry.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct EntryPayload {
    pub id: String,
    pub name: String,
    pub issuer: String,
    pub secret: String,
    pub note: String,
    pub uri: String,
    pub period: u32,
    pub digits: u32,
    pub algorithm: HashAlgorithm,
    pub entry_type: EntryType,
}

/// Full local item representation.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AuthenticatorItem {
    pub payload: EntryPayload,
    pub sync_metadata: Option<ItemSyncMetadata>,
    pub local_modify_time: Option<i64>,
    pub sort_order: i64,
}

impl AuthenticatorItem {
    pub fn id(&self) -> &str {
        &self.payload.id
    }

    pub fn display_name(&self) -> String {
        if self.payload.issuer.is_empty() {
            self.payload.name.clone()
        } else if self.payload.name.is_empty() {
            self.payload.issuer.clone()
        } else {
            format!("{} - {}", self.payload.issuer, self.payload.name)
        }
    }
}
