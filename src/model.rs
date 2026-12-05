use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Repository configuration stored in `.sborka/config.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub project_name: String,
    pub author: String,
    pub created_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync: Option<SyncConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_slug: Option<String>,
}

/// Remote synchronization settings stored inside `config.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncConfig {
    pub url: String,
    pub token: String,
}

/// Global authentication credentials stored in `~/.sborka/auth.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GlobalAuth {
    pub url: String,
    pub token: String,
    #[serde(default)]
    pub username: Option<String>,
}

impl From<GlobalAuth> for SyncConfig {
    fn from(auth: GlobalAuth) -> Self {
        Self {
            url: auth.url,
            token: auth.token,
        }
    }
}

/// Metadata for a single tracked file in a commit snapshot.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileEntry {
    pub sha256: String,
    pub size: u64,
}

/// Line and file statistics for a commit.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommitStats {
    pub files_changed: usize,
    pub added_files: usize,
    pub modified_files: usize,
    pub deleted_files: usize,
    pub insertions: usize,
    pub deletions: usize,
}

/// A commit entry stored in `.sborka/commits.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Commit {
    /// Short 7-character hash identifier.
    pub id: String,
    /// Full SHA-256 hash of the commit metadata + manifest.
    pub full_hash: String,
    /// Parent commit short id, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub timestamp: DateTime<Utc>,
    pub author: String,
    pub message: String,
    pub stats: CommitStats,
    /// Map of normalized relative path (`a/b/c.txt`) -> `FileEntry`.
    pub files: BTreeMap<String, FileEntry>,
}

/// Comparison between a base snapshot and a target snapshot (e.g., working tree).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusReport {
    pub added: Vec<String>,
    pub modified: Vec<String>,
    pub deleted: Vec<String>,
}

impl StatusReport {
    pub fn is_clean(&self) -> bool {
        self.added.is_empty() && self.modified.is_empty() && self.deleted.is_empty()
    }

    pub fn total_changes(&self) -> usize {
        self.added.len() + self.modified.len() + self.deleted.len()
    }
}

/// Encoded object payload used when pushing a commit to the hub API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushObject {
    pub encoding: String,
    pub data: String,
}

/// JSON body sent to `<url>/api/hub/push`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushPayload {
    pub project: String,
    pub commit: Commit,
    pub objects: BTreeMap<String, PushObject>,
}
