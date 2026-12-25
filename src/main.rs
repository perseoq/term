mod cli;
mod commands;
mod config;
mod editor;
mod index;
mod links;
mod math;
mod mermaid;
mod paths;
mod render;
mod search;
mod util;

use clap::Parser;
use cli::{Cli, Command};

fn main() {
    let cli = Cli::parse();
    if let Err(err) = run(cli) {
        eprintln!("Error: {err:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> anyhow::Result<()> {
    let home = paths::term_home()?;

    match cli.command {
        Some(Command::Editor { editor }) => commands::choose_editor(&home, editor.as_deref()),
        Some(Command::List { letter }) => commands::list(&home, letter.as_deref()),
        Some(Command::New { letter, file }) => commands::new_entry(&home, &letter, &file),
        Some(Command::E { id }) => commands::edit_entry(&home, id),
        None => match cli.query {
            Some(query) => commands::query(&home, &query, cli.raw),
            None => Ok(()),
        },
    }
}
