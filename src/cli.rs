use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

use crate::i18n::Lang;

/// Supported shells for `sborka completions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CompletionShell {
    Powershell,
    Bash,
    Zsh,
}

/// SBORKA CLI — локальный контроль версий и синхронизация со СБОРКА Болт.
#[derive(Debug, Parser)]
#[command(
    name = "sborka",
    version,
    disable_version_flag = true,
    about = "SBORKA CLI — local version control and Bolt sync",
    long_about = "sborka — lightweight version control CLI for SBORKA Bolt.\nTrack snapshots, inspect diffs, restore versions, and push projects."
)]
pub struct Cli {
    /// Показать версию / Print version
    #[arg(short = 'v', short_alias = 'V', long = "version", action = clap::ArgAction::Version)]
    _version: Option<bool>,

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

    /// Войти в аккаунт СБОРКИ (через браузер или по токену) / Log in to SBORKA (via browser or token)
    Login {
        /// Токен доступа (если не указан — вход через браузер) / Access token (omit for browser login)
        #[arg(long)]
        token: Option<String>,

        /// Адрес сервера платформы / Platform server URL
        #[arg(long, default_value = crate::DEFAULT_SERVER_URL)]
        url: String,
    },

    /// Отправить последний коммит на платформу / Push latest commit to the hub API
    Push {
        /// Показать JSON-пакет без фактической отправки / Print JSON payload without sending
        #[arg(long)]
        dry_run: bool,
    },

    /// Клонировать проект с платформы СБОРКА / Clone a project from SBORKA hub
    Clone {
        /// Slug проекта на платформе / Project slug on the hub
        slug: String,

        /// Целевая папка (по умолчанию имя проекта) / Target directory (defaults to project name)
        dir: Option<PathBuf>,

        /// Адрес сервера платформы / Platform server URL override
        #[arg(long)]
        url: Option<String>,
    },

    /// Скачать актуальную версию проекта с платформы / Pull latest project state from the hub
    Pull {
        /// Принудительно обновить, перезаписав локальные изменения / Force pull even with unsaved changes
        #[arg(short = 'f', long)]
        force: bool,
    },

    /// Сгенерировать скрипт автодополнения для оболочки / Generate shell completion script
    Completions {
        /// Целевая оболочка / Target shell (powershell | bash | zsh)
        #[arg(value_enum)]
        shell: CompletionShell,
    },

    /// Проверить или установить обновление sborka-cli / Check for or install updates
    Update {
        /// Только проверить наличие новой версии / Only check if a newer version exists
        #[arg(long)]
        check: bool,
    },

    /// Проверить состояние установки и подключения / Run environment diagnostics
    Doctor,

    /// Открыть страницу проектов СБОРКИ в браузере / Open SBORKA projects page in browser
    Open,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_uses_default_server_url_when_omitted() {
        let cli = Cli::try_parse_from(["sborka", "login", "--token", "sbk_test_123"])
            .expect("login without --url should parse");
        match cli.command {
            Commands::Login { token, url } => {
                assert_eq!(token.as_deref(), Some("sbk_test_123"));
                assert_eq!(url, crate::DEFAULT_SERVER_URL);
                assert_eq!(url, "https://sborka-iota.vercel.app");
            }
            other => panic!("expected Login command, got {other:?}"),
        }
    }

    #[test]
    fn login_without_token_uses_browser_mode() {
        let cli = Cli::try_parse_from(["sborka", "login"])
            .expect("login without --token should parse");
        match cli.command {
            Commands::Login { token, url } => {
                assert_eq!(token, None);
                assert_eq!(url, crate::DEFAULT_SERVER_URL);
            }
            other => panic!("expected Login command, got {other:?}"),
        }
    }

    #[test]
    fn login_accepts_custom_url_override() {
        let cli = Cli::try_parse_from([
            "sborka",
            "login",
            "--token",
            "sbk_test_123",
            "--url",
            "https://custom.example.com",
        ])
        .expect("login with custom --url should parse");
        match cli.command {
            Commands::Login { token, url } => {
                assert_eq!(token.as_deref(), Some("sbk_test_123"));
                assert_eq!(url, "https://custom.example.com");
            }
            other => panic!("expected Login command, got {other:?}"),
        }
    }

    #[test]
    fn clone_parses_slug_optional_dir_and_url() {
        let cli = Cli::try_parse_from([
            "sborka",
            "clone",
            "cli-alice-habit-tracker",
            "my-dir",
            "--url",
            "https://hub.example.com",
        ])
        .expect("clone should parse");
        match cli.command {
            Commands::Clone { slug, dir, url } => {
                assert_eq!(slug, "cli-alice-habit-tracker");
                assert_eq!(dir, Some(PathBuf::from("my-dir")));
                assert_eq!(url.as_deref(), Some("https://hub.example.com"));
            }
            other => panic!("expected Clone command, got {other:?}"),
        }
    }

    #[test]
    fn pull_parses_force_flag() {
        let cli_default = Cli::try_parse_from(["sborka", "pull"]).expect("pull should parse");
        assert!(matches!(cli_default.command, Commands::Pull { force: false }));

        let cli_force =
            Cli::try_parse_from(["sborka", "pull", "--force"]).expect("pull --force should parse");
        assert!(matches!(cli_force.command, Commands::Pull { force: true }));
    }

    #[test]
    fn completions_parses_all_supported_shells() {
        for (arg, expected) in [
            ("powershell", CompletionShell::Powershell),
            ("bash", CompletionShell::Bash),
            ("zsh", CompletionShell::Zsh),
        ] {
            let cli = Cli::try_parse_from(["sborka", "completions", arg])
                .expect("completions should parse");
            match cli.command {
                Commands::Completions { shell } => assert_eq!(shell, expected),
                other => panic!("expected Completions command, got {other:?}"),
            }
        }
    }
}
