use std::io::{self, IsTerminal, Write};

use anyhow::Result;

/// Imprime markdown. Si `raw` es verdadero o la salida no es una terminal,
/// escribe el markdown tal cual; si no, lo renderiza con estilos ANSI.
pub fn print_markdown(content: &str, raw: bool) -> Result<()> {
    let stdout = io::stdout();
    if raw || !stdout.is_terminal() {
        let mut out = stdout.lock();
        out.write_all(content.as_bytes())?;
        out.flush()?;
        return Ok(());
    }

    let skin = termimad::MadSkin::default();
    skin.print_text(content);
    Ok(())
}
