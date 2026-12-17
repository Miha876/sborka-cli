use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output};
use std::thread;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine as _;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

fn sborka_bin() -> &'static str {
    env!("CARGO_BIN_EXE_sborka")
}

fn run_sborka_with_home(dir: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(sborka_bin())
        .current_dir(dir)
        .env("USERPROFILE", home)
        .env("HOME", home)
        .args(args)
        .output()
        .expect("failed to execute sborka binary")
}

fn run_sborka(dir: &Path, args: &[&str]) -> Output {
    let isolated_home = TempDir::new().expect("temp home");
    run_sborka_with_home(dir, isolated_home.path(), args)
}

fn stdout_str(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr_str(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn full_vcs_lifecycle_init_status_commit_diff_restore_log_push_dry_run() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path();

    // 1. init
    let out = run_sborka(root, &["init", "demo-app", "--author", "Алиса"]);
    assert!(out.status.success(), "init failed: {}", stderr_str(&out));
    assert!(root.join(".sborka/objects").is_dir());
    assert!(root.join(".sborka/config.json").is_file());
    assert!(root.join(".sborka/commits.json").is_file());
    assert!(root.join(".sborkaignore").is_file());

    // Create initial project files + ignored files
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
    fs::create_dir_all(root.join("target/debug")).unwrap();
    fs::write(root.join("src/main.rs"), "fn main() {\n    println!(\"v1\");\n}\n").unwrap();
    fs::write(root.join("README.txt"), "Привет, СБОРКА!\n").unwrap();
    fs::write(root.join("node_modules/pkg/index.js"), "ignored").unwrap();
    fs::write(root.join("target/debug/app.bin"), "ignored").unwrap();
    fs::write(root.join("debug.log"), "ignored by .sborkaignore").unwrap();

    // 2. status (should list added files, and ignore node_modules/target/*.log)
    let out = run_sborka(root, &["status"]);
    assert!(out.status.success(), "status failed: {}", stderr_str(&out));
    let s = stdout_str(&out);
    assert!(s.contains("src/main.rs"), "stdout: {s}");
    assert!(s.contains("README.txt"), "stdout: {s}");
    assert!(!s.contains("node_modules"), "node_modules should be ignored: {s}");
    assert!(!s.contains("target/debug"), "target should be ignored: {s}");
    assert!(!s.contains("debug.log"), "*.log should be ignored: {s}");

    // 3. first commit
    let out = run_sborka(root, &["commit", "-m", "Первый коммит"]);
    assert!(out.status.success(), "commit 1 failed: {}", stderr_str(&out));

    // Read commit 1 hash from commits.json
    let commits_json: Value =
        serde_json::from_str(&fs::read_to_string(root.join(".sborka/commits.json")).unwrap())
            .unwrap();
    let commits_arr = commits_json.as_array().unwrap();
    assert_eq!(commits_arr.len(), 1);
    let commit1_id = commits_arr[0]["id"].as_str().unwrap().to_string();
    assert_eq!(commit1_id.len(), 7);
    assert_eq!(commits_arr[0]["author"].as_str().unwrap(), "Алиса");

    // status should now be clean
    let out = run_sborka(root, &["status"]);
    assert!(out.status.success());
    assert!(stdout_str(&out).contains("Рабочая папка чиста"));

    // 4. modify, add, delete files
    fs::write(
        root.join("src/main.rs"),
        "fn main() {\n    println!(\"v2\");\n    println!(\"more\");\n}\n",
    )
    .unwrap();
    fs::write(root.join("notes.txt"), "Заметки\n").unwrap();
    fs::remove_file(root.join("README.txt")).unwrap();

    // 5. diff (working tree)
    let out = run_sborka(root, &["diff"]);
    assert!(out.status.success(), "diff failed: {}", stderr_str(&out));
    let diff_out = stdout_str(&out);
    assert!(diff_out.contains("src/main.rs"), "diff: {diff_out}");
    assert!(diff_out.contains("notes.txt"), "diff: {diff_out}");
    assert!(diff_out.contains("README.txt"), "diff: {diff_out}");
    assert!(diff_out.contains("v1"), "diff should contain old line: {diff_out}");
    assert!(diff_out.contains("v2"), "diff should contain new line: {diff_out}");

    // 6. second commit
    let out = run_sborka(root, &["commit", "-m", "Обновил main и добавил заметки"]);
    assert!(out.status.success(), "commit 2 failed: {}", stderr_str(&out));

    let commits_json: Value =
        serde_json::from_str(&fs::read_to_string(root.join(".sborka/commits.json")).unwrap())
            .unwrap();
    let commits_arr = commits_json.as_array().unwrap();
    assert_eq!(commits_arr.len(), 2);
    let commit2_id = commits_arr[1]["id"].as_str().unwrap().to_string();
    assert_eq!(
        commits_arr[1]["parent"].as_str().unwrap(),
        commit1_id.as_str()
    );

    // diff by commit hash and between two commits
    let out = run_sborka(root, &["diff", &commit2_id]);
    assert!(out.status.success());
    assert!(stdout_str(&out).contains("v2"));

    let out = run_sborka(root, &["diff", &commit1_id, &commit2_id]);
    assert!(out.status.success());
    assert!(stdout_str(&out).contains("notes.txt"));

    // 7. restore protection when working tree has unsaved changes
    fs::write(root.join("unsaved.txt"), "не сохранено").unwrap();
    let out = run_sborka(root, &["restore", &commit1_id]);
    assert!(
        !out.status.success(),
        "restore should refuse when unsaved changes exist without --force"
    );
    assert!(root.join("unsaved.txt").exists());

    // restore with --force
    let out = run_sborka(root, &["restore", &commit1_id, "--force"]);
    assert!(
        out.status.success(),
        "restore --force failed: {}",
        stderr_str(&out)
    );
    assert_eq!(
        fs::read_to_string(root.join("src/main.rs")).unwrap(),
        "fn main() {\n    println!(\"v1\");\n}\n"
    );
    assert!(root.join("README.txt").exists());
    assert!(!root.join("notes.txt").exists());
    assert!(!root.join("unsaved.txt").exists());
    // Ignored files must still be intact!
    assert!(root.join("node_modules/pkg/index.js").exists());
    assert!(root.join("debug.log").exists());

    // 8. log with --limit
    let out = run_sborka(root, &["log", "--limit", "1"]);
    assert!(out.status.success());
    let log_out = stdout_str(&out);
    assert!(log_out.contains(&commit2_id), "log: {log_out}");
    assert!(!log_out.contains(&commit1_id), "limit 1 should hide commit1: {log_out}");

    // 9. login + push --dry-run
    let out = run_sborka(
        root,
        &[
            "login",
            "--token",
            "secret_token_12345",
            "--url",
            "https://hub.sborka.school/",
        ],
    );
    assert!(out.status.success(), "login failed: {}", stderr_str(&out));

    let out = run_sborka(root, &["push", "--dry-run"]);
    assert!(
        out.status.success(),
        "push --dry-run failed: {}",
        stderr_str(&out)
    );
    let push_out = stdout_str(&out);
    assert!(
        push_out.contains("https://hub.sborka.school/api/hub/push"),
        "push output: {push_out}"
    );
    // Extract JSON portion (starts at first '{')
    let json_start = push_out.find('{').expect("expected JSON in push --dry-run output");
    let payload: Value =
        serde_json::from_str(&push_out[json_start..]).expect("valid JSON payload");
    assert_eq!(payload["project"].as_str().unwrap(), "demo-app");
    assert_eq!(payload["commit"]["id"].as_str().unwrap(), commit2_id);
    assert!(payload["objects"].as_object().unwrap().len() >= 2);
}

#[test]
fn deduplication_and_english_language_flag() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path();

    let out = run_sborka(root, &["--lang", "en", "init", "en-project"]);
    assert!(out.status.success());
    assert!(stdout_str(&out).contains("initialized"));

    // Two files with identical content should produce a single object in `.sborka/objects/`
    fs::write(root.join("a.txt"), "identical content\n").unwrap();
    fs::write(root.join("b.txt"), "identical content\n").unwrap();

    let out = run_sborka(root, &["commit", "-m", "Add duplicates", "--lang", "en"]);
    assert!(out.status.success());
    assert!(stdout_str(&out).contains("Commit"));

    // Count files inside `.sborka/objects` (should be 2: one for .sborkaignore, one for shared a.txt/b.txt)
    let object_count = fs::read_dir(root.join(".sborka/objects"))
        .unwrap()
        .count();
    assert_eq!(
        object_count, 2,
        "identical files must be deduplicated into one SHA-256 object"
    );

    let out = run_sborka(root, &["status", "--lang", "en"]);
    assert!(out.status.success());
    assert!(stdout_str(&out).contains("Working directory is clean"));
}

#[test]
fn friendly_errors_for_common_mistakes() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path();

    // Status outside repo
    let out = run_sborka(root, &["status"]);
    assert!(!out.status.success());
    assert!(stderr_str(&out).contains("sborka init"));

    // Init, then push without login
    assert!(run_sborka(root, &["init"]).status.success());
    let out = run_sborka(root, &["push", "--dry-run", "--lang", "en"]);
    assert!(!out.status.success());
    assert!(stderr_str(&out).contains("sborka login"));

    // Empty commit message
    fs::write(root.join("x.txt"), "hello").unwrap();
    let out = run_sborka(root, &["commit", "-m", "   "]);
    assert!(!out.status.success());
    assert!(stderr_str(&out).contains("пустым"));
}

#[test]
fn login_without_url_uses_default_sborka_url() {
    let tmp = TempDir::new().expect("tempdir");
    let root = tmp.path();

    assert!(run_sborka(root, &["init", "default-url-app"]).status.success());

    let out = run_sborka(root, &["login", "--token", "sbk_student_token"]);
    assert!(
        out.status.success(),
        "login without --url failed: {}",
        stderr_str(&out)
    );

    let cfg: Value =
        serde_json::from_str(&fs::read_to_string(root.join(".sborka/config.json")).unwrap())
            .unwrap();
    assert_eq!(
        cfg["sync"]["url"].as_str().unwrap(),
        "https://sborka-iota.vercel.app"
    );
    assert_eq!(cfg["sync"]["token"].as_str().unwrap(), "sbk_student_token");
}

#[test]
fn global_auth_is_reused_across_projects_without_local_sync() {
    let home = TempDir::new().expect("temp home");
    let outside = TempDir::new().expect("outside dir");
    let project = TempDir::new().expect("project dir");

    // Login outside any .sborka repo — should save globally to ~/.sborka/auth.json
    let out = run_sborka_with_home(
        outside.path(),
        home.path(),
        &[
            "login",
            "--token",
            "sbk_global_shared_token",
            "--url",
            "https://hub.sborka.school",
        ],
    );
    assert!(
        out.status.success(),
        "global login outside repo failed: {}",
        stderr_str(&out)
    );
    assert!(home.path().join(".sborka/auth.json").is_file());

    // Initialize a separate project and commit without running login inside it
    assert!(
        run_sborka_with_home(project.path(), home.path(), &["init", "second-app"])
            .status
            .success()
    );
    fs::write(project.path().join("hello.txt"), "hello world\n").unwrap();
    assert!(
        run_sborka_with_home(project.path(), home.path(), &["commit", "-m", "Init"])
            .status
            .success()
    );

    // push --dry-run should automatically pick up global ~/.sborka/auth.json
    let out = run_sborka_with_home(project.path(), home.path(), &["push", "--dry-run"]);
    assert!(
        out.status.success(),
        "push --dry-run using global auth failed: {}",
        stderr_str(&out)
    );
    let push_out = stdout_str(&out);
    assert!(
        push_out.contains("https://hub.sborka.school/api/hub/push"),
        "expected global server URL in push output: {push_out}"
    );
}

type CapturedRequest = (String, Option<String>);

/// Spawns a tiny single-threaded HTTP mock server that serves a fixed sequence of
/// `(status_line, json_body)` responses and returns `(base_url, handle)` where `handle`
/// resolves to the captured `(request_line, auth_header)` pairs.
fn spawn_mock_hub(
    responses: Vec<(&'static str, String)>,
) -> (String, thread::JoinHandle<Vec<CapturedRequest>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock hub");
    let port = listener.local_addr().unwrap().port();
    let base_url = format!("http://127.0.0.1:{port}");

    let handle = thread::spawn(move || {
        let mut captured = Vec::new();
        for (status, body) in responses {
            let (mut stream, _) = listener.accept().expect("accept client");
            let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));

            let mut request_line = String::new();
            reader.read_line(&mut request_line).expect("read request line");

            let mut auth_header = None;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).expect("read header");
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    break;
                }
                if let Some((k, v)) = trimmed.split_once(':') {
                    if k.eq_ignore_ascii_case("authorization") {
                        auth_header = Some(v.trim().to_string());
                    }
                }
            }

            captured.push((request_line.trim().to_string(), auth_header));

            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(resp.as_bytes()).expect("write response");
            stream.flush().expect("flush response");
        }
        captured
    });

    (base_url, handle)
}

#[test]
fn clone_downloads_project_and_status_is_clean() {
    let home = TempDir::new().expect("temp home");
    let work = TempDir::new().expect("work dir");

    let payload = json!({
        "project": {
            "slug": "cli-alice-habit-tracker",
            "name": "habit-tracker",
            "description": "Track daily habits",
            "author": { "id": "u1", "name": "Alice", "username": "alice" },
            "updatedAt": "2026-12-05T18:30:00.000Z",
            "latestCommit": {
                "id": "a1b2c3d",
                "message": "Initial version",
                "createdAt": "2026-12-05T18:30:00.000Z",
                "author": "alice"
            },
            "files": [
                { "path": "main.py", "content": "print('hello')\n", "sha256": "ignored", "size": 15 },
                { "path": "src/util.py", "content": "def add(a, b):\n    return a + b\n", "sha256": "ignored", "size": 30 }
            ]
        },
        "commits": [
            { "id": "a1b2c3d", "message": "Initial version", "createdAt": "2026-12-05T18:30:00.000Z", "author": "alice" }
        ]
    })
    .to_string();

    let (base_url, server) = spawn_mock_hub(vec![("200 OK", payload)]);

    // Save global auth first.
    let login_out = run_sborka_with_home(
        work.path(),
        home.path(),
        &["login", "--token", "sbk_clone_tok", "--url", &base_url],
    );
    assert!(login_out.status.success(), "login failed: {}", stderr_str(&login_out));

    // Clone project into default directory (`./habit-tracker`).
    let clone_out = run_sborka_with_home(
        work.path(),
        home.path(),
        &["clone", "cli-alice-habit-tracker", "--lang", "en"],
    );
    assert!(
        clone_out.status.success(),
        "clone failed: stdout={} stderr={}",
        stdout_str(&clone_out),
        stderr_str(&clone_out)
    );
    assert!(stdout_str(&clone_out).contains("[ok]"));

    let requests = server.join().expect("server thread");
    assert_eq!(requests.len(), 1);
    assert!(
        requests[0]
            .0
            .starts_with("GET /api/hub/projects/cli-alice-habit-tracker "),
        "unexpected request: {}",
        requests[0].0
    );
    assert_eq!(requests[0].1.as_deref(), Some("Bearer sbk_clone_tok"));

    let cloned_dir = work.path().join("habit-tracker");
    assert_eq!(
        fs::read_to_string(cloned_dir.join("main.py")).unwrap(),
        "print('hello')\n"
    );
    assert_eq!(
        fs::read_to_string(cloned_dir.join("src/util.py")).unwrap(),
        "def add(a, b):\n    return a + b\n"
    );

    let cfg: Value = serde_json::from_str(
        &fs::read_to_string(cloned_dir.join(".sborka/config.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(cfg["project_name"].as_str().unwrap(), "habit-tracker");
    assert_eq!(
        cfg["remote_slug"].as_str().unwrap(),
        "cli-alice-habit-tracker"
    );
    assert_eq!(cfg["sync"]["token"].as_str().unwrap(), "sbk_clone_tok");

    let commits: Value = serde_json::from_str(
        &fs::read_to_string(cloned_dir.join(".sborka/commits.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(commits.as_array().unwrap().len(), 1);
    assert_eq!(commits[0]["id"].as_str().unwrap(), "a1b2c3d");

    // Immediately after clone, `sborka status` must report a clean working tree.
    let status_out = run_sborka_with_home(&cloned_dir, home.path(), &["status", "--lang", "en"]);
    assert!(
        status_out.status.success(),
        "status failed: {}",
        stderr_str(&status_out)
    );
    assert!(
        stdout_str(&status_out).contains("Working directory is clean"),
        "expected clean status after clone, got: {}",
        stdout_str(&status_out)
    );
}

#[test]
fn clone_rejects_missing_auth_and_non_empty_dir() {
    let home = TempDir::new().expect("temp home");
    let work = TempDir::new().expect("work dir");

    // 1. Missing auth -> friendly hint with `sborka login`
    let out = run_sborka_with_home(work.path(), home.path(), &["clone", "some-slug", "--lang", "en"]);
    assert!(!out.status.success());
    assert!(
        stderr_str(&out).contains("sborka login"),
        "expected sborka login hint, got: {}",
        stderr_str(&out)
    );

    // 2. Non-empty target directory -> error, existing file untouched
    let payload = json!({
        "project": {
            "slug": "cli-demo",
            "name": "demo",
            "files": [{ "path": "a.txt", "content": "new" }]
        },
        "commits": []
    })
    .to_string();
    let (base_url, server) = spawn_mock_hub(vec![("200 OK", payload)]);

    assert!(
        run_sborka_with_home(
            work.path(),
            home.path(),
            &["login", "--token", "sbk_tok", "--url", &base_url]
        )
        .status
        .success()
    );

    let existing_dir = work.path().join("existing");
    fs::create_dir_all(&existing_dir).unwrap();
    fs::write(existing_dir.join("keep.txt"), "do not overwrite").unwrap();

    let out = run_sborka_with_home(
        work.path(),
        home.path(),
        &["clone", "cli-demo", "existing", "--lang", "en"],
    );
    assert!(!out.status.success(), "clone into non-empty dir must fail");
    assert_eq!(
        fs::read_to_string(existing_dir.join("keep.txt")).unwrap(),
        "do not overwrite"
    );
    assert!(!existing_dir.join("a.txt").exists());
    let _ = server.join();
}

#[test]
fn clone_blocks_path_traversal_without_writing_files() {
    let home = TempDir::new().expect("temp home");
    let work = TempDir::new().expect("work dir");

    let evil_payload = json!({
        "project": {
            "slug": "evil-proj",
            "name": "evil-proj",
            "files": [
                { "path": "ok.txt", "content": "harmless" },
                { "path": "../escaped.txt", "content": "pwned" }
            ]
        },
        "commits": []
    })
    .to_string();

    let (base_url, server) = spawn_mock_hub(vec![("200 OK", evil_payload)]);

    assert!(
        run_sborka_with_home(
            work.path(),
            home.path(),
            &["login", "--token", "sbk_tok", "--url", &base_url]
        )
        .status
        .success()
    );

    let out = run_sborka_with_home(
        work.path(),
        home.path(),
        &["clone", "evil-proj", "target-sub", "--lang", "en"],
    );
    assert!(!out.status.success(), "path traversal must be blocked");
    assert!(
        stderr_str(&out).contains("path traversal") || stderr_str(&out).contains("Unsafe"),
        "expected unsafe path error, got: {}",
        stderr_str(&out)
    );
    assert!(!work.path().join("escaped.txt").exists());
    assert!(!work.path().join("target-sub/ok.txt").exists());
    let _ = server.join();
}

#[test]
fn pull_updates_files_deletes_removed_and_protects_dirty_tree() {
    let home = TempDir::new().expect("temp home");
    let work = TempDir::new().expect("work dir");

    let v1_payload = json!({
        "project": {
            "slug": "cli-alice-app",
            "name": "app",
            "latestCommit": {
                "id": "1111111",
                "message": "v1",
                "createdAt": "2026-12-05T18:00:00.000Z",
                "author": "alice"
            },
            "files": [
                { "path": "main.py", "content": "v1\n" },
                { "path": "legacy/old.txt", "content": "old\n" }
            ]
        },
        "commits": []
    })
    .to_string();

    let v2_payload = json!({
        "project": {
            "slug": "cli-alice-app",
            "name": "app",
            "latestCommit": {
                "id": "2222222",
                "message": "v2 from hub",
                "createdAt": "2026-12-05T19:00:00.000Z",
                "author": "alice"
            },
            "files": [
                { "path": "main.py", "content": "v2\n" },
                { "path": "extra/new.txt", "content": "brand new\n" }
            ]
        },
        "commits": []
    })
    .to_string();

    let (base_url, server) = spawn_mock_hub(vec![("200 OK", v1_payload), ("200 OK", v2_payload)]);

    assert!(
        run_sborka_with_home(
            work.path(),
            home.path(),
            &["login", "--token", "sbk_pull_tok", "--url", &base_url]
        )
        .status
        .success()
    );

    // 1. Clone v1
    let clone_out = run_sborka_with_home(work.path(), home.path(), &["clone", "cli-alice-app"]);
    assert!(clone_out.status.success(), "clone failed: {}", stderr_str(&clone_out));
    let app_dir = work.path().join("app");

    // 2. Make local uncommitted change -> `sborka pull` without --force must fail BEFORE hitting server
    fs::write(app_dir.join("main.py"), "local dirty edit\n").unwrap();
    let pull_blocked = run_sborka_with_home(&app_dir, home.path(), &["pull", "--lang", "en"]);
    assert!(!pull_blocked.status.success(), "pull should refuse dirty tree without --force");
    assert!(
        stdout_str(&pull_blocked).contains("[warn]"),
        "expected [warn] output: {}",
        stdout_str(&pull_blocked)
    );
    assert_eq!(
        fs::read_to_string(app_dir.join("main.py")).unwrap(),
        "local dirty edit\n"
    );

    // 3. `sborka pull --force` fetches v2, updates main.py, adds extra/new.txt, removes legacy/old.txt
    let pull_ok = run_sborka_with_home(&app_dir, home.path(), &["pull", "--force", "--lang", "en"]);
    assert!(
        pull_ok.status.success(),
        "pull --force failed: stdout={} stderr={}",
        stdout_str(&pull_ok),
        stderr_str(&pull_ok)
    );
    assert!(stdout_str(&pull_ok).contains("[ok]"));
    assert_eq!(fs::read_to_string(app_dir.join("main.py")).unwrap(), "v2\n");
    assert_eq!(
        fs::read_to_string(app_dir.join("extra/new.txt")).unwrap(),
        "brand new\n"
    );
    assert!(!app_dir.join("legacy/old.txt").exists());
    assert!(!app_dir.join("legacy").exists(), "empty parent dir should be cleaned up");

    // 4. Status must be clean and commits.json must include v2 commit
    let status_out = run_sborka_with_home(&app_dir, home.path(), &["status", "--lang", "en"]);
    assert!(status_out.status.success());
    assert!(stdout_str(&status_out).contains("Working directory is clean"));

    let commits: Value = serde_json::from_str(
        &fs::read_to_string(app_dir.join(".sborka/commits.json")).unwrap(),
    )
    .unwrap();
    let arr = commits.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[1]["id"].as_str().unwrap(), "2222222");
    assert_eq!(arr[1]["parent"].as_str().unwrap(), "1111111");

    let requests = server.join().expect("server thread");
    assert_eq!(requests.len(), 2);
}

#[test]
fn completions_generates_scripts_for_powershell_bash_and_zsh() {
    let work = TempDir::new().expect("work dir");

    let ps = run_sborka(work.path(), &["completions", "powershell"]);
    assert!(ps.status.success(), "powershell completions failed: {}", stderr_str(&ps));
    let ps_out = stdout_str(&ps);
    assert!(ps_out.contains("Register-ArgumentCompleter"), "ps output: {ps_out}");
    assert!(ps_out.contains("sborka"));

    let bash = run_sborka(work.path(), &["completions", "bash"]);
    assert!(bash.status.success(), "bash completions failed: {}", stderr_str(&bash));
    let bash_out = stdout_str(&bash);
    assert!(bash_out.contains("_sborka"), "bash output: {bash_out}");

    let zsh = run_sborka(work.path(), &["completions", "zsh"]);
    assert!(zsh.status.success(), "zsh completions failed: {}", stderr_str(&zsh));
    let zsh_out = stdout_str(&zsh);
    assert!(zsh_out.contains("#compdef sborka"), "zsh output: {zsh_out}");
}

fn test_sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Spawns a stateful mock Hub server implementing `POST /api/hub/push` and
/// `GET /api/hub/projects/<slug>` with base64 binary storage and SHA-256 verification.
fn spawn_stateful_binary_mock_hub(
    expected_requests: usize,
    slug: &'static str,
) -> (String, thread::JoinHandle<Vec<Value>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind stateful mock hub");
    let port = listener.local_addr().unwrap().port();
    let base_url = format!("http://127.0.0.1:{port}");

    let handle = thread::spawn(move || {
        let mut stored_project: Option<Value> = None;
        let mut captured_pushes: Vec<Value> = Vec::new();

        for _ in 0..expected_requests {
            let (mut stream, _) = listener.accept().expect("accept client");
            let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));

            let mut request_line = String::new();
            reader.read_line(&mut request_line).expect("read request line");

            let mut content_length = 0usize;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).expect("read header");
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    break;
                }
                if let Some((k, v)) = trimmed.split_once(':') {
                    if k.eq_ignore_ascii_case("content-length") {
                        content_length = v.trim().parse::<usize>().unwrap_or(0);
                    }
                }
            }

            let mut body_bytes = vec![0u8; content_length];
            if content_length > 0 {
                reader.read_exact(&mut body_bytes).expect("read request body");
            }

            let req_trimmed = request_line.trim();
            let (status, resp_body) = if req_trimmed.starts_with("POST /api/hub/push ") {
                let payload: Value =
                    serde_json::from_slice(&body_bytes).expect("valid push JSON");
                let project_name = payload["project"].as_str().unwrap().to_string();
                let commit = &payload["commit"];
                let objects = payload["objects"].as_object().unwrap();
                let files_map = commit["files"].as_object().unwrap();

                let mut download_files = Vec::new();
                for (path, entry) in files_map {
                    let sha = entry["sha256"].as_str().unwrap();
                    let obj = objects.get(sha).expect("object for sha256");
                    let encoding = obj["encoding"].as_str().unwrap_or("utf-8");
                    let data = obj["data"].as_str().unwrap();

                    let raw_bytes = if encoding == "base64" {
                        BASE64_STANDARD.decode(data).expect("valid base64 from CLI")
                    } else {
                        data.as_bytes().to_vec()
                    };
                    let computed_sha = test_sha256_hex(&raw_bytes);
                    assert_eq!(
                        computed_sha, sha,
                        "server-side sha256 check failed for {path}"
                    );

                    download_files.push(json!({
                        "path": path,
                        "content": data,
                        "encoding": encoding,
                        "sha256": computed_sha,
                        "size": raw_bytes.len(),
                    }));
                }

                let commit_id = commit["id"].as_str().unwrap().to_string();
                let latest_commit = json!({
                    "id": commit_id,
                    "message": commit["message"].as_str().unwrap(),
                    "createdAt": commit["timestamp"].as_str().unwrap(),
                    "author": commit["author"].as_str().unwrap(),
                });

                let created = stored_project.is_none();
                stored_project = Some(json!({
                    "project": {
                        "slug": slug,
                        "name": project_name,
                        "description": "Binary test repo",
                        "author": {
                            "id": "cli-alice",
                            "name": commit["author"].as_str().unwrap(),
                            "username": "alice"
                        },
                        "updatedAt": commit["timestamp"].as_str().unwrap(),
                        "latestCommit": latest_commit,
                        "files": download_files,
                    },
                    "commits": [latest_commit],
                }));
                captured_pushes.push(payload);

                (
                    if created { "201 Created" } else { "200 OK" },
                    json!({
                        "ok": true,
                        "projectId": slug,
                        "commitId": commit_id,
                        "url": "/projects"
                    })
                    .to_string(),
                )
            } else if req_trimmed.starts_with(&format!("GET /api/hub/projects/{slug} ")) {
                let snapshot = stored_project
                    .clone()
                    .expect("project must be pushed before GET");
                ("200 OK", snapshot.to_string())
            } else {
                ("404 Not Found", json!({ "error": "unexpected route" }).to_string())
            };

            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                resp_body.len()
            );
            stream.write_all(resp.as_bytes()).expect("write response");
            stream.flush().expect("flush response");
        }

        captured_pushes
    });

    (base_url, handle)
}

#[test]
fn binary_png_roundtrip_push_clone_pull_preserves_bytes_and_sha256() {
    let home = TempDir::new().expect("temp home");
    let src_dir = TempDir::new().expect("source repo dir");
    let clone_parent = TempDir::new().expect("clone parent dir");

    // Binary PNG v1 with real PNG signature (`\x89PNG\r\n\x1a\n`), NUL bytes, and all byte values 0..=255.
    let mut png_v1: Vec<u8> = vec![
        0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, // PNG magic header
        0x00, 0x00, 0x00, 0x0d, b'I', b'H', b'D', b'R', // IHDR chunk
        0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, // 1x1
        0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89,
    ];
    png_v1.extend(0u8..=255u8);
    png_v1.extend_from_slice(&[0x00, 0x00, 0x00, 0x00, b'I', b'E', b'N', b'D', 0xae, 0x42, 0x60, 0x82]);
    let png_v1_sha = test_sha256_hex(&png_v1);

    // Binary PNG v2 (updated payload + extra non-UTF8 bytes).
    let mut png_v2 = png_v1.clone();
    png_v2.extend_from_slice(&[0xff, 0xfe, 0x00, 0x80, 0x7f, 0xde, 0xad, 0xbe, 0xef]);
    let png_v2_sha = test_sha256_hex(&png_v2);
    assert_ne!(png_v1_sha, png_v2_sha);

    let (base_url, server) = spawn_stateful_binary_mock_hub(4, "cli-alice-pixel-art");

    // 1. Initialize source repo, add binary PNG + UTF-8 text file, commit & push.
    let out = run_sborka_with_home(
        src_dir.path(),
        home.path(),
        &["init", "pixel-art", "--author", "Алиса"],
    );
    assert!(out.status.success(), "init failed: {}", stderr_str(&out));

    fs::create_dir_all(src_dir.path().join("assets")).unwrap();
    fs::write(src_dir.path().join("assets/logo.png"), &png_v1).unwrap();
    fs::write(
        src_dir.path().join("index.html"),
        "<!doctype html><h1>Привет, СБОРКА!</h1>\n",
    )
    .unwrap();

    let out = run_sborka_with_home(
        src_dir.path(),
        home.path(),
        &["commit", "-m", "Add binary PNG v1"],
    );
    assert!(out.status.success(), "commit v1 failed: {}", stderr_str(&out));

    let out = run_sborka_with_home(
        src_dir.path(),
        home.path(),
        &["login", "--token", "sbk_binary_test_tok", "--url", &base_url],
    );
    assert!(out.status.success(), "login failed: {}", stderr_str(&out));

    let out = run_sborka_with_home(src_dir.path(), home.path(), &["push", "--lang", "en"]);
    assert!(
        out.status.success(),
        "push v1 failed: stdout={} stderr={}",
        stdout_str(&out),
        stderr_str(&out)
    );

    // 2. Clone into a fresh directory and verify exact bytes, SHA-256, object store, and clean status.
    let out = run_sborka_with_home(
        clone_parent.path(),
        home.path(),
        &["clone", "cli-alice-pixel-art", "--lang", "en"],
    );
    assert!(
        out.status.success(),
        "clone failed: stdout={} stderr={}",
        stdout_str(&out),
        stderr_str(&out)
    );

    let cloned_dir = clone_parent.path().join("pixel-art");
    let cloned_png_v1 = fs::read(cloned_dir.join("assets/logo.png")).expect("read cloned png");
    assert_eq!(cloned_png_v1, png_v1, "cloned PNG v1 bytes must match 1-to-1");
    assert_eq!(
        test_sha256_hex(&cloned_png_v1),
        png_v1_sha,
        "cloned PNG v1 SHA-256 must match 1-to-1"
    );
    assert_eq!(
        fs::read(cloned_dir.join(".sborka/objects").join(&png_v1_sha))
            .expect("read cloned object"),
        png_v1,
        "cloned .sborka/objects/<sha256> must hold raw PNG v1 bytes"
    );
    assert_eq!(
        fs::read_to_string(cloned_dir.join("index.html")).unwrap(),
        "<!doctype html><h1>Привет, СБОРКА!</h1>\n"
    );

    let status_after_clone =
        run_sborka_with_home(&cloned_dir, home.path(), &["status", "--lang", "en"]);
    assert!(status_after_clone.status.success());
    assert!(
        stdout_str(&status_after_clone).contains("Working directory is clean"),
        "expected clean status after clone, got: {}",
        stdout_str(&status_after_clone)
    );

    // 3. Update PNG to v2 in source repo, commit & push.
    fs::write(src_dir.path().join("assets/logo.png"), &png_v2).unwrap();
    let out = run_sborka_with_home(
        src_dir.path(),
        home.path(),
        &["commit", "-m", "Update binary PNG to v2"],
    );
    assert!(out.status.success(), "commit v2 failed: {}", stderr_str(&out));

    let out = run_sborka_with_home(src_dir.path(), home.path(), &["push", "--lang", "en"]);
    assert!(
        out.status.success(),
        "push v2 failed: stdout={} stderr={}",
        stdout_str(&out),
        stderr_str(&out)
    );

    // 4. Pull in cloned repo and verify exact v2 bytes, SHA-256, object store, and clean status.
    let out = run_sborka_with_home(&cloned_dir, home.path(), &["pull", "--lang", "en"]);
    assert!(
        out.status.success(),
        "pull v2 failed: stdout={} stderr={}",
        stdout_str(&out),
        stderr_str(&out)
    );

    let pulled_png_v2 = fs::read(cloned_dir.join("assets/logo.png")).expect("read pulled png");
    assert_eq!(pulled_png_v2, png_v2, "pulled PNG v2 bytes must match 1-to-1");
    assert_eq!(
        test_sha256_hex(&pulled_png_v2),
        png_v2_sha,
        "pulled PNG v2 SHA-256 must match 1-to-1"
    );
    assert_eq!(
        fs::read(cloned_dir.join(".sborka/objects").join(&png_v2_sha))
            .expect("read pulled object"),
        png_v2,
        "pulled .sborka/objects/<sha256> must hold raw PNG v2 bytes"
    );

    let status_after_pull =
        run_sborka_with_home(&cloned_dir, home.path(), &["status", "--lang", "en"]);
    assert!(status_after_pull.status.success());
    assert!(
        stdout_str(&status_after_pull).contains("Working directory is clean"),
        "expected clean status after pull, got: {}",
        stdout_str(&status_after_pull)
    );

    // 5. Verify pushed payloads actually used `encoding: "base64"` for the PNG and `"utf-8"` for HTML.
    let pushes = server.join().expect("stateful mock hub thread");
    assert_eq!(pushes.len(), 2);
    assert_eq!(
        pushes[0]["objects"][&png_v1_sha]["encoding"].as_str(),
        Some("base64")
    );
    assert_eq!(
        pushes[1]["objects"][&png_v2_sha]["encoding"].as_str(),
        Some("base64")
    );
    let html_sha = test_sha256_hex("<!doctype html><h1>Привет, СБОРКА!</h1>\n".as_bytes());
    assert_eq!(
        pushes[0]["objects"][&html_sha]["encoding"].as_str(),
        Some("utf-8")
    );
}
