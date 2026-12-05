use std::path::Path;

use owo_colors::OwoColorize;

use crate::error::{Result, SborkaError};
use crate::i18n::Lang;
use crate::model::SyncConfig;
use crate::storage::Repository;

pub fn run(dir: &Path, token: String, url: String, lang: Lang) -> Result<()> {
    let token = token.trim().to_string();
    if token.is_empty() {
        return Err(SborkaError::EmptyToken);
    }

    let clean_url = url.trim().trim_end_matches('/').to_string();
    if !(clean_url.starts_with("http://") || clean_url.starts_with("https://")) {
        return Err(SborkaError::InvalidUrl(url));
    }

    let repo = Repository::open(dir)?;
    let mut config = repo.load_config()?;
    config.sync = Some(SyncConfig {
        url: clean_url.clone(),
        token: token.clone(),
    });
    repo.save_config(&config)?;

    let masked = mask_token(&token);

    println!(
        "{} {}",
        "[ok]".green().bold(),
        lang.t(
            "Настройки синхронизации сохранены в .sborka/config.json.",
            "Sync settings saved to .sborka/config.json."
        )
    );
    println!("  {}: {}", lang.t("Сервер", "Server").dimmed(), clean_url.cyan());
    println!("  {}: {}", lang.t("Токен", "Token").dimmed(), masked.dimmed());

    Ok(())
}

pub(crate) fn mask_token(token: &str) -> String {
    let chars: Vec<char> = token.chars().collect();
    if chars.len() <= 6 {
        return "*".repeat(chars.len());
    }
    let prefix: String = chars[..3].iter().collect();
    let suffix: String = chars[chars.len() - 3..].iter().collect();
    format!("{prefix}***{suffix}")
}
