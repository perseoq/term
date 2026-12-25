use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::paths;
use crate::util::write_atomic;

/// Entrada de `~/.term/index.json`.
///
/// El contenido vive en `~/.term/terms/<letter>/<file>`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub title: String,
    pub letter: String,
    pub file: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

/// Carga el índice. Si el archivo no existe o está vacío devuelve una lista vacía.
pub fn load(home: &Path) -> Result<Vec<Entry>> {
    let path = paths::index_path(home);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(&path)
        .with_context(|| format!("No se pudo leer el índice {}", path.display()))?;
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    let entries: Vec<Entry> = serde_json::from_str(&raw)
        .with_context(|| format!("El índice {} no contiene un JSON válido", path.display()))?;
    Ok(entries)
}

/// Guarda el índice de forma atómica.
pub fn save(home: &Path, entries: &[Entry]) -> Result<()> {
    let path = paths::index_path(home);
    let mut data = serde_json::to_string_pretty(entries)?;
    data.push('\n');
    write_atomic(&path, data.as_bytes())
        .with_context(|| format!("No se pudo guardar el índice {}", path.display()))
}

pub fn next_id(entries: &[Entry]) -> u64 {
    entries.iter().map(|entry| entry.id).max().unwrap_or(0) + 1
}

pub fn find_by_id(entries: &[Entry], id: u64) -> Option<&Entry> {
    entries.iter().find(|entry| entry.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_id_starts_at_one_and_uses_max() {
        assert_eq!(next_id(&[]), 1);
        let entries = vec![
            Entry {
                id: 3,
                title: "Tres".into(),
                letter: "t".into(),
                file: "tres.md".into(),
                aliases: vec![],
                tags: vec![],
                created_at: String::new(),
                updated_at: String::new(),
            },
            Entry {
                id: 7,
                title: "Siete".into(),
                letter: "s".into(),
                file: "siete.md".into(),
                aliases: vec![],
                tags: vec![],
                created_at: String::new(),
                updated_at: String::new(),
            },
        ];
        assert_eq!(next_id(&entries), 8);
    }

    #[test]
    fn entry_deserializes_with_optional_fields() {
        let json = r#"[{"id": 1, "title": "Rust", "letter": "r", "file": "rust.md"}]"#;
        let entries: Vec<Entry> = serde_json::from_str(json).unwrap();
        assert_eq!(entries.len(), 1);
        assert!(entries[0].aliases.is_empty());
        assert!(entries[0].tags.is_empty());
        assert!(entries[0].created_at.is_empty());
    }
}
