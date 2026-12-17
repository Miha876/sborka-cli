use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use owo_colors::OwoColorize;

use crate::diff_util::compute_line_stats;
use crate::error::{Result, SborkaError};
use crate::i18n::Lang;
use crate::ignore_walk::scan_working_tree;
use crate::model::CommitStats;
use crate::remote::{
    build_snapshot_commit, cleanup_empty_parents, decode_remote_file, fetch_hub_project,
    validate_safe_rel_path, validate_slug,
};
use crate::storage::{compare_snapshots, resolve_sync_config, Repository};

pub fn run(dir: &Path, force: bool, lang: Lang) -> Result<()> {
    let repo = Repository::open(dir)?;
    let mut config = repo.load_config()?;
    let sync = resolve_sync_config(config.sync.clone()).ok_or(SborkaError::NotLoggedIn)?;
    let mut commits = repo.load_commits()?;

    let raw_slug = config
        .remote_slug
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| config.project_name.clone());
    let slug = validate_slug(&raw_slug)?;

    let empty = BTreeMap::new();
    let base_files = commits.last().map(|c| &c.files).unwrap_or(&empty);
    let working_files = scan_working_tree(&repo.root)?;
    let dirty_status = compare_snapshots(base_files, &working_files);

    if !dirty_status.is_clean() && !force {
        println!(
            "{} {}",
            "[warn]".yellow().bold(),
            lang.t(
                "Обнаружены несохранённые изменения:",
                "Unsaved changes detected:"
            )
            .yellow()
            .bold()
        );
        for p in &dirty_status.added {
            println!("  {} {}", "+".green(), p);
        }
        for p in &dirty_status.modified {
            println!("  {} {}", "~".yellow(), p);
        }
        for p in &dirty_status.deleted {
            println!("  {} {}", "-".red(), p);
        }
        println!();
        return Err(SborkaError::UnsavedChangesPull);
    }

    println!(
        "{} {}",
        "[info]".cyan().bold(),
        match lang {
            Lang::Ru => format!(
                "Загружаю обновления для {} с {}...",
                slug.cyan().bold(),
                sync.url.dimmed()
            ),
            Lang::En => format!(
                "Fetching updates for {} from {}...",
                slug.cyan().bold(),
                sync.url.dimmed()
            ),
        }
    );

    let response = fetch_hub_project(&sync.url, &sync.token, &slug)?;
    let project = response.project;

    // Validate all remote file paths and decode contents BEFORE modifying local files.
    let mut remote_files: BTreeMap<String, (PathBuf, Vec<u8>)> = BTreeMap::new();
    for file in &project.files {
        let (rel_path, norm) = validate_safe_rel_path(&file.path)?;
        let bytes = decode_remote_file(file)?;
        remote_files.insert(norm, (rel_path, bytes));
    }

    // Remove tracked (or working non-ignored on --force) files that no longer exist on the server.
    let mut removed_count = 0usize;
    let mut paths_to_check: Vec<String> = working_files.keys().cloned().collect();
    for base_path in base_files.keys() {
        if !working_files.contains_key(base_path) {
            paths_to_check.push(base_path.clone());
        }
    }

    for rel_norm in paths_to_check {
        if !remote_files.contains_key(&rel_norm) {
            let full_path = repo.root.join(&rel_norm);
            if full_path.exists() {
                fs::remove_file(&full_path)?;
                removed_count += 1;
                cleanup_empty_parents(full_path.parent(), &repo.root);
            }
        }
    }

    // Write/update files from server.
    for (rel_path, bytes) in remote_files.values() {
        let full_path = repo.root.join(rel_path);
        if let Some(parent) = full_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&full_path, bytes)?;
    }

    // Rescan working tree and store objects.
    let new_working_files = scan_working_tree(&repo.root)?;
    let diff_vs_base = compare_snapshots(base_files, &new_working_files);

    // Persist remote_slug in config.json if it wasn't set yet.
    if config.remote_slug.is_none() && !project.slug.trim().is_empty() {
        config.remote_slug = Some(project.slug.trim().to_string());
        repo.save_config(&config)?;
    }

    let remote_commit_id = project
        .latest_commit
        .as_ref()
        .map(|c| c.id.trim())
        .filter(|s| !s.is_empty());
    let local_commit_id = commits.last().map(|c| c.id.as_str());

    if diff_vs_base.is_clean()
        && (remote_commit_id.is_none() || remote_commit_id == local_commit_id)
    {
        if !dirty_status.is_clean() || removed_count > 0 {
            println!(
                "{} {}",
                "[ok]".green().bold(),
                lang.t(
                    "Рабочая папка обновлена до актуального состояния сервера.",
                    "Working directory updated to latest remote state."
                )
                .green()
            );
        } else {
            println!(
                "{} {}",
                "[ok]".green().bold(),
                lang.t(
                    "Проект уже актуален — обновлений нет.",
                    "Project is already up to date."
                )
                .green()
            );
        }
        return Ok(());
    }

    let mut new_bytes_cache: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for rel_path in new_working_files.keys() {
        let data = fs::read(repo.root.join(rel_path))?;
        repo.store_object(&data)?;
        if diff_vs_base.added.contains(rel_path) || diff_vs_base.modified.contains(rel_path) {
            new_bytes_cache.insert(rel_path.clone(), data);
        }
    }

    let mut total_insertions = 0usize;
    let mut total_deletions = 0usize;

    for path in &diff_vs_base.added {
        if let Some(new_data) = new_bytes_cache.get(path) {
            let ls = compute_line_stats(&[], new_data);
            total_insertions += ls.insertions;
            total_deletions += ls.deletions;
        }
    }
    for path in &diff_vs_base.modified {
        if let (Some(old_entry), Some(new_data)) = (base_files.get(path), new_bytes_cache.get(path))
        {
            if let Ok(old_data) = repo.read_object(&old_entry.sha256) {
                let ls = compute_line_stats(&old_data, new_data);
                total_insertions += ls.insertions;
                total_deletions += ls.deletions;
            }
        }
    }
    for path in &diff_vs_base.deleted {
        if let Some(old_entry) = base_files.get(path) {
            if let Ok(old_data) = repo.read_object(&old_entry.sha256) {
                let ls = compute_line_stats(&old_data, &[]);
                total_insertions += ls.insertions;
                total_deletions += ls.deletions;
            }
        }
    }

    let stats = CommitStats {
        files_changed: diff_vs_base.total_changes(),
        added_files: diff_vs_base.added.len(),
        modified_files: diff_vs_base.modified.len(),
        deleted_files: diff_vs_base.deleted.len(),
        insertions: total_insertions,
        deletions: total_deletions,
    };

    let parent = commits.last().map(|c| c.id.clone());
    let existing_ids: Vec<String> = commits.iter().map(|c| c.id.clone()).collect();
    let fallback_msg = format!("Pulled from {slug}");

    let commit = build_snapshot_commit(
        new_working_files,
        project.latest_commit.as_ref(),
        parent,
        &existing_ids,
        &config.author,
        &fallback_msg,
        stats.clone(),
    );

    let commit_id = commit.id.clone();
    let commit_msg = commit.message.clone();
    commits.push(commit);
    repo.save_commits(&commits)?;

    println!(
        "{} {}",
        "[ok]".green().bold(),
        match lang {
            Lang::Ru => format!(
                "Проект обновлён до коммита {} («{}»).",
                commit_id.yellow().bold(),
                commit_msg
            ),
            Lang::En => format!(
                "Project updated to commit {} (\"{}\").",
                commit_id.yellow().bold(),
                commit_msg
            ),
        }
    );
    println!(
        "  {}: +{} / ~{} / -{}",
        lang.t("Файлы", "Files").dimmed(),
        stats.added_files.to_string().green(),
        stats.modified_files.to_string().yellow(),
        stats.deleted_files.to_string().red()
    );

    Ok(())
}
