use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::error::{Result, SborkaError};
use crate::model::{Commit, CommitStats, FileEntry};
use crate::storage::{sha256_hex, SBORKA_DIR};

/// Response from `GET <server_url>/api/hub/projects/<slug>`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HubProjectResponse {
    pub project: HubProject,
    #[serde(default)]
    pub commits: Vec<HubCommitSummary>,
}

/// Project payload returned by the hub API.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HubProject {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub author: Option<HubAuthor>,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub latest_commit: Option<HubCommitSummary>,
    #[serde(default)]
    pub files: Vec<HubProjectFile>,
}

/// Project author metadata from the hub API.
#[derive(Debug, Clone, Deserialize)]
pub struct HubAuthor {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
}

/// Commit summary returned by the hub API.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HubCommitSummary {
    pub id: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
}

/// Single file entry returned by the hub API.
#[derive(Debug, Clone, Deserialize)]
pub struct HubProjectFile {
    pub path: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct HubErrorBody {
    error: Option<String>,
}

/// Validates a project slug to prevent path manipulation in URLs or filesystem fallbacks.
pub fn validate_slug(raw_slug: &str) -> Result<String> {
    let slug = raw_slug.trim();
    if slug.is_empty()
        || slug == "."
        || slug == ".."
        || slug.contains('/')
        || slug.contains('\\')
        || slug.contains("..")
        || slug.contains('\0')
        || slug.contains('?')
        || slug.contains('#')
    {
        return Err(SborkaError::InvalidSlug(raw_slug.to_string()));
    }
    Ok(slug.to_string())
}

/// Validates that a file path received from the server is strictly relative and cannot
/// escape the target repository directory (protects against `..`, absolute paths,
/// Windows drive prefixes, UNC paths, NUL bytes, and `.sborka/` overwrites).
///
/// Returns `(platform_rel_path, normalized_forward_slash_path)`.
pub fn validate_safe_rel_path(raw_path: &str) -> Result<(PathBuf, String)> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err(SborkaError::UnsafePath(raw_path.to_string()));
    }

    // Reject leading slashes/backslashes immediately (absolute Unix/Windows/UNC paths).
    if trimmed.starts_with('/') || trimmed.starts_with('\\') {
        return Err(SborkaError::UnsafePath(raw_path.to_string()));
    }

    // Reject Windows drive prefixes (e.g. `C:\foo`, `C:/foo`, `C:foo`) on all platforms.
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(SborkaError::UnsafePath(raw_path.to_string()));
    }

    // Split on both `/` and `\` so Windows-style traversal is caught on Unix too.
    let mut rel_path = PathBuf::new();
    let mut normalized_parts = Vec::new();

    for segment in trimmed.split(['/', '\\']) {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(SborkaError::UnsafePath(raw_path.to_string()));
        }
        // Reject any colon in a segment (Windows alternate data streams / drive letters).
        if segment.contains(':') {
            return Err(SborkaError::UnsafePath(raw_path.to_string()));
        }
        rel_path.push(segment);
        normalized_parts.push(segment);
    }

    if normalized_parts.is_empty() {
        return Err(SborkaError::UnsafePath(raw_path.to_string()));
    }

    // Never allow remote files to touch `.sborka/` internal metadata.
    if normalized_parts[0].eq_ignore_ascii_case(SBORKA_DIR) {
        return Err(SborkaError::UnsafePath(raw_path.to_string()));
    }

    // Double-check with std::path::Path components.
    if rel_path.is_absolute()
        || !rel_path
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(SborkaError::UnsafePath(raw_path.to_string()));
    }

    Ok((rel_path, normalized_parts.join("/")))
}

/// Chooses a safe default directory name for `sborka clone <slug>` when `[dir]` is omitted.
/// Uses `project.name` if it is a safe single path segment, otherwise falls back to `slug`.
pub fn resolve_default_clone_dir_name(project_name: &str, slug: &str) -> String {
    let candidate = project_name.trim();
    let is_safe_segment = !candidate.is_empty()
        && candidate != "."
        && candidate != ".."
        && !candidate.eq_ignore_ascii_case(SBORKA_DIR)
        && !candidate.contains(['/', '\\', ':', '\0', '*', '?', '"', '<', '>', '|']);

    if is_safe_segment {
        candidate.to_string()
    } else {
        slug.to_string()
    }
}

/// Fetches a project and its files from `GET <server_url>/api/hub/projects/<slug>`.
pub fn fetch_hub_project(
    server_url: &str,
    token: &str,
    slug: &str,
) -> Result<HubProjectResponse> {
    let clean_slug = validate_slug(slug)?;
    let clean_url = server_url.trim().trim_end_matches('/');
    if !(clean_url.starts_with("http://") || clean_url.starts_with("https://")) {
        return Err(SborkaError::InvalidUrl(server_url.to_string()));
    }

    let endpoint = format!("{clean_url}/api/hub/projects/{clean_slug}");
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(30))
        .build();

    let response = agent
        .get(&endpoint)
        .set("Authorization", &format!("Bearer {}", token.trim()))
        .set("Accept", "application/json")
        .call();

    match response {
        Ok(resp) => {
            let body = resp.into_string()?;
            let parsed: HubProjectResponse = serde_json::from_str(&body)?;
            Ok(parsed)
        }
        Err(ureq::Error::Status(code, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            let detail = extract_error_detail(code, &body);
            if code == 401 {
                Err(SborkaError::AuthFailed(detail))
            } else {
                Err(SborkaError::HttpFailed(detail))
            }
        }
        Err(ureq::Error::Transport(err)) => Err(SborkaError::HttpFailed(err.to_string())),
    }
}

fn extract_error_detail(code: u16, body: &str) -> String {
    if let Ok(parsed) = serde_json::from_str::<HubErrorBody>(body) {
        if let Some(msg) = parsed.error.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
            return format!("HTTP {code} — {msg}");
        }
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        format!("HTTP {code}")
    } else {
        format!("HTTP {code} — {trimmed}")
    }
}

/// Builds a local `Commit` snapshot from a remote hub response and scanned working tree files.
pub fn build_snapshot_commit(
    files: BTreeMap<String, FileEntry>,
    latest_commit: Option<&HubCommitSummary>,
    parent: Option<String>,
    existing_commit_ids: &[String],
    fallback_author: &str,
    fallback_message: &str,
    stats: CommitStats,
) -> Commit {
    let timestamp = latest_commit
        .and_then(|c| c.created_at.as_deref())
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(Utc::now);

    let author = latest_commit
        .and_then(|c| c.author.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_author)
        .to_string();

    let message = latest_commit
        .map(|c| c.message.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_message)
        .to_string();

    let mut hash_input = String::new();
    hash_input.push_str(parent.as_deref().unwrap_or("ROOT"));
    hash_input.push('\n');
    hash_input.push_str(&timestamp.to_rfc3339());
    hash_input.push('\n');
    hash_input.push_str(&author);
    hash_input.push('\n');
    hash_input.push_str(&message);
    hash_input.push('\n');
    for (path, entry) in &files {
        hash_input.push_str(path);
        hash_input.push(':');
        hash_input.push_str(&entry.sha256);
        hash_input.push('\n');
    }

    let full_hash = sha256_hex(hash_input.as_bytes());

    let remote_id = latest_commit
        .map(|c| c.id.trim())
        .filter(|s| !s.is_empty());

    let id = match remote_id {
        Some(rid) if !existing_commit_ids.iter().any(|existing| existing == rid) => {
            rid.to_string()
        }
        _ => {
            let short = full_hash[..7].to_string();
            if existing_commit_ids.iter().any(|existing| existing == &short) {
                full_hash[..10].to_string()
            } else {
                short
            }
        }
    };

    Commit {
        id,
        full_hash,
        parent,
        timestamp,
        author,
        message,
        stats,
        files,
    }
}

/// Removes empty parent directories created by deleted files, stopping at `stop_at`.
pub fn cleanup_empty_parents(mut dir: Option<&Path>, stop_at: &Path) {
    while let Some(current) = dir {
        if current == stop_at {
            break;
        }
        match fs::remove_dir(current) {
            Ok(()) => dir = current.parent(),
            Err(_) => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_safe_rel_path_accepts_normal_paths() {
        let (p1, n1) = validate_safe_rel_path("main.py").expect("simple file");
        assert_eq!(p1, PathBuf::from("main.py"));
        assert_eq!(n1, "main.py");

        let (p2, n2) = validate_safe_rel_path("src/utils/helper.rs").expect("nested file");
        assert_eq!(p2, PathBuf::from("src").join("utils").join("helper.rs"));
        assert_eq!(n2, "src/utils/helper.rs");

        let (p3, n3) = validate_safe_rel_path(".env.example").expect("dotfile");
        assert_eq!(p3, PathBuf::from(".env.example"));
        assert_eq!(n3, ".env.example");
    }

    #[test]
    fn validate_safe_rel_path_rejects_traversal_and_absolute_paths() {
        let unsafe_cases = [
            "",
            "   ",
            "../secret.txt",
            "src/../../escape.txt",
            "..\\windows\\escape.txt",
            "a\\..\\b.txt",
            "/etc/passwd",
            "\\Windows\\System32\\cmd.exe",
            "\\\\server\\share\\file.txt",
            "C:\\Users\\evil.txt",
            "C:/Users/evil.txt",
            "C:relative_drive.txt",
            "foo/./bar.txt",
            "foo//bar.txt",
            ".sborka/config.json",
            ".SBORKA/commits.json",
            "bad\0file.txt",
            "file.txt:ads",
        ];

        for bad in unsafe_cases {
            let err = validate_safe_rel_path(bad)
                .expect_err(&format!("path `{bad}` must be rejected as unsafe"));
            assert!(
                matches!(err, SborkaError::UnsafePath(_)),
                "expected UnsafePath for `{bad}`, got {err:?}"
            );
        }
    }

    #[test]
    fn validate_slug_rejects_invalid_slugs() {
        assert_eq!(validate_slug("cli-alice-habit-tracker").unwrap(), "cli-alice-habit-tracker");
        assert!(validate_slug("").is_err());
        assert!(validate_slug("../other").is_err());
        assert!(validate_slug("a/b").is_err());
        assert!(validate_slug("a\\b").is_err());
        assert!(validate_slug("slug?x=1").is_err());
    }

    #[test]
    fn resolve_default_clone_dir_name_falls_back_to_slug_on_unsafe_name() {
        assert_eq!(
            resolve_default_clone_dir_name("habit-tracker", "cli-alice-habit-tracker"),
            "habit-tracker"
        );
        assert_eq!(
            resolve_default_clone_dir_name("../evil", "cli-alice-habit-tracker"),
            "cli-alice-habit-tracker"
        );
        assert_eq!(
            resolve_default_clone_dir_name("a/b", "cli-alice-habit-tracker"),
            "cli-alice-habit-tracker"
        );
        assert_eq!(
            resolve_default_clone_dir_name("   ", "cli-alice-habit-tracker"),
            "cli-alice-habit-tracker"
        );
    }

    #[test]
    fn extract_error_detail_parses_json_error_field() {
        assert_eq!(
            extract_error_detail(404, r#"{"error":"Project not found"}"#),
            "HTTP 404 — Project not found"
        );
        assert_eq!(extract_error_detail(500, ""), "HTTP 500");
        assert_eq!(
            extract_error_detail(502, "Bad Gateway"),
            "HTTP 502 — Bad Gateway"
        );
    }
}
