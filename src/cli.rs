use clap::{Parser, Subcommand};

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
    arg_required_else_help = true
)]
pub struct Cli {
    /// Término, frase, %contiene% o id de una entrada
    #[arg(value_name = "CONSULTA")]
    pub query: Option<String>,

    /// Muestra el markdown sin renderizar
    #[arg(long, global = true)]
    pub raw: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Elige el editor entre los instalados
    Editor {
        /// Nombre del editor (si se omite, muestra un menú)
        editor: Option<String>,
    },
    /// Lista las entradas de una letra
    List {
        /// Letra (a-z). Si se omite, lista todas las entradas
        letter: Option<String>,
    },
    /// Crea una entrada nueva y la abre en el editor
    New {
        /// Letra (a-z) donde se guardará el archivo
        #[arg(short, long)]
        letter: String,
        /// Nombre del archivo (se añade .md si falta)
        #[arg(short, long)]
        file: String,
    },
    /// Edita una entrada por id
    E {
        /// Id de la entrada
        id: u64,
    },
}
