use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use owo_colors::OwoColorize;

use crate::diff_util::compute_line_stats;
use crate::error::{Result, SborkaError};
use crate::i18n::Lang;
use crate::ignore_walk::scan_working_tree;
use crate::model::{CommitStats, Config, SyncConfig};
use crate::remote::{
    build_snapshot_commit, decode_remote_file, fetch_hub_project, resolve_default_clone_dir_name,
    validate_safe_rel_path, validate_slug,
};
use crate::storage::{default_author, load_global_auth, Repository, OBJECTS_DIR, SBORKA_DIR};
use crate::DEFAULT_SERVER_URL;

pub fn run(
    cwd: &Path,
    slug: String,
    dir: Option<PathBuf>,
    url_override: Option<String>,
    lang: Lang,
) -> Result<()> {
    let clean_slug = validate_slug(&slug)?;

    let auth = load_global_auth().ok_or(SborkaError::NotLoggedIn)?;
    let token = auth.token.trim().to_string();
    if token.is_empty() {
        return Err(SborkaError::NotLoggedIn);
    }

    let raw_url = match url_override {
        Some(u) => u,
        None => {
            if auth.url.trim().is_empty() {
                DEFAULT_SERVER_URL.to_string()
            } else {
                auth.url.clone()
            }
        }
    };
    let clean_url = raw_url.trim().trim_end_matches('/').to_string();
    if !(clean_url.starts_with("http://") || clean_url.starts_with("https://")) {
        return Err(SborkaError::InvalidUrl(raw_url));
    }

    println!(
        "{} {}",
        "[info]".cyan().bold(),
        match lang {
            Lang::Ru => format!(
                "Загружаю проект {} с {}...",
                clean_slug.cyan().bold(),
                clean_url.dimmed()
            ),
            Lang::En => format!(
                "Fetching project {} from {}...",
                clean_slug.cyan().bold(),
                clean_url.dimmed()
            ),
        }
    );

    let response = fetch_hub_project(&clean_url, &token, &clean_slug)?;
    let project = response.project;

    // Validate all remote file paths and decode contents BEFORE touching the local filesystem.
    let mut validated_files: Vec<(PathBuf, Vec<u8>)> = Vec::with_capacity(project.files.len());
    for file in &project.files {
        let (rel_path, _norm) = validate_safe_rel_path(&file.path)?;
        let bytes = decode_remote_file(file)?;
        validated_files.push((rel_path, bytes));
    }

    let target_dir = match dir {
        Some(custom) => {
            if custom.is_absolute() {
                custom
            } else {
                cwd.join(custom)
            }
        }
        None => {
            let folder_name = resolve_default_clone_dir_name(&project.name, &clean_slug);
            cwd.join(folder_name)
        }
    };

    if target_dir.exists() {
        if !target_dir.is_dir() {
            return Err(SborkaError::TargetDirNotEmpty(
                target_dir.display().to_string(),
            ));
        }
        if fs::read_dir(&target_dir)?.next().is_some() {
            return Err(SborkaError::TargetDirNotEmpty(
                target_dir.display().to_string(),
            ));
        }
    } else {
        fs::create_dir_all(&target_dir)?;
    }

    // Write project files.
    for (rel_path, bytes) in &validated_files {
        let full_path = target_dir.join(rel_path);
        if let Some(parent) = full_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&full_path, bytes)?;
    }

    // Initialize `.sborka/` structure without creating an extra untracked `.sborkaignore`.
    fs::create_dir_all(target_dir.join(SBORKA_DIR).join(OBJECTS_DIR))?;
    let repo = Repository {
        root: target_dir.clone(),
    };

    let project_name = if project.name.trim().is_empty() {
        clean_slug.clone()
    } else {
        project.name.trim().to_string()
    };

    let remote_slug = if project.slug.trim().is_empty() {
        clean_slug.clone()
    } else {
        project.slug.trim().to_string()
    };

    let local_author = auth
        .username
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            project.author.as_ref().and_then(|a| {
                a.name
                    .as_deref()
                    .or(a.username.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
        })
        .map(str::to_string)
        .unwrap_or_else(default_author);

    let config = Config {
        project_name: project_name.clone(),
        author: local_author.clone(),
        created_at: Utc::now(),
        sync: Some(SyncConfig {
            url: clean_url,
            token,
        }),
        remote_slug: Some(remote_slug.clone()),
    };
    repo.save_config(&config)?;

    // Scan working tree and store objects so `sborka status` is clean immediately after clone.
    let working_files = scan_working_tree(&repo.root)?;
    let mut total_insertions = 0usize;
    for rel_path in working_files.keys() {
        let data = fs::read(repo.root.join(rel_path))?;
        repo.store_object(&data)?;
        total_insertions += compute_line_stats(&[], &data).insertions;
    }

    let mut commits = Vec::new();
    if project.latest_commit.is_some() || !working_files.is_empty() {
        let stats = CommitStats {
            files_changed: working_files.len(),
            added_files: working_files.len(),
            modified_files: 0,
            deleted_files: 0,
            insertions: total_insertions,
            deletions: 0,
        };
        let fallback_msg = format!("Cloned from {remote_slug}");
        let initial_commit = build_snapshot_commit(
            working_files,
            project.latest_commit.as_ref(),
            None,
            &[],
            &local_author,
            &fallback_msg,
            stats,
        );
        commits.push(initial_commit);
    }
    repo.save_commits(&commits)?;

    let display_dir = target_dir
        .strip_prefix(cwd)
        .unwrap_or(&target_dir)
        .display()
        .to_string();

    println!(
        "{} {}",
        "[ok]".green().bold(),
        match lang {
            Lang::Ru => format!(
                "Проект {} ({}) склонирован в {}.",
                project_name.cyan().bold(),
                remote_slug.dimmed(),
                display_dir.yellow()
            ),
            Lang::En => format!(
                "Project {} ({}) cloned into {}.",
                project_name.cyan().bold(),
                remote_slug.dimmed(),
                display_dir.yellow()
            ),
        }
    );
    println!(
        "  {}: {}",
        lang.t("Файлов", "Files").dimmed(),
        validated_files.len()
    );
    if let Some(last) = commits.last() {
        println!(
            "  {}: {} ({})",
            lang.t("Коммит", "Commit").dimmed(),
            last.id.yellow().bold(),
            last.message.dimmed()
        );
    }

    Ok(())
}
