use std::collections::HashMap;

/// Caracteres invisibles de ancho cero usados para codificar los marcadores
/// temporales de enlace. Se elige un delimitador que no aparezca en el
/// contenido original para no confundirlo con texto del usuario.
const BIT_ZERO: char = '\u{200B}'; // ZERO WIDTH SPACE
const BIT_ONE: char = '\u{200C}'; // ZERO WIDTH NON-JOINER
const DELIMITER_CANDIDATES: &[char] = &[
    '\u{2060}', // WORD JOINER
    '\u{2061}', // FUNCTION APPLICATION
    '\u{2062}', // INVISIBLE TIMES
    '\u{2063}', // INVISIBLE SEPARATOR
    '\u{2064}', // INVISIBLE PLUS
];

const OSC8_CLOSE: &str = "\x1b]8;;\x1b\\";

/// Contexto de enlaces de un documento: definiciones de referencia y destinos
/// de los enlaces encontrados, usados para insertar hipervínculos OSC 8.
#[derive(Debug)]
pub struct LinkContext {
    references: HashMap<String, String>,
    entries: Vec<String>,
    delimiter: char,
}

impl LinkContext {
    pub fn new(content: &str, references: HashMap<String, String>) -> Self {
        let delimiter = DELIMITER_CANDIDATES
            .iter()
            .copied()
            .find(|ch| !content.contains(*ch))
            .unwrap_or(DELIMITER_CANDIDATES[0]);
        Self {
            references,
            entries: Vec::new(),
            delimiter,
        }
    }

    pub fn references(&self) -> &HashMap<String, String> {
        &self.references
    }

    /// Envuelve `display` en un marcador temporal que luego se sustituirá por
    /// un hipervínculo OSC 8 hacia `target`.
    pub fn wrap_link(&mut self, display: &str, target: &str) -> String {
        let target = sanitize_target(target);
        if target.is_empty() {
            return display.to_string();
        }
        let index = self.entries.len();
        self.entries.push(target);
        let mut open = String::new();
        open.push(self.delimiter);
        for bit in format!("{index:b}").chars() {
            open.push(if bit == '0' { BIT_ZERO } else { BIT_ONE });
        }
        open.push(self.delimiter);
        let mut output =
            String::with_capacity(open.len() + display.len() + 2 * self.delimiter.len_utf8());
        output.push_str(&open);
        output.push_str(display);
        output.push(self.delimiter);
        output.push(self.delimiter);
        output
    }

    /// Reemplaza los marcadores temporales del texto renderizado por
    /// secuencias OSC 8. Si un enlace cruza un salto de línea, cada línea queda
    /// con su propio tramo de hipervínculo.
    pub fn apply(&self, rendered: &str) -> String {
        if self.entries.is_empty() {
            return rendered.to_string();
        }
        let mut output = String::with_capacity(rendered.len());
        let mut index = 0usize;
        while index < rendered.len() {
            let rest = &rendered[index..];
            if rest.starts_with(self.delimiter)
                && let Some(marker) = parse_marker(rest, self.delimiter)
            {
                match marker.kind {
                    MarkerKind::Close => output.push_str(OSC8_CLOSE),
                    MarkerKind::Open(entry) => {
                        if let Some(target) = self.entries.get(entry) {
                            output.push_str("\x1b]8;;");
                            output.push_str(target);
                            output.push_str("\x1b\\");
                        }
                    }
                }
                index += marker.consumed;
                continue;
            }
            let ch = rest.chars().next().expect("índice en límite de carácter");
            output.push(ch);
            index += ch.len_utf8();
        }
        output
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MarkerKind {
    Open(usize),
    Close,
}

#[derive(Debug, Clone, Copy)]
struct Marker {
    kind: MarkerKind,
    consumed: usize,
}

fn parse_marker(rest: &str, delimiter: char) -> Option<Marker> {
    let mut chars = rest.char_indices();
    let (_, first) = chars.next()?;
    if first != delimiter {
        return None;
    }
    let (second_idx, second) = chars.next()?;
    if second == delimiter {
        return Some(Marker {
            kind: MarkerKind::Close,
            consumed: second_idx + second.len_utf8(),
        });
    }
    if second != BIT_ZERO && second != BIT_ONE {
        return None;
    }
    let mut bits = String::new();
    bits.push(if second == BIT_ZERO { '0' } else { '1' });
    for (idx, ch) in chars {
        if ch == delimiter {
            let entry = usize::from_str_radix(&bits, 2).ok()?;
            return Some(Marker {
                kind: MarkerKind::Open(entry),
                consumed: idx + ch.len_utf8(),
            });
        }
        if ch != BIT_ZERO && ch != BIT_ONE {
            return None;
        }
        bits.push(if ch == BIT_ZERO { '0' } else { '1' });
    }
    None
}

/// Enlace Markdown ya resuelto (inline o por referencia).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedLink<'a> {
    pub label: &'a str,
    pub target: String,
    /// Bytes consumidos desde el `[` inicial inclusive.
    pub consumed: usize,
}

/// Enlace automático `<...>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoLink {
    pub display: String,
    pub target: String,
    /// Bytes consumidos desde el `<` inicial inclusive.
    pub consumed: usize,
}

/// Intenta parsear un enlace o imagen Markdown cuyo texto empieza en `[`.
/// Acepta enlaces inline `[texto](url)` y por referencia `[texto][ref]`,
/// `[texto][]` y `[texto]` si `referencias` contiene la definición.
pub fn parse_link_at<'a>(
    text: &'a str,
    references: &HashMap<String, String>,
) -> Option<ParsedLink<'a>> {
    let rest = text.strip_prefix('[')?;
    let close = find_closing_bracket(rest)?;
    let label = &rest[..close];
    let after = &rest[close + 1..];

    if let Some(after_paren) = after.strip_prefix('(') {
        let (target, consumed_inside) = parse_inline_destination(after_paren)?;
        return Some(ParsedLink {
            label,
            target,
            consumed: 1 + close + 1 + 1 + consumed_inside,
        });
    }

    if let Some(after_open) = after.strip_prefix('[') {
        let close2 = find_unescaped(after_open, ']')?;
        let raw_ref = &after_open[..close2];
        let normalized = if raw_ref.trim().is_empty() {
            normalize_label(label)
        } else {
            normalize_label(raw_ref)
        };
        let target = references.get(&normalized)?.clone();
        return Some(ParsedLink {
            label,
            target,
            consumed: 1 + close + 1 + 1 + close2 + 1,
        });
    }

    let normalized = normalize_label(label);
    let target = references.get(&normalized)?.clone();
    Some(ParsedLink {
        label,
        target,
        consumed: 1 + close + 1,
    })
}

/// Parsea un autolink `<https://...>`, `<mailto:...>` o `<correo@dominio>`.
pub fn parse_autolink(text: &str) -> Option<AutoLink> {
    let rest = text.strip_prefix('<')?;
    let close = rest.find('>')?;
    let inner = &rest[..close];
    if inner.is_empty()
        || inner
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control() || ch == '<')
    {
        return None;
    }
    let consumed = 1 + close + 1;
    if is_email(inner) && !inner.contains(':') {
        return Some(AutoLink {
            display: inner.to_string(),
            target: format!("mailto:{inner}"),
            consumed,
        });
    }
    let scheme_end = inner.find(':')?;
    let scheme = &inner[..scheme_end];
    let mut scheme_chars = scheme.chars();
    let first = scheme_chars.next()?;
    if !first.is_ascii_alphabetic()
        || !(2..=32).contains(&scheme.len())
        || !scheme_chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
    {
        return None;
    }
    let target = inner.to_string();
    let display = if scheme.eq_ignore_ascii_case("mailto") {
        visible_target(inner).to_string()
    } else {
        inner.to_string()
    };
    Some(AutoLink {
        display,
        target,
        consumed,
    })
}

/// Interpreta una línea de definición de referencia `[etiqueta]: url "título"`.
/// Devuelve la etiqueta normalizada y el destino sin escapes ni títulos.
pub fn parse_reference_definition(line: &str) -> Option<(String, String)> {
    let line = line.trim_end_matches(['\n', '\r']);
    let indent = line.chars().take_while(|ch| *ch == ' ').count();
    if indent > 3 {
        return None;
    }
    let rest = line[indent..].strip_prefix('[')?;
    let close = find_unescaped(rest, ']')?;
    let label = normalize_label(&rest[..close]);
    if label.is_empty() {
        return None;
    }
    let after_label = rest[close + 1..].strip_prefix(':')?;
    let destination_input = after_label.trim_start_matches([' ', '\t']);
    if destination_input.is_empty() {
        return None;
    }

    let (destination, remainder) = if let Some(after_angle) = destination_input.strip_prefix('<') {
        let close = find_unescaped(after_angle, '>')?;
        let dest = unescape_destination(&after_angle[..close]);
        if dest.is_empty() {
            return None;
        }
        (dest, &after_angle[close + 1..])
    } else {
        let end = destination_input
            .char_indices()
            .find(|(_, ch)| ch.is_whitespace())
            .map(|(idx, _)| idx)
            .unwrap_or(destination_input.len());
        let dest = unescape_destination(&destination_input[..end]);
        if dest.is_empty() {
            return None;
        }
        (dest, &destination_input[end..])
    };

    let remainder = remainder.trim();
    if remainder.is_empty()
        || parse_title(remainder).is_some_and(|(_, tail)| tail.trim().is_empty())
    {
        Some((label, destination))
    } else {
        None
    }
}

pub fn normalize_label(label: &str) -> String {
    let mut normalized = String::with_capacity(label.len());
    for (index, word) in label.split_whitespace().enumerate() {
        if index > 0 {
            normalized.push(' ');
        }
        normalized.extend(word.chars().flat_map(char::to_lowercase));
    }
    normalized
}

pub fn visible_target(target: &str) -> &str {
    match target.get(..7) {
        Some(prefix) if prefix.eq_ignore_ascii_case("mailto:") => &target[7..],
        _ => target,
    }
}

pub fn sanitize_target(target: &str) -> String {
    target.chars().filter(|ch| !ch.is_control()).collect()
}

fn find_closing_bracket(text: &str) -> Option<usize> {
    let mut depth = 1usize;
    let mut index = 0usize;
    while index < text.len() {
        let rest = &text[index..];
        let ch = rest.chars().next()?;
        match ch {
            '\\' => {
                index += 1;
                if let Some(next) = rest[1..].chars().next() {
                    index += next.len_utf8();
                }
            }
            '`' => {
                let run_len = rest.chars().take_while(|c| *c == '`').count();
                let run = "`".repeat(run_len);
                let after = index + run_len;
                if let Some(close_rel) = text[after..].find(&run) {
                    index = after + close_rel + run_len;
                } else {
                    index = after;
                }
            }
            '[' => {
                depth += 1;
                index += 1;
            }
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
                index += 1;
            }
            _ => index += ch.len_utf8(),
        }
    }
    None
}

fn find_unescaped(text: &str, needle: char) -> Option<usize> {
    let mut chars = text.char_indices();
    while let Some((idx, ch)) = chars.next() {
        if ch == '\\' {
            chars.next();
            continue;
        }
        if ch == needle {
            return Some(idx);
        }
    }
    None
}

fn unescape_destination(destination: &str) -> String {
    let mut output = String::with_capacity(destination.len());
    let mut chars = destination.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                output.push(next);
            } else {
                output.push(ch);
            }
        } else {
            output.push(ch);
        }
    }
    output
}

/// Parsea el destino y las partes opcionales de un enlace inline que empieza
/// justo después de `(`. Devuelve el destino y cuántos bytes se consumieron
/// hasta el `)` de cierre inclusive.
fn parse_inline_destination(input: &str) -> Option<(String, usize)> {
    let start = input.trim_start_matches([' ', '\t']);
    let leading = input.len() - start.len();
    let (destination, cursor) = parse_inline_destination_head(start)?;
    let mut pos = cursor;
    while start[pos..].starts_with([' ', '\t']) {
        pos += 1;
    }
    let had_space = pos > cursor;
    if start[pos..].starts_with(')') {
        return Some((destination, leading + pos + 1));
    }
    if !had_space {
        return None;
    }
    let (_, after_title) = parse_title(&start[pos..])?;
    let tail = after_title.trim_start_matches([' ', '\t']);
    let after_close = tail.strip_prefix(')')?;
    let consumed = leading + (start.len() - after_close.len());
    Some((destination, consumed))
}

/// Parsea solo el destino de un enlace inline y devuelve cuántos bytes de
/// `start` ocupa, dejando el resto (título y `)`) para el llamador.
fn parse_inline_destination_head(start: &str) -> Option<(String, usize)> {
    if let Some(after_angle) = start.strip_prefix('<') {
        let close = find_unescaped(after_angle, '>')?;
        let inner = &after_angle[..close];
        if inner.chars().any(char::is_control) {
            return None;
        }
        let destination = unescape_destination(inner);
        return Some((destination, 1 + close + 1));
    }

    let mut destination = String::new();
    let mut depth = 0usize;
    let mut escaped = false;
    for (idx, ch) in start.char_indices() {
        if escaped {
            destination.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '(' => {
                depth += 1;
                destination.push(ch);
            }
            ')' => {
                if depth == 0 {
                    return Some((destination, idx));
                }
                depth -= 1;
                destination.push(ch);
            }
            ch if ch.is_whitespace() && depth == 0 => {
                return Some((destination, idx));
            }
            ch if ch.is_control() => return None,
            _ => destination.push(ch),
        }
    }
    Some((destination, start.len()))
}

fn parse_title(text: &str) -> Option<(String, &str)> {
    let mut chars = text.char_indices();
    let (_, open) = chars.next()?;
    let close = match open {
        '"' => '"',
        '\'' => '\'',
        '(' => ')',
        _ => return None,
    };
    let content_start = open.len_utf8();
    let mut escaped = false;
    for (idx, ch) in text[content_start..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == close {
            let content = &text[content_start..content_start + idx];
            let rest = &text[content_start + idx + ch.len_utf8()..];
            return Some((content.to_string(), rest));
        }
    }
    None
}

fn is_email(text: &str) -> bool {
    let Some((local, domain)) = text.split_once('@') else {
        return false;
    };
    if local.is_empty()
        || domain.is_empty()
        || domain.contains('@')
        || !local.chars().all(|ch| {
            ch.is_ascii_alphanumeric()
                || matches!(
                    ch,
                    '.' | '!'
                        | '#'
                        | '$'
                        | '%'
                        | '&'
                        | '\''
                        | '*'
                        | '+'
                        | '/'
                        | '='
                        | '?'
                        | '^'
                        | '_'
                        | '`'
                        | '{'
                        | '|'
                        | '}'
                        | '~'
                        | '-'
                )
        })
    {
        return false;
    }
    let labels: Vec<&str> = domain.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refs(items: &[(&str, &str)]) -> HashMap<String, String> {
        items
            .iter()
            .map(|(label, target)| (normalize_label(label), target.to_string()))
            .collect()
    }

    #[test]
    fn parses_inline_link_with_title_and_parentheses_in_url() {
        let parsed = parse_link_at(
            "[Wiki](https://es.wikipedia.org/wiki/Rust_(lenguaje) \"Rust\") resto",
            &HashMap::new(),
        )
        .unwrap();
        assert_eq!(parsed.label, "Wiki");
        assert_eq!(
            parsed.target,
            "https://es.wikipedia.org/wiki/Rust_(lenguaje)"
        );
        assert_eq!(
            &"[Wiki](https://es.wikipedia.org/wiki/Rust_(lenguaje) \"Rust\") resto"
                [parsed.consumed..],
            " resto"
        );
    }

    #[test]
    fn parses_reference_variants() {
        let map = refs(&[("Docs", "https://example.com/docs")]);
        let full = parse_link_at("[ver][docs]", &map).unwrap();
        assert_eq!(full.label, "ver");
        assert_eq!(full.target, "https://example.com/docs");
        assert_eq!(&"[ver][docs]"[full.consumed..], "");

        let collapsed = parse_link_at("[Docs][]", &map).unwrap();
        assert_eq!(collapsed.target, "https://example.com/docs");

        let shortcut = parse_link_at("[Docs] tail", &map).unwrap();
        assert_eq!(shortcut.target, "https://example.com/docs");
        assert_eq!(&"[Docs] tail"[shortcut.consumed..], " tail");

        assert!(parse_link_at("[Otra][docs]", &HashMap::new()).is_none());
    }

    #[test]
    fn parses_reference_definitions() {
        assert_eq!(
            parse_reference_definition("[docs]: https://example.com/docs \"Título\"\n"),
            Some(("docs".to_string(), "https://example.com/docs".to_string()))
        );
        assert_eq!(
            parse_reference_definition("  [Mi  Ref]: <https://example.com/a b> 't'\r\n"),
            Some(("mi ref".to_string(), "https://example.com/a b".to_string()))
        );
        assert!(parse_reference_definition("[x]: https://example.com no-es-titulo\n").is_none());
        assert!(parse_reference_definition("    [x]: https://example.com\n").is_none());
    }

    #[test]
    fn parses_url_and_email_autolinks() {
        let url = parse_autolink("<https://example.com/a?b=1> más").unwrap();
        assert_eq!(url.display, "https://example.com/a?b=1");
        assert_eq!(url.target, "https://example.com/a?b=1");

        let email = parse_autolink("<ana@example.com>").unwrap();
        assert_eq!(email.display, "ana@example.com");
        assert_eq!(email.target, "mailto:ana@example.com");

        let explicit = parse_autolink("<mailto:ana@example.com>").unwrap();
        assert_eq!(explicit.display, "ana@example.com");
        assert_eq!(explicit.target, "mailto:ana@example.com");

        assert!(parse_autolink("<span>").is_none());
    }

    #[test]
    fn inserts_and_applies_osc8_markers() {
        let mut ctx = LinkContext::new("texto", HashMap::new());
        let wrapped = ctx.wrap_link("Rust (https://rust-lang.org)", "https://rust-lang.org");
        let rendered = format!("Antes {wrapped} después.\n");
        let output = ctx.apply(&rendered);
        assert!(output.contains(
            "Antes \x1b]8;;https://rust-lang.org\x1b\\Rust (https://rust-lang.org)\x1b]8;;\x1b\\ después."
        ));
        assert!(!output.contains(ctx.delimiter));
        assert!(!output.contains(BIT_ZERO));
        assert!(!output.contains(BIT_ONE));
    }

    #[test]
    fn strips_control_characters_from_targets() {
        let mut ctx = LinkContext::new("", HashMap::new());
        let wrapped = ctx.wrap_link("peligro", "https://example.com/\x1b]8;;x");
        let output = ctx.apply(&wrapped);
        assert_eq!(
            output,
            "\x1b]8;;https://example.com/]8;;x\x1b\\peligro\x1b]8;;\x1b\\"
        );
    }
}
