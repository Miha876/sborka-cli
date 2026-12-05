use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{Result, SborkaError};
use crate::model::{Commit, Config, FileEntry, StatusReport};

pub const SBORKA_DIR: &str = ".sborka";
pub const OBJECTS_DIR: &str = "objects";
pub const CONFIG_FILE: &str = "config.json";
pub const COMMITS_FILE: &str = "commits.json";
pub const IGNORE_FILE: &str = ".sborkaignore";

pub const DEFAULT_SBORKAIGNORE: &str = "\
# Файлы и папки, которые СБОРКА не сохраняет в коммиты
.sborka/
.git/
node_modules/
target/
dist/
build/
.DS_Store
Thumbs.db
*.log
*.tmp
";

/// Represents an open `.sborka` repository rooted at `root`.
#[derive(Debug, Clone)]
pub struct Repository {
    pub root: PathBuf,
}

impl Repository {
    /// Finds a `.sborka` repository starting at `start_dir` and walking upward.
    pub fn open(start_dir: &Path) -> Result<Self> {
        let mut current = start_dir.to_path_buf();
        loop {
            if current.join(SBORKA_DIR).is_dir() {
                return Ok(Self { root: current });
            }
            if !current.pop() {
                return Err(SborkaError::NotARepository);
            }
        }
    }

    /// Initializes a new `.sborka` repository in `dir`.
    pub fn init(dir: &Path, config: &Config) -> Result<(Self, bool)> {
        let sborka_path = dir.join(SBORKA_DIR);
        if sborka_path.exists() {
            return Err(SborkaError::AlreadyInitialized);
        }

        fs::create_dir_all(sborka_path.join(OBJECTS_DIR))?;

        let repo = Self {
            root: dir.to_path_buf(),
        };
        repo.save_config(config)?;
        repo.save_commits(&[])?;

        let ignore_path = dir.join(IGNORE_FILE);
        let created_ignore = if !ignore_path.exists() {
            fs::write(&ignore_path, DEFAULT_SBORKAIGNORE)?;
            true
        } else {
            false
        };

        Ok((repo, created_ignore))
    }

    pub fn sborka_dir(&self) -> PathBuf {
        self.root.join(SBORKA_DIR)
    }

    pub fn objects_dir(&self) -> PathBuf {
        self.sborka_dir().join(OBJECTS_DIR)
    }

    pub fn config_path(&self) -> PathBuf {
        self.sborka_dir().join(CONFIG_FILE)
    }

    pub fn commits_path(&self) -> PathBuf {
        self.sborka_dir().join(COMMITS_FILE)
    }

    pub fn load_config(&self) -> Result<Config> {
        let content = fs::read_to_string(self.config_path())?;
        Ok(serde_json::from_str(&content)?)
    }

    pub fn save_config(&self, config: &Config) -> Result<()> {
        let json = serde_json::to_string_pretty(config)?;
        fs::write(self.config_path(), json)?;
        Ok(())
    }

    pub fn load_commits(&self) -> Result<Vec<Commit>> {
        let content = fs::read_to_string(self.commits_path())?;
        Ok(serde_json::from_str(&content)?)
    }

    pub fn save_commits(&self, commits: &[Commit]) -> Result<()> {
        let json = serde_json::to_string_pretty(commits)?;
        fs::write(self.commits_path(), json)?;
        Ok(())
    }

    /// Stores raw bytes in `.sborka/objects/<sha256>`.
    /// Returns `(sha256_hex, was_newly_written)`.
    pub fn store_object(&self, data: &[u8]) -> Result<(String, bool)> {
        let hash = sha256_hex(data);
        let object_path = self.objects_dir().join(&hash);
        if object_path.exists() {
            return Ok((hash, false));
        }
        fs::write(object_path, data)?;
        Ok((hash, true))
    }

    /// Reads raw bytes from `.sborka/objects/<sha256>`.
    pub fn read_object(&self, sha256: &str) -> Result<Vec<u8>> {
        let object_path = self.objects_dir().join(sha256);
        if !object_path.exists() {
            return Err(SborkaError::MissingObject(sha256.to_string()));
        }
        Ok(fs::read(object_path)?)
    }

    /// Resolves a commit by exact short id, full hash, or unique prefix.
    pub fn find_commit<'a>(&self, commits: &'a [Commit], query: &str) -> Result<&'a Commit> {
        let needle = query.trim().to_lowercase();
        let matches: Vec<&Commit> = commits
            .iter()
            .filter(|c| c.id.starts_with(&needle) || c.full_hash.starts_with(&needle))
            .collect();

        match matches.len() {
            0 => Err(SborkaError::CommitNotFound(query.to_string())),
            1 => Ok(matches[0]),
            _ => {
                if let Some(exact) = matches
                    .iter()
                    .find(|c| c.id == needle || c.full_hash == needle)
                {
                    Ok(*exact)
                } else {
                    Err(SborkaError::AmbiguousCommit(query.to_string()))
                }
            }
        }
    }
}

/// Computes lowercase hexadecimal SHA-256 hash for a byte slice.
pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    bytes_to_hex(&digest)
}

/// Converts raw bytes to a lowercase hex string.
pub fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Compares a `base` snapshot (e.g., last commit) against a `current` snapshot (e.g., working tree).
pub fn compare_snapshots(
    base: &BTreeMap<String, FileEntry>,
    current: &BTreeMap<String, FileEntry>,
) -> StatusReport {
    let mut report = StatusReport::default();

    for (path, cur_entry) in current {
        match base.get(path) {
            None => report.added.push(path.clone()),
            Some(base_entry) if base_entry.sha256 != cur_entry.sha256 => {
                report.modified.push(path.clone());
            }
            Some(_) => {}
        }
    }

    for path in base.keys() {
        if !current.contains_key(path) {
            report.deleted.push(path.clone());
        }
    }

    report
}

/// Normalizes a relative path to forward-slash separators for cross-platform storage.
pub fn normalize_rel_path(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Determines a default author name from environment variables.
pub fn default_author() -> String {
    std::env::var("SBORKA_AUTHOR")
        .or_else(|_| std::env::var("USERNAME"))
        .or_else(|_| std::env::var("USER"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "student".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"hello"),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }

    #[test]
    fn compare_snapshots_detects_add_modify_delete() {
        let mut base = BTreeMap::new();
        base.insert("keep.txt".into(), FileEntry { sha256: "aaa".into(), size: 3 });
        base.insert("mod.txt".into(), FileEntry { sha256: "bbb".into(), size: 3 });
        base.insert("del.txt".into(), FileEntry { sha256: "ccc".into(), size: 3 });

        let mut cur = BTreeMap::new();
        cur.insert("keep.txt".into(), FileEntry { sha256: "aaa".into(), size: 3 });
        cur.insert("mod.txt".into(), FileEntry { sha256: "bbb2".into(), size: 4 });
        cur.insert("add.txt".into(), FileEntry { sha256: "ddd".into(), size: 5 });

        let report = compare_snapshots(&base, &cur);
        assert_eq!(report.added, vec!["add.txt"]);
        assert_eq!(report.modified, vec!["mod.txt"]);
        assert_eq!(report.deleted, vec!["del.txt"]);
    }
}
