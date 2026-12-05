use std::collections::BTreeMap;
use std::path::Path;

use owo_colors::OwoColorize;

use crate::error::Result;
use crate::i18n::Lang;
use crate::ignore_walk::scan_working_tree;
use crate::storage::{compare_snapshots, Repository};

pub fn run(dir: &Path, lang: Lang) -> Result<()> {
    let repo = Repository::open(dir)?;
    let config = repo.load_config()?;
    let commits = repo.load_commits()?;

    let empty = BTreeMap::new();
    let base_files = commits.last().map(|c| &c.files).unwrap_or(&empty);
    let current_files = scan_working_tree(&repo.root)?;

    let status = compare_snapshots(base_files, &current_files);

    println!(
        "{} {} {}",
        lang.t("Проект:", "Project:").dimmed(),
        config.project_name.cyan().bold(),
        match commits.last() {
            Some(c) => format!("({}: {})", lang.t("последний коммит", "last commit"), c.id)
                .dimmed()
                .to_string(),
            None => format!("({})", lang.t("коммитов пока нет", "no commits yet"))
                .dimmed()
                .to_string(),
        }
    );

    if status.is_clean() {
        println!(
            "\n{} {}",
            "[ok]".green().bold(),
            lang.t(
                "Рабочая папка чиста — изменений нет.",
                "Working directory is clean — no changes."
            )
            .green()
        );
        return Ok(());
    }

    if !status.added.is_empty() {
        println!(
            "\n{} ({}):",
            lang.t("Добавленные файлы", "Added files").green().bold(),
            status.added.len()
        );
        for path in &status.added {
            println!("  {} {}", "+".green().bold(), path.green());
        }
    }

    if !status.modified.is_empty() {
        println!(
            "\n{} ({}):",
            lang.t("Изменённые файлы", "Modified files").yellow().bold(),
            status.modified.len()
        );
        for path in &status.modified {
            println!("  {} {}", "~".yellow().bold(), path.yellow());
        }
    }

    if !status.deleted.is_empty() {
        println!(
            "\n{} ({}):",
            lang.t("Удалённые файлы", "Deleted files").red().bold(),
            status.deleted.len()
        );
        for path in &status.deleted {
            println!("  {} {}", "-".red().bold(), path.red());
        }
    }

    println!(
        "\n{}",
        lang.t(
            "Подсказка: сохрани изменения командой `sborka commit -m \"Что изменилось\"`.",
            "Hint: save these changes with `sborka commit -m \"What changed\"`."
        )
        .dimmed()
    );

    Ok(())
}
