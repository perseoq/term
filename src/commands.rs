use std::io::{self, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};
use chrono::{SecondsFormat, Utc};

use crate::editor;
use crate::index::{self, Entry};
use crate::paths;
use crate::render;
use crate::search::{self, QueryMode};

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn validate_letter(raw: &str) -> Result<String> {
    let letter = raw.trim().to_lowercase();
    if letter.chars().count() != 1 || !letter.chars().all(|c| c.is_ascii_alphabetic()) {
        bail!("La letra debe ser una sola letra de la a a la z (recibido: \"{raw}\")");
    }
    Ok(letter)
}

fn normalize_file_name(raw: &str) -> Result<String> {
    let file = raw.trim();
    if file.is_empty() {
        bail!("El nombre del archivo no puede estar vacío");
    }
    if file.contains('/') || file.contains('\\') || file.contains('\0') {
        bail!("El nombre del archivo no puede contener rutas (/, \\)");
    }
    if file == "." || file == ".." || file.contains("..") {
        bail!("Nombre de archivo no válido: \"{raw}\"");
    }
    if file.chars().any(|c| c.is_control()) {
        bail!("El nombre del archivo contiene caracteres no válidos");
    }

    let mut result = file.to_string();
    let lower = result.to_lowercase();
    if lower.ends_with(".md") {
        let stem = &result[..result.len() - 3];
        result = format!("{stem}.md");
    } else {
        result.push_str(".md");
    }

    let stem = result.strip_suffix(".md").unwrap_or(&result);
    if stem.trim().is_empty() {
        bail!("El nombre del archivo no puede estar vacío");
    }
    if stem.starts_with('.') {
        bail!("El nombre del archivo no puede empezar por punto");
    }
    Ok(result)
}

fn show_entry(home: &Path, entries: &[Entry], id: u64, raw: bool) -> Result<()> {
    let Some(entry) = index::find_by_id(entries, id) else {
        bail!("No existe la entrada con id {id}");
    };
    let path = paths::entry_file(home, entry);
    let content = std::fs::read_to_string(&path).with_context(|| {
        format!(
            "No se pudo leer el contenido de la entrada {id}: {}",
            path.display()
        )
    })?;
    render::print_markdown(&content, raw)
}

/// Implementa `term "<consulta>"` y `term "%contiene%"`.
///
/// Toda búsqueda por texto lista `id  título` (aunque haya una sola
/// coincidencia). Un argumento numérico se interpreta como id y muestra el
/// contenido.
pub fn query(home: &Path, query: &str, raw: bool) -> Result<()> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        bail!("La consulta no puede estar vacía");
    }

    let entries = index::load(home)?;

    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        let id: u64 = trimmed
            .parse()
            .map_err(|_| anyhow::anyhow!("Id no válido: {trimmed}"))?;
        return show_entry(home, &entries, id, raw);
    }

    let matches = match search::parse_query(trimmed)? {
        QueryMode::Normal(query) => search::search_normal(&entries, &query),
        QueryMode::Contains(needle) => {
            search::search_contains(&entries, &needle, |entry| search::read_content(home, entry))
        }
    };

    if matches.is_empty() {
        bail!("Sin resultados para \"{trimmed}\"");
    }

    for entry in matches {
        println!("{}  {}", entry.id, entry.title);
    }
    Ok(())
}

/// Implementa `term list [letra]`.
pub fn list(home: &Path, letter: Option<&str>) -> Result<()> {
    let entries = index::load(home)?;

    match letter {
        Some(raw_letter) => {
            let letter = raw_letter.trim().to_lowercase();
            if letter.is_empty() {
                bail!("Indica una letra (a-z)");
            }
            let mut selected: Vec<&Entry> = entries
                .iter()
                .filter(|entry| entry.letter.eq_ignore_ascii_case(&letter))
                .collect();
            selected.sort_by_key(|entry| entry.id);
            if selected.is_empty() {
                bail!("No hay entradas para la letra \"{}\"", raw_letter.trim());
            }
            for entry in selected {
                println!("{}  {}", entry.id, entry.title);
            }
        }
        None => {
            if entries.is_empty() {
                bail!("No hay entradas en el índice");
            }
            let mut all: Vec<&Entry> = entries.iter().collect();
            all.sort_by(|a, b| a.letter.cmp(&b.letter).then(a.id.cmp(&b.id)));
            for entry in all {
                println!("{}  {}  {}", entry.letter, entry.id, entry.title);
            }
        }
    }
    Ok(())
}

/// Implementa `term editor [nombre]`.
pub fn choose_editor(home: &Path, editor_name: Option<&str>) -> Result<()> {
    editor::select_editor(home, editor_name)
}

fn prompt_value(prompt: &str, missing_message: &str) -> Result<String> {
    print!("{prompt}");
    io::stdout().flush().ok();
    let mut line = String::new();
    let read = io::stdin()
        .read_line(&mut line)
        .with_context(|| "No se pudo leer la entrada estándar")?;
    if read == 0 {
        bail!("{missing_message}");
    }
    Ok(line.trim_end_matches(['\n', '\r']).to_string())
}

/// Implementa `term new` con letra y archivo posicionales o con
/// `-l/--letter` y `-f/--file`. Si falta alguno, lo pide por terminal.
pub fn new_entry(home: &Path, letter_arg: Option<&str>, file_arg: Option<&str>) -> Result<()> {
    let letter_arg = match letter_arg {
        Some(value) => value.to_string(),
        None => prompt_value(
            "Letra (a-z): ",
            "Falta la letra: usa -l/--letter o indícala como primer argumento",
        )?,
    };
    let file_arg = match file_arg {
        Some(value) => value.to_string(),
        None => prompt_value(
            "Nombre del archivo: ",
            "Falta el nombre del archivo: usa -f/--file o indícalo como segundo argumento",
        )?,
    };
    let letter = validate_letter(&letter_arg)?;
    let file = normalize_file_name(&file_arg)?;
    let title = file
        .strip_suffix(".md")
        .expect("normalize_file_name siempre termina en .md")
        .to_string();
    if title.trim().is_empty() {
        bail!("El nombre del archivo no puede estar vacío");
    }

    let entries = index::load(home)?;
    if entries
        .iter()
        .any(|entry| entry.letter == letter && entry.file == file)
    {
        bail!("Ya existe una entrada en el índice para {letter}/{file}");
    }

    let path = paths::term_file(home, &letter, &file);
    if path.exists() {
        bail!("El archivo ya existe: {}", path.display());
    }

    let parent = path
        .parent()
        .expect("la ruta del término siempre tiene directorio padre");
    std::fs::create_dir_all(parent)
        .with_context(|| format!("No se pudo crear el directorio {}", parent.display()))?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .with_context(|| format!("No se pudo crear el archivo {}", path.display()))?;

    let timestamp = now();
    let entry = Entry {
        id: index::next_id(&entries),
        title,
        letter,
        file,
        aliases: Vec::new(),
        tags: Vec::new(),
        created_at: timestamp.clone(),
        updated_at: timestamp,
    };
    let id = entry.id;
    let mut updated_entries = entries;
    updated_entries.push(entry);

    if let Err(err) = index::save(home, &updated_entries) {
        // No dejar un archivo huérfano si falla el guardado del índice.
        let _ = std::fs::remove_file(&path);
        return Err(err);
    }

    println!("Creado: {} (id {})", path.display(), id);

    let editor = editor::ensure_editor(home)?;
    print!("Presiona Enter para editar con {editor}...");
    io::stdout().flush().ok();
    let mut line = String::new();
    let _ = io::stdin().read_line(&mut line);
    println!();

    editor::launch(&editor, &path)?;
    touch_entry(home, id)?;
    Ok(())
}

fn touch_entry(home: &Path, id: u64) -> Result<()> {
    let mut entries = index::load(home)?;
    if let Some(entry) = entries.iter_mut().find(|entry| entry.id == id) {
        entry.updated_at = now();
        index::save(home, &entries)?;
    }
    Ok(())
}

/// Implementa `term e <id>`.
pub fn edit_entry(home: &Path, id: u64) -> Result<()> {
    let entries = index::load(home)?;
    let Some(entry) = index::find_by_id(&entries, id) else {
        bail!("No existe la entrada con id {id}");
    };
    let path = paths::entry_file(home, entry);
    if !path.exists() {
        bail!(
            "No existe el archivo de la entrada {id}: {}",
            path.display()
        );
    }

    let editor = editor::ensure_editor(home)?;
    editor::launch(&editor, &path)?;
    touch_entry(home, id)?;
    Ok(())
}

/// Implementa `term remove <id>`: quita la entrada de `index.json` y borra su
/// archivo `.md`.
pub fn remove_entry(home: &Path, id: u64) -> Result<()> {
    let mut entries = index::load(home)?;
    let Some(position) = entries.iter().position(|entry| entry.id == id) else {
        bail!("No existe la entrada con id {id}");
    };
    let entry = entries.remove(position);
    let path = paths::entry_file(home, &entry);

    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(error).with_context(|| {
                format!(
                    "No se pudo borrar el archivo de la entrada {id}: {}",
                    path.display()
                )
            });
        }
    }

    index::save(home, &entries)?;
    println!("Eliminado: {} (id {})", path.display(), id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_letter_accepts_single_ascii_letter() {
        assert_eq!(validate_letter("R").unwrap(), "r");
        assert_eq!(validate_letter(" a ").unwrap(), "a");
        assert!(validate_letter("").is_err());
        assert!(validate_letter("ab").is_err());
        assert!(validate_letter("1").is_err());
        assert!(validate_letter("ñ").is_err());
    }

    #[test]
    fn normalize_file_name_appends_md_and_rejects_paths() {
        assert_eq!(normalize_file_name("Rust").unwrap(), "Rust.md");
        assert_eq!(normalize_file_name("Rust.md").unwrap(), "Rust.md");
        assert_eq!(normalize_file_name("Rust.MD").unwrap(), "Rust.md");
        assert_eq!(normalize_file_name("  Mi tema  ").unwrap(), "Mi tema.md");
        assert!(normalize_file_name("").is_err());
        assert!(normalize_file_name("   ").is_err());
        assert!(normalize_file_name(".md").is_err());
        assert!(normalize_file_name(".oculto").is_err());
        assert!(normalize_file_name("a/b.md").is_err());
        assert!(normalize_file_name("a\\b.md").is_err());
        assert!(normalize_file_name("../fuera.md").is_err());
        assert!(normalize_file_name("..").is_err());
    }
}
