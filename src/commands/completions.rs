use std::io;

use clap::CommandFactory;
use clap_complete::{generate, Shell};

use crate::cli::{Cli, CompletionShell};
use crate::error::Result;

pub fn run(shell: CompletionShell) -> Result<()> {
    let mut cmd = Cli::command();
    let clap_shell = match shell {
        CompletionShell::Powershell => Shell::PowerShell,
        CompletionShell::Bash => Shell::Bash,
        CompletionShell::Zsh => Shell::Zsh,
    };
    generate(clap_shell, &mut cmd, "sborka", &mut io::stdout());
    Ok(())
}
