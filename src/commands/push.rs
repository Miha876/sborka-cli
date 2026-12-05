use std::collections::BTreeMap;
use std::path::Path;

use owo_colors::OwoColorize;

use crate::error::{Result, SborkaError};
use crate::i18n::Lang;
use crate::model::{PushObject, PushPayload};
use crate::storage::{bytes_to_hex, resolve_sync_config, Repository};

pub fn run(dir: &Path, dry_run: bool, lang: Lang) -> Result<()> {
    let repo = Repository::open(dir)?;
    let config = repo.load_config()?;
    let sync = resolve_sync_config(config.sync).ok_or(SborkaError::NotLoggedIn)?;
    let commits = repo.load_commits()?;

    let latest = commits.last().ok_or(SborkaError::NoCommitsYet)?.clone();

    // Collect deduplicated objects referenced by the latest commit.
    let mut objects = BTreeMap::new();
    for entry in latest.files.values() {
        if objects.contains_key(&entry.sha256) {
            continue;
        }
        let raw = repo.read_object(&entry.sha256)?;
        let push_obj = match String::from_utf8(raw) {
            Ok(text) => PushObject {
                encoding: "utf-8".to_string(),
                data: text,
            },
            Err(err) => PushObject {
                encoding: "hex".to_string(),
                data: bytes_to_hex(err.as_bytes()),
            },
        };
        objects.insert(entry.sha256.clone(), push_obj);
    }

    let payload = PushPayload {
        project: config.project_name,
        commit: latest,
        objects,
    };

    let endpoint = format!("{}/api/hub/push", sync.url.trim_end_matches('/'));

    if dry_run {
        println!(
            "{} {} {}",
            "[info]".cyan().bold(),
            lang.t(
                "Режим проверки (--dry-run): пакет НЕ отправлен. Эндпоинт:",
                "Dry-run mode (--dry-run): payload NOT sent. Endpoint:"
            )
            .cyan(),
            endpoint.bold()
        );
        let pretty = serde_json::to_string_pretty(&payload)?;
        println!("{pretty}");
        return Ok(());
    }

    let json_value = serde_json::to_value(&payload)?;
    let response = ureq::post(&endpoint)
        .set("Authorization", &format!("Bearer {}", sync.token))
        .set("Content-Type", "application/json")
        .send_json(json_value);

    match response {
        Ok(resp) => {
            let status_code = resp.status();
            println!(
                "{} {}",
                "[ok]".green().bold(),
                match lang {
                    Lang::Ru => format!(
                        "Коммит {} успешно отправлен на {} (HTTP {status_code}).",
                        payload.commit.id.yellow().bold(),
                        endpoint.cyan()
                    ),
                    Lang::En => format!(
                        "Commit {} successfully pushed to {} (HTTP {status_code}).",
                        payload.commit.id.yellow().bold(),
                        endpoint.cyan()
                    ),
                }
            );
            Ok(())
        }
        Err(ureq::Error::Status(code, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            let detail = if body.trim().is_empty() {
                format!("HTTP {code}")
            } else {
                format!("HTTP {code} — {}", body.trim())
            };
            Err(SborkaError::HttpFailed(detail))
        }
        Err(ureq::Error::Transport(err)) => Err(SborkaError::HttpFailed(err.to_string())),
    }
}
