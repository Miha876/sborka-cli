use std::path::Path;

use chrono::Local;
use owo_colors::OwoColorize;

use crate::error::Result;
use crate::i18n::Lang;
use crate::storage::Repository;

pub fn run(dir: &Path, limit: Option<usize>, lang: Lang) -> Result<()> {
    let repo = Repository::open(dir)?;
    let commits = repo.load_commits()?;

    if commits.is_empty() {
        println!(
            "{} {}",
            "[info]".cyan().bold(),
            lang.t(
                "История коммитов пока пуста. Сделай первый коммит командой `sborka commit -m \"Начало\"`.",
                "Commit history is empty. Create your first commit with `sborka commit -m \"Initial\"`."
            )
        );
        return Ok(());
    }

    let total = commits.len();
    let max_items = limit.unwrap_or(total);

    for (idx, commit) in commits.iter().rev().take(max_items).enumerate() {
        let local_time = commit.timestamp.with_timezone(&Local);
        let formatted_time = local_time.format("%Y-%m-%d %H:%M:%S");

        let latest_badge = if idx == 0 {
            format!(" {}", lang.t("(последний)", "(latest)").cyan())
        } else {
            String::new()
        };

        println!(
            "{} {}{}",
            "●".yellow().bold(),
            commit.id.yellow().bold(),
            latest_badge
        );
        println!("  {}", commit.message.bold());
        println!(
            "  {} {}  •  {} {}  •  {} {} ({} / {})",
            lang.t("Автор:", "Author:").dimmed(),
            commit.author,
            lang.t("Дата:", "Date:").dimmed(),
            formatted_time,
            lang.t("Файлов:", "Files:").dimmed(),
            commit.stats.files_changed,
            format!("+{}", commit.stats.insertions).green(),
            format!("-{}", commit.stats.deletions).red(),
        );
        println!();
    }

    if let Some(lim) = limit {
        if lim < total {
            println!(
                "{}",
                match lang {
                    Lang::Ru => format!("Показано {lim} из {total} коммитов."),
                    Lang::En => format!("Showing {lim} of {total} commits."),
                }
                .dimmed()
            );
        }
    }

    Ok(())
}
