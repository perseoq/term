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
    let Cli {
        query,
        query_opt,
        raw,
        command,
    } = cli;
    let query = query.or(query_opt);

    match command {
        Some(Command::Editor { editor, editor_opt }) => {
            commands::choose_editor(&home, editor.as_deref().or(editor_opt.as_deref()))
        }
        Some(Command::List { letter, letter_opt }) => {
            commands::list(&home, letter.as_deref().or(letter_opt.as_deref()))
        }
        Some(Command::New { letter, file }) => commands::new_entry(&home, &letter, &file),
        Some(Command::E { id, id_opt }) => {
            let Some(id) = id.or(id_opt) else {
                anyhow::bail!("Indica el id de la entrada (-i/--id o como argumento)");
            };
            commands::edit_entry(&home, id)
        }
        None => match query {
            Some(query) => commands::query(&home, &query, raw),
            None => Ok(()),
        },
    }
}
