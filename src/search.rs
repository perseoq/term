use std::path::Path;

use anyhow::{Result, bail};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::index::Entry;
use crate::paths;

/// Normaliza texto para comparar: minúsculas, sin acentos ni signos
/// diacríticos, y espacios colapsados a uno solo.
pub fn normalize(text: &str) -> String {
    let lowered = text.to_lowercase();
    let stripped: String = lowered
        .nfd()
        .filter(|character| !is_combining_mark(*character))
        .collect();
    stripped.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryMode {
    /// Búsqueda en título y alias.
    Normal(String),
    /// Búsqueda por subcadena en título, alias y contenido (`%...%`).
    Contains(String),
}

/// Interpreta la consulta: `%texto%` activa la búsqueda por contenido.
pub fn parse_query(raw: &str) -> Result<QueryMode> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("La consulta no puede estar vacía");
    }

    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() >= 2 && chars[0] == '%' && chars[chars.len() - 1] == '%' {
        let inner: String = chars[1..chars.len() - 1].iter().collect();
        let needle = inner.trim();
        if needle.is_empty() {
            bail!("La búsqueda por contenido (%...%) no puede estar vacía");
        }
        return Ok(QueryMode::Contains(needle.to_string()));
    }

    Ok(QueryMode::Normal(trimmed.to_string()))
}

/// Busca en título y alias. Las coincidencias exactas van primero y luego las
/// parciales (subcadena); dentro de cada grupo, ordenadas por id.
pub fn search_normal<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let needle = normalize(query);
    if needle.is_empty() {
        return Vec::new();
    }

    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by_key(|entry| entry.id);

    let mut exact: Vec<&Entry> = Vec::new();
    let mut partial: Vec<&Entry> = Vec::new();

    for entry in sorted {
        let title = normalize(&entry.title);
        let aliases: Vec<String> = entry.aliases.iter().map(|alias| normalize(alias)).collect();
        let is_exact = title == needle || aliases.iter().any(|alias| alias == &needle);
        let is_partial =
            title.contains(&needle) || aliases.iter().any(|alias| alias.contains(&needle));

        if is_exact {
            exact.push(entry);
        } else if is_partial {
            partial.push(entry);
        }
    }

    exact.extend(partial);
    exact
}

/// Busca `needle` como subcadena en título, alias y contenido. Las
/// coincidencias por título/alias van primero; luego las que solo aparecen en
/// el contenido. Dentro de cada grupo, ordenadas por id.
pub fn search_contains<'a, F>(entries: &'a [Entry], needle: &str, mut content: F) -> Vec<&'a Entry>
where
    F: FnMut(&Entry) -> Option<String>,
{
    let needle = normalize(needle);
    if needle.is_empty() {
        return Vec::new();
    }

    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by_key(|entry| entry.id);

    let mut by_title: Vec<&Entry> = Vec::new();
    let mut by_content: Vec<&Entry> = Vec::new();

    for entry in sorted {
        let title = normalize(&entry.title);
        let alias_hit = entry
            .aliases
            .iter()
            .any(|alias| normalize(alias).contains(&needle));
        if title.contains(&needle) || alias_hit {
            by_title.push(entry);
            continue;
        }

        if let Some(text) = content(entry)
            && normalize(&text).contains(&needle)
        {
            by_content.push(entry);
        }
    }

    by_title.extend(by_content);
    by_title
}

/// Lee el contenido markdown de una entrada; `None` si el archivo no existe o
/// no se puede leer.
pub fn read_content(home: &Path, entry: &Entry) -> Option<String> {
    std::fs::read_to_string(paths::entry_file(home, entry)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn entry(id: u64, title: &str, aliases: &[&str]) -> Entry {
        Entry {
            id,
            title: title.to_string(),
            letter: title
                .chars()
                .next()
                .unwrap_or('x')
                .to_lowercase()
                .to_string(),
            file: format!("{id}.md"),
            aliases: aliases.iter().map(|alias| alias.to_string()).collect(),
            tags: Vec::new(),
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn normalize_lowercases_strips_accents_and_collapses_spaces() {
        assert_eq!(normalize("  Rust   Básico "), "rust basico");
        assert_eq!(normalize("ÁRBOL ÑANDÚ"), "arbol nandu");
        assert_eq!(normalize("Sistema\tsuperior"), "sistema superior");
    }

    #[test]
    fn parse_query_detects_contains_mode() {
        assert_eq!(
            parse_query("%rust%").unwrap(),
            QueryMode::Contains("rust".to_string())
        );
        assert_eq!(
            parse_query("  % contiene %  ").unwrap(),
            QueryMode::Contains("contiene".to_string())
        );
        assert_eq!(
            parse_query("rust").unwrap(),
            QueryMode::Normal("rust".to_string())
        );
        assert_eq!(
            parse_query("%").unwrap(),
            QueryMode::Normal("%".to_string())
        );
        assert_eq!(
            parse_query("%rust").unwrap(),
            QueryMode::Normal("%rust".to_string())
        );
        assert!(parse_query("%%").is_err());
        assert!(parse_query("%   %").is_err());
        assert!(parse_query("   ").is_err());
    }

    #[test]
    fn search_normal_orders_exact_before_partial() {
        let entries = vec![
            entry(2, "Rust avanzado", &[]),
            entry(1, "Rust", &["rustlang"]),
            entry(3, "Python", &[]),
        ];

        let ids: Vec<u64> = search_normal(&entries, "rust")
            .iter()
            .map(|entry| entry.id)
            .collect();
        assert_eq!(ids, vec![1, 2]);
    }

    #[test]
    fn search_normal_ignores_case_and_accents() {
        let entries = vec![entry(1, "Árbol binario", &[]), entry(2, "Python", &[])];
        let ids: Vec<u64> = search_normal(&entries, "ARBOL")
            .iter()
            .map(|entry| entry.id)
            .collect();
        assert_eq!(ids, vec![1]);
    }

    #[test]
    fn search_normal_matches_aliases() {
        let entries = vec![
            entry(1, "Lenguaje de sistemas", &["rust", "rustlang"]),
            entry(2, "Rust", &[]),
        ];
        let ids: Vec<u64> = search_normal(&entries, "rust")
            .iter()
            .map(|entry| entry.id)
            .collect();
        // Empate exacto: ordena por id.
        assert_eq!(ids, vec![1, 2]);

        let ids: Vec<u64> = search_normal(&entries, "rustl")
            .iter()
            .map(|entry| entry.id)
            .collect();
        assert_eq!(ids, vec![1]);
    }

    #[test]
    fn search_normal_does_not_read_content() {
        let entries = vec![entry(1, "Rust", &[])];
        // La función ni siquiera recibe un lector de contenido.
        assert!(search_normal(&entries, "contiene").is_empty());
    }

    #[test]
    fn search_contains_puts_title_hits_before_content_hits() {
        let entries = vec![
            entry(4, "Otra cosa", &[]),
            entry(2, "Rust", &[]),
            entry(1, "Rust y más", &[]),
            entry(3, "Python", &["contiene"]),
            entry(5, "Vacío", &[]),
        ];
        let contents: HashMap<u64, &str> = HashMap::from([
            (1, "habla de contiene cosas"),
            (3, "también contiene"),
            (4, "aquí Contiene con mayúscula"),
            (5, "texto cualquiera"),
        ]);

        let ids: Vec<u64> = search_contains(&entries, "contiene", |entry| {
            contents.get(&entry.id).map(|text| text.to_string())
        })
        .iter()
        .map(|entry| entry.id)
        .collect();
        assert_eq!(ids, vec![3, 1, 4]);

        let ids: Vec<u64> = search_contains(&entries, "RUST", |_| None)
            .iter()
            .map(|entry| entry.id)
            .collect();
        assert_eq!(ids, vec![1, 2]);
    }

    #[test]
    fn search_contains_normalizes_accents_in_content() {
        let entries = vec![entry(1, "Uno", &[])];
        let ids: Vec<u64> =
            search_contains(&entries, "arbol", |_| Some("El árbol crece".to_string()))
                .iter()
                .map(|entry| entry.id)
                .collect();
        assert_eq!(ids, vec![1]);
    }
}
