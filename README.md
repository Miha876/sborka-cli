# sborka-cli

[![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)](https://www.rust-lang.org/)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)
[![GitHub Release](https://img.shields.io/github/v/release/Miha876/sborka-cli)](https://github.com/Miha876/sborka-cli/releases/latest)

`sborka-cli` is a lightweight educational alternative to Git, written in Rust for students of the **SBORKA online school**. It helps beginners save project snapshots, inspect changes, restore earlier versions, and submit work to the school platform.

The Windows distribution is a single approximately **3.2 MB** `sborka.exe` with no external runtime dependencies.

## Commands

| Command | Arguments and flags | Purpose |
| --- | --- | --- |
| `init` | `[name] [--author <name>]` | Initialize a SBORKA project in the current directory. |
| `status` | — | Show added, modified, and deleted files. |
| `commit` | `-m, --message <message> [--author <name>]` | Save a snapshot of the project. |
| `log` | `[-n, --limit <number>]` | Show commit history, optionally limited to a number of entries. |
| `diff` | `[hash] [other_hash]` | Compare the working tree with the latest commit, inspect one commit, or compare two commits. |
| `restore` | `<hash> [-f, --force]` | Restore the working tree to a commit; `--force` allows restoring over unsaved changes. |
| `login` | `--token <token> --url <url>` | Configure the access token and school platform URL. |
| `push` | `[--dry-run]` | Push the latest commit to the platform or print its JSON payload without sending it. |

Use the global `--lang <ru|en>` option to select the interface language. Russian is the default:

```console
sborka --lang en status
```

## Quick start

```console
sborka init my-project --author "Your Name"
sborka status
sborka commit -m "Initial snapshot"
# Edit project files, then review the changes
sborka diff
sborka log --limit 5
```

To configure submission to the school platform:

```console
sborka login --token <token> --url https://hub.sborka.school
sborka push --dry-run
sborka push
```

## Install from GitHub Releases

1. Open the [latest GitHub Release](https://github.com/Miha876/sborka-cli/releases/latest).
2. Download `sborka-cli_<version>_x64-windows.zip`.
3. Extract the archive. It contains `sborka.exe`, `LICENSE`, and `README.md`.
4. Run `sborka.exe` from the extracted directory, or move it to a directory listed in your `PATH`.

## Build from source

Install the [Rust toolchain](https://rustup.rs/), then run:

```console
git clone https://github.com/Miha876/sborka-cli.git
cd sborka-cli
cargo build --release
cargo test
```

The executable is written to `target/release/sborka.exe` on Windows and `target/release/sborka` on Linux and macOS.

## License

Licensed under [GNU GPL v3 only](LICENSE) (`GPL-3.0-only`).
