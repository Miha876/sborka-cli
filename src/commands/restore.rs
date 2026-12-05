use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use owo_colors::OwoColorize;

use crate::error::{Result, SborkaError};
use crate::i18n::Lang;
use crate::ignore_walk::scan_working_tree;
use crate::storage::{compare_snapshots, Repository};

pub fn run(dir: &Path, hash: String, force: bool, lang: Lang) -> Result<()> {
    let repo = Repository::open(dir)?;
    let commits = repo.load_commits()?;

    if commits.is_empty() {
        return Err(SborkaError::NoCommitsYet);
    }

    let target = repo.find_commit(&commits, &hash)?;
    let working_files = scan_working_tree(&repo.root)?;

    let empty = BTreeMap::new();
    let latest_files = commits.last().map(|c| &c.files).unwrap_or(&empty);
    let dirty_status = compare_snapshots(latest_files, &working_files);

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
        return Err(SborkaError::UnsavedChanges);
    }

    // Verify all target objects exist before modifying the working tree.
    let mut restored_contents = Vec::with_capacity(target.files.len());
    for (rel_path, entry) in &target.files {
        let bytes = repo.read_object(&entry.sha256)?;
        restored_contents.push((rel_path.clone(), bytes));
    }

    // Remove working files that do not exist in the target commit (ignored files are untouched).
    let mut removed_count = 0usize;
    for rel_path in working_files.keys() {
        if !target.files.contains_key(rel_path) {
            let full_path = repo.root.join(rel_path);
            if full_path.exists() {
                fs::remove_file(&full_path)?;
                removed_count += 1;
                cleanup_empty_parents(full_path.parent(), &repo.root);
            }
        }
    }

    // Write target commit files.
    let mut restored_count = 0usize;
    for (rel_path, bytes) in restored_contents {
        let full_path = repo.root.join(&rel_path);
        if let Some(parent) = full_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&full_path, bytes)?;
        restored_count += 1;
    }

    println!(
        "{} {}",
        "[ok]".green().bold(),
        match lang {
            Lang::Ru => format!(
                "Рабочая папка откачена к коммиту {} («{}»).",
                target.id.yellow().bold(),
                target.message
            ),
            Lang::En => format!(
                "Working directory restored to commit {} (\"{}\").",
                target.id.yellow().bold(),
                target.message
            ),
        }
    );
    println!(
        "  {}: {}, {}: {}",
        lang.t("Восстановлено файлов", "Restored files").dimmed(),
        restored_count,
        lang.t("удалено лишних", "removed extra").dimmed(),
        removed_count
    );

    Ok(())
}

/// Removes empty parent directories created by deleted files, stopping at `stop_at`.
fn cleanup_empty_parents(mut dir: Option<&Path>, stop_at: &Path) {
    while let Some(current) = dir {
        if current == stop_at {
            break;
        }
        match fs::remove_dir(current) {
            Ok(()) => dir = current.parent(),
            Err(_) => break,
        }
    }
}
