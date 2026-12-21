//! Wire types shared by server and daemon. The Obsidian plugin mirrors these in TypeScript.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Change {
    pub seq: u64,
    pub path: String,
    pub rev: u64,
    /// `None` = deleted (tombstone).
    pub hash: Option<String>,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangesResponse {
    pub changes: Vec<Change>,
    /// Highest seq on the server for this vault.
    pub latest: u64,
    /// More changes are available; ask again with `since` = last change's seq.
    pub more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PutResponse {
    pub rev: u64,
    pub seq: u64,
    /// Hash of the content now on the server. Differs from the upload if it was merged.
    pub hash: String,
    pub merged: bool,
    pub conflicts: u32,
    /// The upload was based on a version older than the retention period: not merged, the server's
    /// version stays current (the upload is kept in the history). Write `hash` locally.
    #[serde(default)]
    pub stale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteResponse {
    /// `false` = refused because the file was edited elsewhere (edit wins).
    pub deleted: bool,
    pub rev: u64,
    /// Current content hash when the delete was refused.
    pub hash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Revision {
    pub seq: u64,
    pub rev: u64,
    pub hash: Option<String>,
    pub base_rev: u64,
    pub device: String,
    pub merged: bool,
    pub created_at: i64,
    /// Machine-readable note: "stale_upload" (upload based on an expired version, not applied) or
    /// "server_kept" (the server version made current again after a stale upload).
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notify {
    pub seq: u64,
}

/// Paths are vault-relative with `/` separators. Any component starting with `.` is not synced.
pub fn is_ignored(path: &str) -> bool {
    path.split('/').any(|c| c.starts_with('.') || c.is_empty())
}

/// Text files are merged line-wise; everything else is "newest wins".
pub fn is_text_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".txt")
}
