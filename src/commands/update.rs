use std::ffi::OsString;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use owo_colors::OwoColorize;
use serde::Deserialize;

use crate::error::{Result, SborkaError};
use crate::i18n::Lang;

pub const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/Miha876/sborka-cli/releases/latest";
pub const USER_AGENT: &str = "sborka-cli";

#[derive(Debug, Clone, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LatestRelease {
    pub tag_name: String,
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
}

/// Parses a semantic version string such as `"0.1.0"`, `"v0.2.0"`, or `"v0.2.0-beta.1"`.
pub fn parse_version(raw: &str) -> Option<(u64, u64, u64)> {
    let cleaned = raw.trim().trim_start_matches(['v', 'V']);
    let core = cleaned.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Returns `true` if `latest` represents a strictly newer version than `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_version(current), parse_version(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// Returns the `.old` backup path next to the given executable path.
pub fn old_binary_path(exe_path: &Path) -> PathBuf {
    let mut os: OsString = exe_path.as_os_str().to_os_string();
    os.push(".old");
    PathBuf::from(os)
}

/// Silently removes a leftover `sborka.exe.old` (or `<current_exe>.old`) next to the running binary.
pub fn cleanup_old_binary() {
    if let Ok(exe_path) = std::env::current_exe() {
        let old_path = old_binary_path(&exe_path);
        if old_path.exists() {
            let _ = fs::remove_file(&old_path);
        }
        let named_old = exe_path.with_file_name("sborka.exe.old");
        if named_old != old_path && named_old.exists() {
            let _ = fs::remove_file(&named_old);
        }
    }
}

/// Fetches latest release metadata from GitHub Releases API.
pub fn fetch_latest_release(timeout_secs: u64) -> Result<LatestRelease> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(timeout_secs))
        .build();

    let response = agent
        .get(GITHUB_LATEST_RELEASE_URL)
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/vnd.github+json")
        .call();

    match response {
        Ok(resp) => resp
            .into_json::<LatestRelease>()
            .map_err(|err| SborkaError::UpdateFailed(err.to_string())),
        Err(ureq::Error::Status(code, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            let detail = if body.trim().is_empty() {
                format!("HTTP {code}")
            } else {
                format!("HTTP {code} — {}", body.trim())
            };
            Err(SborkaError::UpdateFailed(detail))
        }
        Err(ureq::Error::Transport(err)) => Err(SborkaError::UpdateFailed(err.to_string())),
    }
}

fn find_windows_zip_asset(release: &LatestRelease) -> Option<&ReleaseAsset> {
    release
        .assets
        .iter()
        .find(|a| a.name.starts_with("sborka-cli_") && a.name.ends_with("_x64-windows.zip"))
}

fn download_bytes(url: &str, timeout_secs: u64) -> Result<Vec<u8>> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(timeout_secs))
        .build();

    let response = agent.get(url).set("User-Agent", USER_AGENT).call();

    match response {
        Ok(resp) => {
            let mut buf = Vec::new();
            resp.into_reader().read_to_end(&mut buf)?;
            Ok(buf)
        }
        Err(ureq::Error::Status(code, _)) => {
            Err(SborkaError::UpdateFailed(format!("HTTP {code}")))
        }
        Err(ureq::Error::Transport(err)) => Err(SborkaError::UpdateFailed(err.to_string())),
    }
}

fn extract_sborka_exe(zip_bytes: &[u8]) -> Result<Vec<u8>> {
    let cursor = Cursor::new(zip_bytes);
    let mut archive =
        zip::ZipArchive::new(cursor).map_err(|err| SborkaError::UpdateFailed(err.to_string()))?;

    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|err| SborkaError::UpdateFailed(err.to_string()))?;
        if entry.is_dir() {
            continue;
        }
        let file_name = Path::new(entry.name())
            .file_name()
            .and_then(|n| n.to_str());
        if matches!(file_name, Some(name) if name.eq_ignore_ascii_case("sborka.exe")) {
            let mut bytes = Vec::with_capacity(entry.size() as usize);
            entry.read_to_end(&mut bytes)?;
            return Ok(bytes);
        }
    }

    Err(SborkaError::UpdateFailed(
        "sborka.exe not found inside release archive".to_string(),
    ))
}

fn replace_current_executable(new_bytes: &[u8]) -> Result<()> {
    let current_exe = std::env::current_exe()?;
    let old_exe = old_binary_path(&current_exe);

    if old_exe.exists() {
        let _ = fs::remove_file(&old_exe);
    }

    fs::rename(&current_exe, &old_exe)?;

    if let Err(err) = fs::write(&current_exe, new_bytes) {
        let _ = fs::rename(&old_exe, &current_exe);
        return Err(SborkaError::Io(err));
    }

    Ok(())
}

pub fn run(check_only: bool, lang: Lang) -> Result<()> {
    let current = env!("CARGO_PKG_VERSION");

    println!(
        "{} {}",
        "[info]".cyan().bold(),
        lang.t(
            "Проверяю наличие обновлений на GitHub...",
            "Checking GitHub for updates..."
        )
    );

    let release = fetch_latest_release(15)?;
    let latest_tag = release.tag_name.trim();

    if !is_newer_version(current, latest_tag) {
        println!(
            "{} {}",
            "[ok]".green().bold(),
            match lang {
                Lang::Ru => format!(
                    "Установлена актуальная версия {} (последний релиз: {}).",
                    format!("v{current}").cyan().bold(),
                    latest_tag.dimmed()
                ),
                Lang::En => format!(
                    "You are already on the latest version {} (latest release: {}).",
                    format!("v{current}").cyan().bold(),
                    latest_tag.dimmed()
                ),
            }
        );
        return Ok(());
    }

    println!(
        "{} {}",
        "!".yellow().bold(),
        match lang {
            Lang::Ru => format!(
                "Доступна новая версия: {} → {}",
                format!("v{current}").dimmed(),
                latest_tag.green().bold()
            ),
            Lang::En => format!(
                "A new version is available: {} → {}",
                format!("v{current}").dimmed(),
                latest_tag.green().bold()
            ),
        }
    );

    if check_only {
        println!(
            "  {}",
            lang.t(
                "Запусти `sborka update`, чтобы установить обновление.",
                "Run `sborka update` to install the update."
            )
            .dimmed()
        );
        return Ok(());
    }

    let asset = find_windows_zip_asset(&release).ok_or_else(|| {
        SborkaError::UpdateFailed(format!(
            "Windows release asset (sborka-cli_*_x64-windows.zip) not found in {latest_tag}"
        ))
    })?;

    println!(
        "{} {} {}",
        "↓".cyan().bold(),
        lang.t("Скачиваю", "Downloading"),
        asset.name.cyan()
    );

    let zip_bytes = download_bytes(&asset.browser_download_url, 60)?;
    let exe_bytes = extract_sborka_exe(&zip_bytes)?;
    replace_current_executable(&exe_bytes)?;

    println!(
        "{} {}",
        "[ok]".green().bold(),
        match lang {
            Lang::Ru => format!(
                "sborka успешно обновлён до версии {}!",
                latest_tag.green().bold()
            ),
            Lang::En => format!(
                "sborka successfully updated to {}!",
                latest_tag.green().bold()
            ),
        }
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_version_handles_prefixed_and_plain_semver() {
        assert_eq!(parse_version("0.1.0"), Some((0, 1, 0)));
        assert_eq!(parse_version("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_version("V1.23.4"), Some((1, 23, 4)));
        assert_eq!(parse_version("v0.2.0-rc.1"), Some((0, 2, 0)));
        assert_eq!(parse_version("0.2.0+build123"), Some((0, 2, 0)));
        assert_eq!(parse_version("invalid"), None);
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
    }

    #[test]
    fn is_newer_version_compares_semver_tuples() {
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(is_newer_version("0.9.9", "v1.0.0"));
        assert!(is_newer_version("0.2.0", "v0.10.0"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
        assert!(!is_newer_version("0.2.0", "not-a-version"));
    }

    #[test]
    fn old_binary_path_appends_dot_old() {
        let exe = PathBuf::from("C:\\sborka\\bin\\sborka.exe");
        assert_eq!(
            old_binary_path(&exe),
            PathBuf::from("C:\\sborka\\bin\\sborka.exe.old")
        );
    }
}
