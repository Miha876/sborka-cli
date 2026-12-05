use std::path::Path;
use std::process::Command;

use owo_colors::OwoColorize;

use crate::error::Result;
use crate::i18n::Lang;
use crate::storage::Repository;
use crate::DEFAULT_SERVER_URL;

/// Resolves the projects dashboard URL from `.sborka/config.json` or falls back to the default URL.
pub fn resolve_projects_url(dir: &Path) -> String {
    let base = Repository::open(dir)
        .ok()
        .and_then(|repo| repo.load_config().ok())
        .and_then(|cfg| cfg.sync)
        .map(|sync| sync.url)
        .unwrap_or_else(|| DEFAULT_SERVER_URL.to_string());

    format!("{}/projects", base.trim_end_matches('/'))
}

pub fn run(dir: &Path, lang: Lang) -> Result<()> {
    let url = resolve_projects_url(dir);

    open_in_browser(&url)?;

    println!(
        "{} {} {}",
        "[ok]".green().bold(),
        lang.t("Открываю в браузере:", "Opening in browser:"),
        url.cyan()
    );

    Ok(())
}

#[cfg(target_os = "windows")]
fn open_in_browser(url: &str) -> Result<()> {
    Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn()?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn open_in_browser(url: &str) -> Result<()> {
    Command::new("open").arg(url).spawn()?;
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn open_in_browser(url: &str) -> Result<()> {
    Command::new("xdg-open").arg(url).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn resolve_projects_url_uses_default_outside_repo() {
        let tmp = TempDir::new().expect("tempdir");
        assert_eq!(
            resolve_projects_url(tmp.path()),
            "https://sborka-iota.vercel.app/projects"
        );
    }
}
