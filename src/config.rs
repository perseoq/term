use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::paths;
use crate::util::write_atomic;

/// Configuración de `~/.term/config.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Config {
    #[serde(default)]
    pub editor: Option<String>,
}

/// Carga la configuración. Si el archivo no existe o está vacío devuelve la
/// configuración por defecto.
pub fn load(home: &Path) -> Result<Config> {
    let path = paths::config_path(home);
    if !path.exists() {
        return Ok(Config::default());
    }
    let raw = fs::read_to_string(&path)
        .with_context(|| format!("No se pudo leer la configuración {}", path.display()))?;
    if raw.trim().is_empty() {
        return Ok(Config::default());
    }
    let config: Config = serde_json::from_str(&raw).with_context(|| {
        format!(
            "La configuración {} no contiene un JSON válido",
            path.display()
        )
    })?;
    Ok(config)
}

/// Guarda la configuración de forma atómica.
pub fn save(home: &Path, config: &Config) -> Result<()> {
    let path = paths::config_path(home);
    let mut data = serde_json::to_string_pretty(config)?;
    data.push('\n');
    write_atomic(&path, data.as_bytes())
        .with_context(|| format!("No se pudo guardar la configuración {}", path.display()))
}
