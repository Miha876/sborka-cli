use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use ignore::WalkBuilder;

use crate::error::Result;
use crate::model::FileEntry;
use crate::storage::{normalize_rel_path, sha256_hex, IGNORE_FILE, SBORKA_DIR};

/// Directories always skipped regardless of `.sborkaignore` contents.
const ALWAYS_SKIPPED_DIRS: &[&str] = &[SBORKA_DIR, ".git", "node_modules", "target"];

/// Scans the working directory respecting `.sborkaignore` and built-in skips.
/// Returns a sorted map of normalized relative path -> `FileEntry`.
pub fn scan_working_tree(root: &Path) -> Result<BTreeMap<String, FileEntry>> {
    let mut builder = WalkBuilder::new(root);
    builder
        .hidden(false) // Allow dotfiles like `.sborkaignore`, `.env.example`, etc.
        .git_ignore(false)
        .git_global(false)
        .git_exclude(false)
        .ignore(false)
        .parents(false)
        .add_custom_ignore_filename(IGNORE_FILE)
        .filter_entry(|entry| {
            // Never filter out the root directory itself (depth 0).
            if entry.depth() == 0 {
                return true;
            }
            if let Some(name) = entry.file_name().to_str() {
                if entry.file_type().is_some_and(|ft| ft.is_dir())
                    && ALWAYS_SKIPPED_DIRS.contains(&name)
                {
                    return false;
                }
            }
            true
        });

    let mut files = BTreeMap::new();

    for result in builder.build() {
        let entry = match result {
            Ok(e) => e,
            Err(_) => continue,
        };

        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }

        let rel = match entry.path().strip_prefix(root) {
            Ok(r) => r,
            Err(_) => continue,
        };

        let normalized = normalize_rel_path(rel);
        let bytes = fs::read(entry.path())?;
        let sha256 = sha256_hex(&bytes);
        let size = bytes.len() as u64;

        files.insert(normalized, FileEntry { sha256, size });
    }

    Ok(files)
}
