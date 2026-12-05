use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use owo_colors::OwoColorize;

use crate::diff_util::format_file_diff;
use crate::error::Result;
use crate::i18n::Lang;
use crate::ignore_walk::scan_working_tree;
use crate::model::FileEntry;
use crate::storage::{compare_snapshots, Repository};

enum SnapshotSource {
    WorkingTree,
    Objects,
}

pub fn run(
    dir: &Path,
    hash: Option<String>,
    other_hash: Option<String>,
    lang: Lang,
) -> Result<()> {
    let repo = Repository::open(dir)?;
    let commits = repo.load_commits()?;

    let empty = BTreeMap::new();

    match (hash, other_hash) {
        // Working tree diff against latest commit
        (None, None) => {
            let base = commits.last().map(|c| &c.files).unwrap_or(&empty);
            let current = scan_working_tree(&repo.root)?;
            print_diff(
                &repo,
                base,
                &current,
                SnapshotSource::Objects,
                SnapshotSource::WorkingTree,
                lang,
            )
        }
        // Single commit diff against its parent
        (Some(target_hash), None) => {
            let target = repo.find_commit(&commits, &target_hash)?;
            let parent_files = target
                .parent
                .as_deref()
                .and_then(|pid| commits.iter().find(|c| c.id == pid))
                .map(|c| &c.files)
                .unwrap_or(&empty);

            println!(
                "{} {} — {}\n",
                lang.t("Изменения в коммите", "Changes in commit").dimmed(),
                target.id.yellow().bold(),
                target.message.bold()
            );

            print_diff(
                &repo,
                parent_files,
                &target.files,
                SnapshotSource::Objects,
                SnapshotSource::Objects,
                lang,
            )
        }
        // Diff between two commits
        (Some(hash_a), Some(hash_b)) => {
            let commit_a = repo.find_commit(&commits, &hash_a)?;
            let commit_b = repo.find_commit(&commits, &hash_b)?;

            println!(
                "{} {} → {}\n",
                lang.t("Сравнение коммитов", "Comparing commits").dimmed(),
                commit_a.id.yellow().bold(),
                commit_b.id.yellow().bold()
            );

            print_diff(
                &repo,
                &commit_a.files,
                &commit_b.files,
                SnapshotSource::Objects,
                SnapshotSource::Objects,
                lang,
            )
        }
        (None, Some(_)) => unreachable!("clap guarantees positional args are filled in order"),
    }
}

fn print_diff(
    repo: &Repository,
    base: &BTreeMap<String, FileEntry>,
    target: &BTreeMap<String, FileEntry>,
    base_src: SnapshotSource,
    target_src: SnapshotSource,
    lang: Lang,
) -> Result<()> {
    let status = compare_snapshots(base, target);

    if status.is_clean() {
        println!(
            "{} {}",
            "[ok]".green().bold(),
            lang.t("Отличий не найдено.", "No differences found.")
                .green()
        );
        return Ok(());
    }

    for path in &status.added {
        let new_bytes = load_bytes(repo, path, target, &target_src)?;
        print!("{}", format_file_diff(path, None, Some(&new_bytes), lang));
    }

    for path in &status.modified {
        let old_bytes = load_bytes(repo, path, base, &base_src)?;
        let new_bytes = load_bytes(repo, path, target, &target_src)?;
        print!(
            "{}",
            format_file_diff(path, Some(&old_bytes), Some(&new_bytes), lang)
        );
    }

    for path in &status.deleted {
        let old_bytes = load_bytes(repo, path, base, &base_src)?;
        print!("{}", format_file_diff(path, Some(&old_bytes), None, lang));
    }

    Ok(())
}

fn load_bytes(
    repo: &Repository,
    rel_path: &str,
    snapshot: &BTreeMap<String, FileEntry>,
    source: &SnapshotSource,
) -> Result<Vec<u8>> {
    match source {
        SnapshotSource::WorkingTree => Ok(fs::read(repo.root.join(rel_path))?),
        SnapshotSource::Objects => {
            let entry = &snapshot[rel_path];
            repo.read_object(&entry.sha256)
        }
    }
}
