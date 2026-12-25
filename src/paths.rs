use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};

use crate::index::Entry;

/// Directorio raíz de datos: `$TERM_HOME` si está definido, si no `$HOME/.term`.
pub fn term_home() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("TERM_HOME").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    let home = std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .ok_or_else(|| {
            anyhow!("No se pudo determinar el directorio home (HOME no está definido)")
        })?;
    Ok(PathBuf::from(home).join(".term"))
}

pub fn index_path(home: &Path) -> PathBuf {
    home.join("index.json")
}

pub fn config_path(home: &Path) -> PathBuf {
    home.join("config.json")
}

pub fn terms_dir(home: &Path) -> PathBuf {
    home.join("terms")
}

pub fn term_file(home: &Path, letter: &str, file: &str) -> PathBuf {
    terms_dir(home).join(letter).join(file)
}

pub fn entry_file(home: &Path, entry: &Entry) -> PathBuf {
    term_file(home, &entry.letter, &entry.file)
}
