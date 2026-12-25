use clap::{ArgGroup, Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(
    name = "term",
    version,
    about = "Consulta y gestiona contenido markdown almacenado en ~/.term",
    long_about = "Consulta y gestiona contenido markdown almacenado en ~/.term.\n\n\
                  Sin subcomando, el argumento se interpreta como una búsqueda por título/alias \
                  (o por subcadena dentro del contenido si se escribe entre %...%), o como el id \
                  de una entrada para imprimir su markdown.",
    args_conflicts_with_subcommands = true,
    subcommand_precedence_over_arg = true,
    arg_required_else_help = true,
    infer_long_args = true
)]
pub struct Cli {
    /// Término, frase, %contiene% o id de una entrada
    #[arg(value_name = "CONSULTA", conflicts_with = "query_opt")]
    pub query: Option<String>,

    /// Término, frase, %contiene% o id de una entrada (forma con flag)
    #[arg(short = 'q', long = "query", value_name = "CONSULTA")]
    pub query_opt: Option<String>,

    /// Muestra el markdown sin renderizar
    #[arg(short = 'r', long = "raw", global = true)]
    pub raw: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Elige el editor entre los instalados
    Editor {
        /// Nombre del editor (si se omite, muestra un menú)
        #[arg(value_name = "EDITOR")]
        editor: Option<String>,
        /// Nombre del editor (forma con flag)
        #[arg(
            short = 'e',
            long = "editor",
            value_name = "EDITOR",
            conflicts_with = "editor"
        )]
        editor_opt: Option<String>,
    },
    /// Lista las entradas de una letra
    List {
        /// Letra (a-z). Si se omite, lista todas las entradas
        #[arg(value_name = "LETRA")]
        letter: Option<String>,
        /// Letra (a-z) (forma con flag)
        #[arg(
            short = 'l',
            long = "letter",
            value_name = "LETRA",
            conflicts_with = "letter"
        )]
        letter_opt: Option<String>,
    },
    /// Crea una entrada nueva y la abre en el editor
    New {
        /// Letra (a-z) donde se guardará el archivo (forma posicional)
        #[arg(value_name = "LETRA")]
        letter: Option<String>,
        /// Nombre del archivo, sin o con .md (forma posicional)
        #[arg(value_name = "ARCHIVO")]
        file: Option<String>,
        /// Letra (a-z) donde se guardará el archivo
        #[arg(short = 'l', long = "letter", value_name = "LETRA")]
        letter_opt: Option<String>,
        /// Nombre del archivo (se añade .md si falta)
        #[arg(short = 'f', long = "file", value_name = "ARCHIVO")]
        file_opt: Option<String>,
    },
    /// Edita una entrada por id
    #[command(group(
        ArgGroup::new("id_input")
            .required(true)
            .multiple(false)
            .args(["id", "id_opt"])
    ))]
    E {
        /// Id de la entrada
        #[arg(value_name = "ID")]
        id: Option<u64>,
        /// Id de la entrada (forma con flag)
        #[arg(short = 'i', long = "id", value_name = "ID")]
        id_opt: Option<u64>,
    },
    /// Quita una entrada del índice y borra su archivo .md
    #[command(group(
        ArgGroup::new("remove_id_input")
            .required(true)
            .multiple(false)
            .args(["id", "id_opt"])
    ))]
    Remove {
        /// Id de la entrada a eliminar
        #[arg(value_name = "ID")]
        id: Option<u64>,
        /// Id de la entrada a eliminar (forma con flag)
        #[arg(short = 'i', long = "id", value_name = "ID")]
        id_opt: Option<u64>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_accepts_short_long_and_abbreviated_flags() {
        for args in [
            vec!["term", "new", "-l", "r", "-f", "Rust"],
            vec!["term", "new", "--letter", "r", "--file", "Rust"],
            vec!["term", "new", "--let", "r", "--fil", "Rust"],
        ] {
            let cli = Cli::try_parse_from(args).unwrap();
            match cli.command {
                Some(Command::New {
                    letter_opt,
                    file_opt,
                    ..
                }) => {
                    assert_eq!(letter_opt.as_deref(), Some("r"));
                    assert_eq!(file_opt.as_deref(), Some("Rust"));
                }
                other => panic!("se esperaba New, llegó {other:?}"),
            }
        }
    }

    #[test]
    fn list_editor_and_e_accept_flags_and_positionals() {
        let cli = Cli::try_parse_from(["term", "list", "-l", "r"]).unwrap();
        assert!(
            matches!(cli.command, Some(Command::List { letter_opt: Some(ref l), .. }) if l == "r")
        );

        let cli = Cli::try_parse_from(["term", "list", "--letter", "r"]).unwrap();
        assert!(
            matches!(cli.command, Some(Command::List { letter_opt: Some(ref l), .. }) if l == "r")
        );

        let cli = Cli::try_parse_from(["term", "editor", "-e", "nano"]).unwrap();
        assert!(
            matches!(cli.command, Some(Command::Editor { editor_opt: Some(ref e), .. }) if e == "nano")
        );

        let cli = Cli::try_parse_from(["term", "e", "-i", "7"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::E {
                id_opt: Some(7),
                ..
            })
        ));

        let cli = Cli::try_parse_from(["term", "e", "--id", "8"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::E {
                id_opt: Some(8),
                ..
            })
        ));

        let cli = Cli::try_parse_from(["term", "e", "9"]).unwrap();
        assert!(matches!(cli.command, Some(Command::E { id: Some(9), .. })));
    }

    #[test]
    fn new_accepts_positional_and_mixed_forms() {
        let cli = Cli::try_parse_from(["term", "new", "r", "Rust"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::New {
                letter: Some(ref l),
                file: Some(ref f),
                ..
            }) if l == "r" && f == "Rust"
        ));

        let cli = Cli::try_parse_from(["term", "new", "-l", "r", "Rust"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::New {
                letter: Some(ref l),
                file: None,
                letter_opt: Some(ref lo),
                file_opt: None,
            }) if l == "Rust" && lo == "r"
        ));

        let cli = Cli::try_parse_from(["term", "new", "r", "-f", "Rust"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::New {
                letter: Some(ref l),
                file: None,
                letter_opt: None,
                file_opt: Some(ref fo),
            }) if l == "r" && fo == "Rust"
        ));

        let cli = Cli::try_parse_from(["term", "new", "l"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::New {
                letter: Some(ref l),
                file: None,
                letter_opt: None,
                file_opt: None,
            }) if l == "l"
        ));
    }

    #[test]
    fn remove_accepts_positional_and_id_flag() {
        let cli = Cli::try_parse_from(["term", "remove", "5"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Remove { id: Some(5), .. })
        ));

        let cli = Cli::try_parse_from(["term", "remove", "-i", "6"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Remove {
                id_opt: Some(6),
                ..
            })
        ));

        let cli = Cli::try_parse_from(["term", "remove", "--id", "7"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Remove {
                id_opt: Some(7),
                ..
            })
        ));

        assert!(Cli::try_parse_from(["term", "remove"]).is_err());
        assert!(Cli::try_parse_from(["term", "remove", "5", "-i", "6"]).is_err());
    }

    #[test]
    fn query_and_raw_accept_short_flags() {
        let cli = Cli::try_parse_from(["term", "-q", "rust", "-r"]).unwrap();
        assert_eq!(cli.query_opt.as_deref(), Some("rust"));
        assert!(cli.raw);

        let cli = Cli::try_parse_from(["term", "--query", "3"]).unwrap();
        assert_eq!(cli.query_opt.as_deref(), Some("3"));
    }

    #[test]
    fn rejects_conflicting_positional_and_flag_forms() {
        assert!(Cli::try_parse_from(["term", "list", "r", "-l", "r"]).is_err());
        assert!(Cli::try_parse_from(["term", "editor", "nano", "-e", "vim"]).is_err());
        assert!(Cli::try_parse_from(["term", "e", "1", "-i", "2"]).is_err());
        assert!(Cli::try_parse_from(["term", "3", "-q", "4"]).is_err());
    }
}
