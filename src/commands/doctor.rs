use std::path::Path;
use std::time::Duration;

use owo_colors::OwoColorize;
use serde_json::Value;

use crate::commands::login::mask_token;
use crate::commands::update::{fetch_latest_release, is_newer_version, USER_AGENT};
use crate::error::Result;
use crate::i18n::Lang;
use crate::storage::{load_global_auth, Repository};
use crate::DEFAULT_SERVER_URL;

pub fn run(dir: &Path, lang: Lang) -> Result<()> {
    println!(
        "{}",
        lang.t("Диагностика sborka-cli", "sborka-cli diagnostics")
            .bold()
    );

    // 1. CLI version + optional update check (never fails offline)
    let current = env!("CARGO_PKG_VERSION");
    match fetch_latest_release(5) {
        Ok(release) => {
            let latest = release.tag_name.trim();
            if is_newer_version(current, latest) {
                println!(
                    "  {} {}: {} ({})",
                    "!".yellow().bold(),
                    lang.t("Версия", "Version"),
                    format!("v{current}").cyan(),
                    match lang {
                        Lang::Ru => format!("доступно обновление {latest} — запусти `sborka update`"),
                        Lang::En => format!("update {latest} available — run `sborka update`"),
                    }
                    .yellow()
                );
            } else {
                println!(
                    "  {} {}: {} ({})",
                    "[ok]".green().bold(),
                    lang.t("Версия", "Version"),
                    format!("v{current}").cyan(),
                    lang.t("актуальная", "up to date").dimmed()
                );
            }
        }
        Err(_) => {
            println!(
                "  {} {}: {} ({})",
                "[ok]".green().bold(),
                lang.t("Версия", "Version"),
                format!("v{current}").cyan(),
                lang.t(
                    "не удалось проверить обновления",
                    "update check unavailable"
                )
                .dimmed()
            );
        }
    }

    // 2. Repository (.sborka) status
    let repo_result = Repository::open(dir);
    let config = match &repo_result {
        Ok(repo) => {
            let loaded = repo.load_config().ok();
            let detail = loaded
                .as_ref()
                .map(|c| c.project_name.as_str())
                .unwrap_or(".sborka");
            println!(
                "  {} {}: {} ({})",
                "[ok]".green().bold(),
                lang.t("Проект (.sborka)", "Project (.sborka)"),
                lang.t("инициализирован", "initialized").green(),
                detail.dimmed()
            );
            loaded
        }
        Err(_) => {
            println!(
                "  {} {}: {} ({})",
                "[err]".red().bold(),
                lang.t("Проект (.sborka)", "Project (.sborka)"),
                lang.t("не найден в текущей папке", "not initialized in current folder")
                    .red(),
                lang.t("выполни `sborka init`", "run `sborka init`").dimmed()
            );
            None
        }
    };

    // 3. Token & Server URL (local `.sborka/config.json` first, then global `~/.sborka/auth.json`)
    let (server_url, token) = if let Some(sync) = config.and_then(|c| c.sync) {
        let masked = mask_token(&sync.token);
        println!(
            "  {} {}: {} | {}: {}",
            "[ok]".green().bold(),
            lang.t("Сервер", "Server"),
            sync.url.cyan(),
            lang.t("Токен", "Token"),
            masked.dimmed()
        );
        (sync.url, Some(sync.token))
    } else if let Some(auth) = load_global_auth() {
        let masked = mask_token(&auth.token);
        let user_suffix = match auth.username.as_deref().filter(|u| !u.is_empty()) {
            Some(user) => format!(" | {}: {}", lang.t("Пользователь", "User"), user.green()),
            None => String::new(),
        };
        println!(
            "  {} {}: {} | {}: {}{} ({})",
            "[ok]".green().bold(),
            lang.t("Сервер", "Server"),
            auth.url.cyan(),
            lang.t("Токен", "Token"),
            masked.dimmed(),
            user_suffix,
            lang.t("глобально", "global").dimmed()
        );
        (auth.url, Some(auth.token))
    } else {
        println!(
            "  {} {}: {} ({}: {})",
            "[err]".red().bold(),
            lang.t("Авторизация", "Auth"),
            lang.t("токен не настроен", "token not configured").red(),
            lang.t("URL по умолчанию", "default URL").dimmed(),
            DEFAULT_SERVER_URL.cyan()
        );
        (DEFAULT_SERVER_URL.to_string(), None)
    };

    // 4. Ping <url>/api/hub/projects
    let endpoint = format!("{}/api/hub/projects", server_url.trim_end_matches('/'));
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(5))
        .build();
    let mut req = agent.get(&endpoint).set("User-Agent", USER_AGENT);
    if let Some(tok) = &token {
        req = req.set("Authorization", &format!("Bearer {tok}"));
    }

    match req.call() {
        Ok(resp) => {
            let status = resp.status();
            let storage = resp
                .into_json::<Value>()
                .ok()
                .and_then(|v| {
                    v.get("storage")
                        .and_then(|s| s.as_str().map(str::to_string))
                });
            if status == 200 {
                let storage_info = match storage {
                    Some(s) => format!("storage: {s}"),
                    None => "storage: —".to_string(),
                };
                println!(
                    "  {} {}: {} (HTTP 200, {})",
                    "[ok]".green().bold(),
                    lang.t("Связь с сервером", "Server ping"),
                    endpoint.cyan(),
                    storage_info.green()
                );
            } else {
                println!(
                    "  {} {}: {} (HTTP {status})",
                    "[err]".red().bold(),
                    lang.t("Связь с сервером", "Server ping"),
                    endpoint.cyan()
                );
            }
        }
        Err(ureq::Error::Status(code, _)) => {
            println!(
                "  {} {}: {} (HTTP {code})",
                "[err]".red().bold(),
                lang.t("Связь с сервером", "Server ping"),
                endpoint.cyan()
            );
        }
        Err(ureq::Error::Transport(err)) => {
            println!(
                "  {} {}: {} ({})",
                "[err]".red().bold(),
                lang.t("Связь с сервером", "Server ping"),
                endpoint.cyan(),
                err.to_string().red()
            );
        }
    }

    Ok(())
}
