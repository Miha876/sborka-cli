use std::process::ExitCode;

use clap::Parser;
use owo_colors::OwoColorize;

use sborka_cli::cli::{Cli, Commands};
use sborka_cli::commands;
use sborka_cli::error::Result;

fn main() -> ExitCode {
    commands::update::cleanup_old_binary();

    let cli = Cli::parse();
    let lang = cli.lang;

    match dispatch(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let prefix = lang.t("Ошибка:", "Error:");
            eprintln!("{} {}", prefix.red().bold(), err.localized(lang));
            ExitCode::FAILURE
        }
    }
}

fn dispatch(cli: Cli) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let lang = cli.lang;

    match cli.command {
        Commands::Init { name, author } => commands::init::run(&cwd, name, author, lang),
        Commands::Status => commands::status::run(&cwd, lang),
        Commands::Commit { message, author } => commands::commit::run(&cwd, message, author, lang),
        Commands::Log { limit } => commands::log::run(&cwd, limit, lang),
        Commands::Diff { hash, other_hash } => commands::diff::run(&cwd, hash, other_hash, lang),
        Commands::Restore { hash, force } => commands::restore::run(&cwd, hash, force, lang),
        Commands::Login { token, url } => commands::login::run(&cwd, token, url, lang),
        Commands::Push { dry_run } => commands::push::run(&cwd, dry_run, lang),
        Commands::Clone { slug, dir, url } => commands::clone::run(&cwd, slug, dir, url, lang),
        Commands::Pull { force } => commands::pull::run(&cwd, force, lang),
        Commands::Completions { shell } => commands::completions::run(shell),
        Commands::Update { check } => commands::update::run(check, lang),
        Commands::Doctor => commands::doctor::run(&cwd, lang),
        Commands::Open => commands::open::run(&cwd, lang),
    }
}
