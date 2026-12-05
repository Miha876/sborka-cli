use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use chrono::Utc;
use owo_colors::OwoColorize;

use crate::diff_util::compute_line_stats;
use crate::error::{Result, SborkaError};
use crate::i18n::Lang;
use crate::ignore_walk::scan_working_tree;
use crate::model::{Commit, CommitStats};
use crate::storage::{compare_snapshots, sha256_hex, Repository};

pub fn run(dir: &Path, message: String, author_override: Option<String>, lang: Lang) -> Result<()> {
    let message = message.trim().to_string();
    if message.is_empty() {
        return Err(SborkaError::EmptyMessage);
    }

    let repo = Repository::open(dir)?;
    let config = repo.load_config()?;
    let mut commits = repo.load_commits()?;

    let empty = BTreeMap::new();
    let base_files = commits.last().map(|c| &c.files).unwrap_or(&empty);
    let current_files = scan_working_tree(&repo.root)?;

    let status = compare_snapshots(base_files, &current_files);
    if status.is_clean() {
        println!(
            "{} {}",
            "!".yellow().bold(),
            lang.t(
                "Нечего сохранять — изменений с последнего коммита нет.",
                "Nothing to commit — no changes since the last commit."
            )
            .yellow()
        );
        return Ok(());
    }

    // Store all current files into content-addressed storage (deduplicated by SHA-256).
    let mut newly_stored_objects = 0usize;
    let mut current_bytes_cache: BTreeMap<String, Vec<u8>> = BTreeMap::new();

    for path in current_files.keys() {
        let full_path = repo.root.join(path);
        let data = fs::read(&full_path)?;
        let (_hash, created) = repo.store_object(&data)?;
        if created {
            newly_stored_objects += 1;
        }
        if status.added.contains(path) || status.modified.contains(path) {
            current_bytes_cache.insert(path.clone(), data);
        }
    }

    // Compute line-level insertions/deletions across changed files.
    let mut total_insertions = 0usize;
    let mut total_deletions = 0usize;

    for path in &status.added {
        if let Some(new_data) = current_bytes_cache.get(path) {
            let ls = compute_line_stats(&[], new_data);
            total_insertions += ls.insertions;
            total_deletions += ls.deletions;
        }
    }

    for path in &status.modified {
        if let (Some(old_entry), Some(new_data)) = (base_files.get(path), current_bytes_cache.get(path)) {
            let old_data = repo.read_object(&old_entry.sha256)?;
            let ls = compute_line_stats(&old_data, new_data);
            total_insertions += ls.insertions;
            total_deletions += ls.deletions;
        }
    }

    for path in &status.deleted {
        if let Some(old_entry) = base_files.get(path) {
            let old_data = repo.read_object(&old_entry.sha256)?;
            let ls = compute_line_stats(&old_data, &[]);
            total_insertions += ls.insertions;
            total_deletions += ls.deletions;
        }
    }

    let parent = commits.last().map(|c| c.id.clone());
    let timestamp = Utc::now();
    let author = author_override
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| config.author.clone());

    let stats = CommitStats {
        files_changed: status.total_changes(),
        added_files: status.added.len(),
        modified_files: status.modified.len(),
        deleted_files: status.deleted.len(),
        insertions: total_insertions,
        deletions: total_deletions,
    };

    // Build deterministic commit hash.
    let mut hash_input = String::new();
    hash_input.push_str(parent.as_deref().unwrap_or("ROOT"));
    hash_input.push('\n');
    hash_input.push_str(&timestamp.to_rfc3339());
    hash_input.push('\n');
    hash_input.push_str(&author);
    hash_input.push('\n');
    hash_input.push_str(&message);
    hash_input.push('\n');
    for (path, entry) in &current_files {
        hash_input.push_str(path);
        hash_input.push(':');
        hash_input.push_str(&entry.sha256);
        hash_input.push('\n');
    }

    let full_hash = sha256_hex(hash_input.as_bytes());
    let mut id = full_hash[..7].to_string();
    // Guard against unlikely 7-char collision.
    if commits.iter().any(|c| c.id == id) {
        id = full_hash[..10].to_string();
    }

    let commit = Commit {
        id: id.clone(),
        full_hash,
        parent,
        timestamp,
        author,
        message: message.clone(),
        stats: stats.clone(),
        files: current_files,
    };

    commits.push(commit);
    repo.save_commits(&commits)?;

    println!(
        "{} {} {}",
        "[ok]".green().bold(),
        match lang {
            Lang::Ru => format!("Коммит {} сохранён:", id.yellow().bold()),
            Lang::En => format!("Commit {} saved:", id.yellow().bold()),
        },
        message.bold()
    );
    println!(
        "  {}: {} ({} / {})",
        lang.t("Изменения", "Changes").dimmed(),
        match lang {
            Lang::Ru => format!("{} файл(ов)", stats.files_changed),
            Lang::En => format!("{} file(s)", stats.files_changed),
        },
        format!("+{}", stats.insertions).green(),
        format!("-{}", stats.deletions).red()
    );
    println!(
        "  {}: {}",
        lang.t("Новых объектов в хранилище", "New objects stored").dimmed(),
        newly_stored_objects
    );

    Ok(())
}
