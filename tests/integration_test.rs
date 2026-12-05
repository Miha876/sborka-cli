use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;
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
