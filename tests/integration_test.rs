use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output};
use std::thread;

use serde_json::{json, Value};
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
