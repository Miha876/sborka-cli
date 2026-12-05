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
| `login` | `[--token <token>] [--url <url>]` | Sign in via browser (default) or configure an access token manually; saves credentials globally in `~/.sborka/auth.json` (and `.sborka/config.json` inside a project). |
| `push` | `[--dry-run]` | Push the latest commit to the platform or print its JSON payload without sending it. |
| `update` | `[--check]` | Check for a newer GitHub Release or self-update `sborka.exe`. |
| `doctor` | — | Run a diagnostic checklist (version, `.sborka` repo, token/URL, server ping). |
| `open` | — | Open the SBORKA projects page (`<url>/projects`) in your browser. |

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

To sign in and submit your project to the school platform:

```console
sborka login
sborka doctor
sborka push --dry-run
sborka push
```

`sborka login` opens the SBORKA authentication page in your browser and saves your credentials globally in `~/.sborka/auth.json` (`%USERPROFILE%\.sborka\auth.json` on Windows), so you don't need to log in again in every project folder.

If you prefer headless or manual token setup, you can pass `--token` directly:

```console
sborka login --token <token>
```

## Installation (Windows)

### 1. Windows Installer (`.exe`) — recommended for beginners

1. Open the [latest GitHub Release](https://github.com/Miha876/sborka-cli/releases/latest).
2. Download `sborka-cli_<version>_x64-setup.exe` and run it.
3. Follow the installer wizard — it installs `sborka.exe` into `%LOCALAPPDATA%\sborka\bin`, adds it to your user `PATH` (no administrator rights required), and registers an uninstaller in Windows Apps & Features.
4. Open a new terminal window and run `sborka --version`.

### 2. PowerShell (1 command)

```powershell
irm https://raw.githubusercontent.com/Miha876/sborka-cli/main/install.ps1 | iex
```

The script downloads the latest `sborka.exe` into `%LOCALAPPDATA%\sborka\bin`, adds it to your user `PATH` (no administrator rights required), and prints the installed version. Restart your terminal after installation.

### 3. Portable (`.zip`)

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
