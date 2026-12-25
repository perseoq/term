use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result, anyhow};

/// Escribe `bytes` en `path` de forma atómica: archivo temporal en el mismo
/// directorio y luego `rename`.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("Ruta sin directorio padre: {}", path.display()))?;
    fs::create_dir_all(parent)
        .with_context(|| format!("No se pudo crear el directorio {}", parent.display()))?;

    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("archivo");
    let tmp = parent.join(format!(".{file_name}.tmp.{}", std::process::id()));

    let result = (|| -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)
            .with_context(|| format!("No se pudo crear el archivo temporal {}", tmp.display()))?;
        file.write_all(bytes)
            .with_context(|| format!("No se pudo escribir {}", tmp.display()))?;
        file.sync_all()
            .with_context(|| format!("No se pudo sincronizar {}", tmp.display()))?;
        drop(file);
        fs::rename(&tmp, path)
            .with_context(|| format!("No se pudo reemplazar {}", path.display()))?;
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}
