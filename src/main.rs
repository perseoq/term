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
        Some(Command::New {
            letter,
            file,
            letter_opt,
            file_opt,
        }) => {
            let (letter, file) = resolve_new_args(letter, file, letter_opt, file_opt)?;
            commands::new_entry(&home, letter.as_deref(), file.as_deref())
        }
        Some(Command::E { id, id_opt }) => {
            let Some(id) = id.or(id_opt) else {
                anyhow::bail!("Indica el id de la entrada (-i/--id o como argumento)");
            };
            commands::edit_entry(&home, id)
        }
        Some(Command::Remove { id, id_opt }) => {
            let Some(id) = id.or(id_opt) else {
                anyhow::bail!("Indica el id de la entrada a eliminar (-i/--id o como argumento)");
            };
            commands::remove_entry(&home, id)
        }
        None => match query {
            Some(query) => commands::query(&home, &query, raw),
            None => Ok(()),
        },
    }
}

/// Normaliza las formas posicionales y con flag de `term new`.
///
/// Si se usa `-l`/`--letter` y hay un solo argumento posicional, ese argumento
/// se interpreta como el archivo (`term new -l r Rust`).
fn resolve_new_args(
    positional_letter: Option<String>,
    positional_file: Option<String>,
    letter_opt: Option<String>,
    file_opt: Option<String>,
) -> anyhow::Result<(Option<String>, Option<String>)> {
    let mut positional_letter = positional_letter;
    let mut positional_file = positional_file;

    if letter_opt.is_some() && positional_file.is_none() && positional_letter.is_some() {
        positional_file = positional_letter.take();
    }

    let letter = match (letter_opt, positional_letter) {
        (Some(_), Some(_)) => {
            anyhow::bail!("La letra se indicó más de una vez (posición y -l/--letter)")
        }
        (Some(letter), None) | (None, Some(letter)) => Some(letter),
        (None, None) => None,
    };
    let file = match (file_opt, positional_file) {
        (Some(_), Some(_)) => {
            anyhow::bail!("El archivo se indicó más de una vez (posición y -f/--file)")
        }
        (Some(file), None) | (None, Some(file)) => Some(file),
        (None, None) => None,
    };
    Ok((letter, file))
}
