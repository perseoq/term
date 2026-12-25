use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::config;

/// Editores de terminal que se buscan en PATH, en orden de preferencia.
const KNOWN_EDITORS: &[&str] = &[
    "nvim", "vim", "nano", "micro", "hx", "helix", "emacs", "mcedit", "joe", "vi",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorCandidate {
    /// Lo que se guarda en la configuración y se ejecuta.
    pub token: String,
    /// Nombre corto que se muestra en el menú.
    pub display: String,
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Resuelve un ejecutable: si contiene `/` se comprueba como ruta; si no, se
/// busca en PATH.
pub fn resolve_executable(token: &str) -> Option<PathBuf> {
    let token = token.trim();
    if token.is_empty() {
        return None;
    }
    if token.contains('/') {
        let path = PathBuf::from(token);
        return is_executable(&path).then_some(path);
    }
    let path_var = env::var_os("PATH")?;
    env::split_paths(&path_var)
        .map(|dir| dir.join(token))
        .find(|candidate| is_executable(candidate))
}

fn display_name(token: &str) -> String {
    Path::new(token)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(token)
        .to_string()
}

/// Toma el primer token de `$VISUAL`/`$EDITOR` (sin argumentos adicionales).
fn env_editor_token(var: &str) -> Option<String> {
    let value = env::var(var).ok()?;
    value
        .split_whitespace()
        .next()
        .filter(|token| !token.is_empty())
        .map(|token| token.to_string())
}

fn push_candidate(candidates: &mut Vec<EditorCandidate>, seen: &mut Vec<String>, token: String) {
    let display = display_name(&token);
    if seen.iter().any(|name| name == &display) {
        return;
    }
    if resolve_executable(&token).is_some() {
        seen.push(display.clone());
        candidates.push(EditorCandidate { token, display });
    }
}

/// Editores instalados: primero `$VISUAL` y `$EDITOR` (si son ejecutables),
/// luego los conocidos presentes en PATH.
pub fn installed_editors() -> Vec<EditorCandidate> {
    let mut candidates = Vec::new();
    let mut seen = Vec::new();

    for var in ["VISUAL", "EDITOR"] {
        if let Some(token) = env_editor_token(var) {
            push_candidate(&mut candidates, &mut seen, token);
        }
    }
    for name in KNOWN_EDITORS {
        push_candidate(&mut candidates, &mut seen, (*name).to_string());
    }

    candidates
}

fn is_current(candidate: &EditorCandidate, current: Option<&str>) -> bool {
    let Some(current) = current else {
        return false;
    };
    current == candidate.token || display_name(current) == candidate.display
}

/// Muestra un menú numerado y devuelve el editor elegido, o `None` si se
/// cancela (línea vacía o EOF).
pub fn choose_editor_interactive(current: Option<&str>) -> Result<Option<String>> {
    let candidates = installed_editors();
    if candidates.is_empty() {
        bail!(
            "No se encontró ningún editor instalado (se buscó: {})",
            KNOWN_EDITORS.join(", ")
        );
    }

    println!("Editores instalados:");
    for (index, candidate) in candidates.iter().enumerate() {
        let mark = if is_current(candidate, current) {
            "  (actual)"
        } else {
            ""
        };
        println!("  {}) {}{}", index + 1, candidate.display, mark);
    }

    loop {
        print!(
            "Elige un editor [1-{}] (vacío para cancelar): ",
            candidates.len()
        );
        io::stdout().flush().ok();

        let mut line = String::new();
        let read = io::stdin().read_line(&mut line)?;
        if read == 0 {
            println!();
            return Ok(None);
        }

        let choice = line.trim();
        if choice.is_empty() {
            println!("Selección cancelada.");
            return Ok(None);
        }

        match choice.parse::<usize>() {
            Ok(number) if (1..=candidates.len()).contains(&number) => {
                return Ok(Some(candidates[number - 1].token.clone()));
            }
            _ => println!(
                "Opción no válida. Introduce un número del 1 al {}.",
                candidates.len()
            ),
        }
    }
}

/// Implementa `term editor [nombre]`.
pub fn select_editor(home: &Path, requested: Option<&str>) -> Result<()> {
    let mut cfg = config::load(home)?;

    let chosen = if let Some(name) = requested {
        let name = name.trim();
        if name.is_empty() {
            bail!("Indica un editor válido");
        }
        if resolve_executable(name).is_none() {
            bail!("El editor \"{name}\" no está instalado o no se encuentra en PATH");
        }
        Some(name.to_string())
    } else {
        choose_editor_interactive(cfg.editor.as_deref())?
    };

    if let Some(editor) = chosen {
        cfg.editor = Some(editor.clone());
        config::save(home, &cfg)?;
        println!("Editor guardado: {editor}");
    }
    Ok(())
}

/// Devuelve el editor configurado; si no hay o ya no está instalado, lanza el
/// menú de selección y guarda la elección.
pub fn ensure_editor(home: &Path) -> Result<String> {
    let mut cfg = config::load(home)?;

    if let Some(editor) = cfg.editor.clone()
        && resolve_executable(&editor).is_some()
    {
        return Ok(editor);
    }

    if let Some(editor) = cfg.editor.as_deref() {
        eprintln!("Aviso: el editor configurado \"{editor}\" ya no está disponible.");
    }

    let Some(editor) = choose_editor_interactive(cfg.editor.as_deref())? else {
        bail!("No hay ningún editor configurado. Ejecuta `term editor` para elegir uno.");
    };

    cfg.editor = Some(editor.clone());
    config::save(home, &cfg)?;
    println!("Editor guardado: {editor}");
    Ok(editor)
}

/// Ejecuta el editor sobre `file` heredando la entrada/salida estándar.
pub fn launch(editor: &str, file: &Path) -> Result<()> {
    let status = Command::new(editor)
        .arg(file)
        .status()
        .with_context(|| format!("No se pudo ejecutar el editor \"{editor}\""))?;
    if !status.success() {
        eprintln!("Aviso: el editor terminó con estado {status}.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_name_uses_basename() {
        assert_eq!(display_name("/usr/bin/nano"), "nano");
        assert_eq!(display_name("vim"), "vim");
    }

    #[test]
    fn resolve_executable_finds_sh() {
        assert!(resolve_executable("sh").is_some());
        assert!(resolve_executable("no-existe-este-editor-xyz").is_none());
    }
}
