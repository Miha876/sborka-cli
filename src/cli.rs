use clap::{Parser, Subcommand};

use crate::i18n::Lang;

/// СБОРКА CLI — дружелюбный мини-VCS для учеников онлайн-школы «СБОРКА».
#[derive(Debug, Parser)]
#[command(
    name = "sborka",
    version,
    about = "Дружелюбный мини-VCS для учеников онлайн-школы «СБОРКА»",
    long_about = "СБОРКА (sborka) — упрощённый, понятный аналог Git без пугающих ошибок.\nСохраняй версии проекта, смотри отличия, откатывайся и отправляй работы на платформу."
)]
pub struct Cli {
    /// Язык интерфейса / Interface language (ru | en)
    #[arg(long, value_enum, default_value_t = Lang::Ru, global = true)]
    pub lang: Lang,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Инициализировать проект СБОРКИ в текущей папке / Initialize a SBORKA project
    Init {
        /// Необязательное имя проекта / Optional project name
        name: Option<String>,

        /// Имя автора коммитов / Default commit author name
        #[arg(long)]
        author: Option<String>,
    },

    /// Показать текущие изменения в проекте / Show working tree changes
    Status,

    /// Сохранить снимок проекта в историю / Save a snapshot of the project
    Commit {
        /// Короткое описание изменений / Short commit message
        #[arg(short = 'm', long = "message")]
        message: String,

        /// Переопределить автора для этого коммита / Override author for this commit
        #[arg(long)]
        author: Option<String>,
    },

    /// Показать историю коммитов / Show commit history
    Log {
        /// Максимальное количество коммитов / Maximum number of commits to show
        #[arg(short = 'n', long)]
        limit: Option<usize>,
    },

    /// Показать построчные отличия / Show colored line-by-line diff
    Diff {
        /// Хэш коммита (если не указан — отличия рабочей папки) / Commit hash (working tree if omitted)
        hash: Option<String>,

        /// Второй хэш коммита для сравнения двух коммитов / Optional second commit hash
        other_hash: Option<String>,
    },

    /// Безопасно откатить файлы к выбранному коммиту / Safely restore working tree to a commit
    Restore {
        /// Хэш (или префикс хэша) целевого коммита / Target commit hash (or prefix)
        hash: String,

        /// Принудительный откат даже при наличии несохранённых изменений / Force restore even with unsaved changes
        #[arg(short = 'f', long)]
        force: bool,
    },

    /// Настроить подключение к платформе СБОРКИ / Configure sync credentials
    Login {
        /// Токен доступа / Access token
        #[arg(long)]
        token: String,

        /// Адрес сервера платформы (например, https://hub.sborka.school) / Platform server URL
        #[arg(long)]
        url: String,
    },

    /// Отправить последний коммит на платформу / Push latest commit to the hub API
    Push {
        /// Показать JSON-пакет без фактической отправки / Print JSON payload without sending
        #[arg(long)]
        dry_run: bool,
    },
}
