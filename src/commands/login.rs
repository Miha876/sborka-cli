use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use owo_colors::OwoColorize;
use sha2::{Digest, Sha256};

use crate::error::{Result, SborkaError};
use crate::i18n::Lang;
use crate::model::{GlobalAuth, SyncConfig};
use crate::storage::{bytes_to_hex, save_global_auth, Repository};

const BROWSER_AUTH_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CallbackData {
    pub token: String,
    pub user: Option<String>,
    pub state: String,
}

pub fn run(dir: &Path, token: Option<String>, url: String, lang: Lang) -> Result<()> {
    let clean_url = url.trim().trim_end_matches('/').to_string();
    if !(clean_url.starts_with("http://") || clean_url.starts_with("https://")) {
        return Err(SborkaError::InvalidUrl(url));
    }

    match token {
        Some(raw_token) => login_with_token(dir, raw_token, clean_url, lang),
        None => login_via_browser(dir, clean_url, lang),
    }
}

fn login_with_token(dir: &Path, raw_token: String, clean_url: String, lang: Lang) -> Result<()> {
    let token = raw_token.trim().to_string();
    if token.is_empty() {
        return Err(SborkaError::EmptyToken);
    }

    let saved_local = save_credentials(dir, &clean_url, &token, None)?;
    let masked = mask_token(&token);

    let msg = if saved_local {
        lang.t(
            "Настройки синхронизации сохранены (глобально и в .sborka/config.json).",
            "Sync settings saved (globally and to .sborka/config.json).",
        )
    } else {
        lang.t(
            "Настройки синхронизации сохранены глобально (~/.sborka/auth.json).",
            "Sync settings saved globally (~/.sborka/auth.json).",
        )
    };

    println!("{} {}", "[ok]".green().bold(), msg);
    println!("  {}: {}", lang.t("Сервер", "Server").dimmed(), clean_url.cyan());
    println!("  {}: {}", lang.t("Токен", "Token").dimmed(), masked.dimmed());

    Ok(())
}

fn login_via_browser(dir: &Path, clean_url: String, lang: Lang) -> Result<()> {
    let state = generate_state();
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let auth_url = format!(
        "{clean_url}/cli-auth?callback=http://127.0.0.1:{port}/callback&state={state}"
    );

    println!(
        "{} {}",
        "[info]".cyan().bold(),
        lang.t(
            "Открываю страницу входа в браузере...",
            "Opening login page in browser..."
        )
    );
    println!(
        "{} {} {}",
        "[info]".cyan().bold(),
        lang.t(
            "Если браузер не открылся, открой ссылку вручную:",
            "If the browser did not open, visit this link manually:"
        ),
        auth_url.cyan()
    );

    if let Err(err) = open_in_browser(&auth_url) {
        println!(
            "{} {}: {err}",
            "[warn]".yellow().bold(),
            lang.t(
                "Не удалось автоматически открыть браузер",
                "Could not open browser automatically"
            )
        );
    }

    println!(
        "{} {}",
        "[info]".cyan().bold(),
        lang.t(
            "Ожидаю подтверждение входа (таймаут 3 мин)...",
            "Waiting for login confirmation (3 min timeout)..."
        )
    );

    let callback = wait_for_callback(&listener, &state, BROWSER_AUTH_TIMEOUT, lang)?;
    save_credentials(dir, &clean_url, &callback.token, callback.user.clone())?;

    match callback.user {
        Some(user) => {
            println!(
                "{} {} {}",
                "[ok]".green().bold(),
                lang.t("Вход выполнен как", "Logged in as"),
                user.bold()
            );
        }
        None => {
            println!(
                "{} {}",
                "[ok]".green().bold(),
                lang.t("Вход выполнен.", "Logged in.")
            );
        }
    }
    println!("  {}: {}", lang.t("Сервер", "Server").dimmed(), clean_url.cyan());

    Ok(())
}

/// Saves credentials globally (`~/.sborka/auth.json`) and, if inside a `.sborka` repo,
/// also updates `.sborka/config.json`. Returns `true` if a local repo config was updated.
fn save_credentials(
    dir: &Path,
    url: &str,
    token: &str,
    username: Option<String>,
) -> Result<bool> {
    let global = GlobalAuth {
        url: url.to_string(),
        token: token.to_string(),
        username,
    };
    save_global_auth(&global)?;

    if let Ok(repo) = Repository::open(dir) {
        let mut config = repo.load_config()?;
        config.sync = Some(SyncConfig {
            url: url.to_string(),
            token: token.to_string(),
        });
        repo.save_config(&config)?;
        return Ok(true);
    }

    Ok(false)
}

/// Generates a 32-character lowercase hex state token using OS-seeded hashers, timestamp, and PID.
pub(crate) fn generate_state() -> String {
    let mut hasher = Sha256::new();

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    hasher.update(nanos.to_le_bytes());
    hasher.update(std::process::id().to_le_bytes());

    for i in 0u64..4 {
        let rs = RandomState::new();
        let mut h = rs.build_hasher();
        h.write_u64(i);
        hasher.update(h.finish().to_le_bytes());
    }

    let digest = hasher.finalize();
    bytes_to_hex(&digest[..16])
}

/// Waits on `listener` for a single `GET /callback?...` request until `timeout` expires.
pub(crate) fn wait_for_callback(
    listener: &TcpListener,
    expected_state: &str,
    timeout: Duration,
    lang: Lang,
) -> Result<CallbackData> {
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + timeout;

    loop {
        match listener.accept() {
            Ok((mut stream, _addr)) => {
                if let Some(result) = handle_connection(&mut stream, expected_state, lang)? {
                    return result;
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() >= deadline {
                    return Err(SborkaError::AuthFailed(
                        lang.t(
                            "истекло время ожидания ответа от браузера (3 минуты).",
                            "timed out waiting for browser callback (3 minutes).",
                        )
                        .to_string(),
                    ));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(err) => return Err(SborkaError::Io(err)),
        }
    }
}

/// Handles a single incoming HTTP connection.
/// Returns `Ok(None)` if the request was for a different path (e.g. `/favicon.ico`) so the loop continues.
fn handle_connection(
    stream: &mut TcpStream,
    expected_state: &str,
    lang: Lang,
) -> Result<Option<Result<CallbackData>>> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;

    let mut request_line = String::new();
    {
        let mut reader = BufReader::new(&*stream);
        if reader.read_line(&mut request_line).is_err() || request_line.trim().is_empty() {
            return Ok(None);
        }
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");

    if method != "GET" {
        let _ = send_http_response(stream, "405 Method Not Allowed", "text/plain; charset=utf-8", "Method Not Allowed");
        return Ok(None);
    }

    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (target, ""),
    };

    if path != "/callback" {
        let _ = send_http_response(stream, "404 Not Found", "text/plain; charset=utf-8", "Not Found");
        return Ok(None);
    }

    match parse_callback_query(query, expected_state) {
        Ok(data) => {
            let html = success_html(lang);
            let _ = send_http_response(stream, "200 OK", "text/html; charset=utf-8", &html);
            Ok(Some(Ok(data)))
        }
        Err(err) => {
            let html = error_html(lang);
            let _ = send_http_response(stream, "400 Bad Request", "text/html; charset=utf-8", &html);
            Ok(Some(Err(err)))
        }
    }
}

fn send_http_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    let response = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         \r\n\
         {body}",
        body.len()
    );
    stream.write_all(response.as_bytes())?;
    stream.flush()
}

fn success_html(lang: Lang) -> String {
    let title = lang.t("Вход выполнен — SBORKA CLI", "Logged in — SBORKA CLI");
    let heading = lang.t(
        "Вход выполнен, эту вкладку можно закрыть",
        "Login successful, you can close this tab",
    );
    let subtitle = lang.t(
        "Вернись в терминал, чтобы продолжить работу с sborka-cli.",
        "Return to your terminal to continue using sborka-cli.",
    );
    format!(
        "<!DOCTYPE html>\
         <html lang=\"{}\">\
         <head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>body{{font-family:system-ui,-apple-system,sans-serif;display:flex;align-items:center;justify-content:center;min-height:100vh;margin:0;background:#0f172a;color:#f8fafc;}}\
         .card{{background:#1e293b;padding:2rem 2.5rem;border-radius:12px;text-align:center;max-width:440px;box-shadow:0 10px 30px rgba(0,0,0,0.35);}}\
         h1{{font-size:1.25rem;margin:0 0 0.75rem;color:#4ade80;}}p{{margin:0;color:#cbd5e1;font-size:0.95rem;}}</style>\
         </head><body><div class=\"card\"><h1>{heading}</h1><p>{subtitle}</p></div></body></html>",
        lang.t("ru", "en")
    )
}

fn error_html(lang: Lang) -> String {
    let title = lang.t("Ошибка входа — SBORKA CLI", "Login failed — SBORKA CLI");
    let heading = lang.t(
        "Не удалось завершить вход",
        "Could not complete login",
    );
    let subtitle = lang.t(
        "Параметры авторизации некорректны или не совпадает state. Попробуй запустить `sborka login` ещё раз.",
        "Authorization parameters are invalid or state mismatch occurred. Please run `sborka login` again.",
    );
    format!(
        "<!DOCTYPE html>\
         <html lang=\"{}\">\
         <head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>body{{font-family:system-ui,-apple-system,sans-serif;display:flex;align-items:center;justify-content:center;min-height:100vh;margin:0;background:#0f172a;color:#f8fafc;}}\
         .card{{background:#1e293b;padding:2rem 2.5rem;border-radius:12px;text-align:center;max-width:440px;box-shadow:0 10px 30px rgba(0,0,0,0.35);}}\
         h1{{font-size:1.25rem;margin:0 0 0.75rem;color:#f87171;}}p{{margin:0;color:#cbd5e1;font-size:0.95rem;}}</style>\
         </head><body><div class=\"card\"><h1>{heading}</h1><p>{subtitle}</p></div></body></html>",
        lang.t("ru", "en")
    )
}

/// Parses `/callback` query string (`token=...&user=...&state=...`) and validates `state` and `token`.
pub(crate) fn parse_callback_query(query: &str, expected_state: &str) -> Result<CallbackData> {
    let mut token: Option<String> = None;
    let mut user: Option<String> = None;
    let mut state: Option<String> = None;

    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (raw_key, raw_val) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        let key = percent_decode(raw_key);
        let val = percent_decode(raw_val);
        match key.as_str() {
            "token" => token = Some(val),
            "user" => user = Some(val),
            "state" => state = Some(val),
            _ => {}
        }
    }

    let received_state = state.unwrap_or_default();
    if received_state.is_empty() || received_state != expected_state {
        return Err(SborkaError::AuthFailed(
            "несовпадение параметра state (возможна подмена запроса)".to_string(),
        ));
    }

    let clean_token = token.unwrap_or_default().trim().to_string();
    if clean_token.is_empty() {
        return Err(SborkaError::AuthFailed(
            "токен отсутствует в ответе браузера".to_string(),
        ));
    }

    let clean_user = user
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty());

    Ok(CallbackData {
        token: clean_token,
        user: clean_user,
        state: received_state,
    })
}

/// Decodes URL percent-encoding (`%XX` and `+` -> space).
pub(crate) fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;

    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }

    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn open_in_browser(url: &str) -> std::io::Result<()> {
    Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn()?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn open_in_browser(url: &str) -> std::io::Result<()> {
    Command::new("open").arg(url).spawn()?;
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn open_in_browser(url: &str) -> std::io::Result<()> {
    Command::new("xdg-open").arg(url).spawn()?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn generate_state_is_32_hex_chars_and_unique() {
        let s1 = generate_state();
        let s2 = generate_state();
        assert!(s1.len() >= 16);
        assert_eq!(s1.len(), 32);
        assert!(s1.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(s1, s2);
    }

    #[test]
    fn parse_callback_query_accepts_valid_params_and_decodes_utf8() {
        let query = "token=sbk_abc123&user=%D0%90%D0%BB%D0%B8%D1%81%D0%B0+Dev&state=deadbeef01234567";
        let data = parse_callback_query(query, "deadbeef01234567")
            .expect("valid callback query should parse");

        assert_eq!(data.token, "sbk_abc123");
        assert_eq!(data.user.as_deref(), Some("Алиса Dev"));
        assert_eq!(data.state, "deadbeef01234567");
    }

    #[test]
    fn parse_callback_query_rejects_mismatched_state() {
        let query = "token=sbk_abc123&user=alice&state=wrongstate";
        let err = parse_callback_query(query, "expectedstate")
            .expect_err("mismatched state must be rejected");
        assert!(matches!(err, SborkaError::AuthFailed(_)));
    }

    #[test]
    fn parse_callback_query_rejects_missing_state() {
        let query = "token=sbk_abc123&user=alice";
        let err = parse_callback_query(query, "expectedstate")
            .expect_err("missing state must be rejected");
        assert!(matches!(err, SborkaError::AuthFailed(_)));
    }

    #[test]
    fn parse_callback_query_rejects_empty_token() {
        let query = "token=%20%20&user=alice&state=okstate";
        let err = parse_callback_query(query, "okstate")
            .expect_err("empty token must be rejected");
        assert!(matches!(err, SborkaError::AuthFailed(_)));
    }

    #[test]
    fn wait_for_callback_skips_favicon_and_accepts_valid_callback() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();
        let state = "0123456789abcdef0123456789abcdef";

        let handle = std::thread::spawn(move || {
            // 1. Simulate browser requesting /favicon.ico first
            let mut s1 = TcpStream::connect(("127.0.0.1", port)).unwrap();
            s1.write_all(b"GET /favicon.ico HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
                .unwrap();
            let mut resp1 = String::new();
            let _ = s1.read_to_string(&mut resp1);
            assert!(resp1.starts_with("HTTP/1.1 404"));

            // 2. Simulate actual callback redirect
            let mut s2 = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let req = format!(
                "GET /callback?token=sbk_browser_tok&user=miha&state={state} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"
            );
            s2.write_all(req.as_bytes()).unwrap();
            let mut resp2 = String::new();
            let _ = s2.read_to_string(&mut resp2);
            assert!(resp2.starts_with("HTTP/1.1 200 OK"));
            assert!(resp2.contains("Вход выполнен, эту вкладку можно закрыть"));
        });

        let data = wait_for_callback(&listener, state, Duration::from_secs(5), Lang::Ru)
            .expect("callback should succeed");
        handle.join().unwrap();

        assert_eq!(data.token, "sbk_browser_tok");
        assert_eq!(data.user.as_deref(), Some("miha"));
        assert_eq!(data.state, state);
    }

    #[test]
    fn wait_for_callback_rejects_bad_state_over_http() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().unwrap().port();

        let handle = std::thread::spawn(move || {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(
                b"GET /callback?token=sbk_tok&user=miha&state=bad HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
            )
            .unwrap();
            let mut resp = String::new();
            let _ = s.read_to_string(&mut resp);
            assert!(resp.starts_with("HTTP/1.1 400 Bad Request"));
        });

        let err = wait_for_callback(&listener, "expected_state", Duration::from_secs(5), Lang::Ru)
            .expect_err("bad state should fail");
        handle.join().unwrap();

        assert!(matches!(err, SborkaError::AuthFailed(_)));
    }
}
