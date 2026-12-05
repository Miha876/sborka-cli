use std::path::Path;

use chrono::Utc;
use owo_colors::OwoColorize;

use crate::error::Result;
use crate::i18n::Lang;
use crate::model::Config;
use crate::storage::{default_author, Repository, IGNORE_FILE, SBORKA_DIR};

pub fn run(dir: &Path, name: Option<String>, author: Option<String>, lang: Lang) -> Result<()> {
    let project_name = name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            dir.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "sborka-project".to_string())
        });

    let author_name = author
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(default_author);

    let config = Config {
        project_name: project_name.clone(),
        author: author_name.clone(),
        created_at: Utc::now(),
        sync: None,
        remote_slug: None,
    };

    let (_repo, created_ignore) = Repository::init(dir, &config)?;

    println!(
        "{} {}",
        "[ok]".green().bold(),
        match lang {
            Lang::Ru => format!(
                "Проект {} инициализирован! Создана папка {}.",
                project_name.cyan().bold(),
                SBORKA_DIR.yellow()
            ),
            Lang::En => format!(
                "Project {} initialized! Created {} directory.",
                project_name.cyan().bold(),
                SBORKA_DIR.yellow()
            ),
        }
    );

    println!(
        "  {}: {}",
        lang.t("Автор", "Author").dimmed(),
        author_name.bold()
    );

    if created_ignore {
        println!(
            "  {}: {}",
            lang.t("Создан файл исключений", "Created ignore file").dimmed(),
            IGNORE_FILE.yellow()
        );
    }

    println!(
        "\n{}",
        lang.t(
            "Подсказка: проверь файлы командой `sborka status` и сделай первый коммит через `sborka commit -m \"Начало\"`.",
            "Hint: check files with `sborka status` and create your first commit with `sborka commit -m \"Initial\"`."
        )
        .dimmed()
    );

    Ok(())
}
