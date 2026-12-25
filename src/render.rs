use std::collections::HashMap;
use std::io::{self, IsTerminal, Write};

use anyhow::Result;
use termimad::{Alignment, FmtLine, FmtText, MadSkin};

use crate::links::{self, LinkContext};
use crate::math;
use crate::mermaid;

/// Imprime markdown. Si `raw` es verdadero o la salida no es una terminal,
/// escribe el markdown tal cual; si no, lo renderiza con estilos ANSI,
/// alineado a la izquierda, con soporte para matemáticas y Mermaid.
pub fn print_markdown(content: &str, raw: bool) -> Result<()> {
    let stdout = io::stdout();
    if raw || !stdout.is_terminal() {
        let mut out = stdout.lock();
        out.write_all(content.as_bytes())?;
        out.flush()?;
        return Ok(());
    }

    let (cols, _) = termimad::terminal_size();
    let width = if cols == 0 { 80 } else { cols as usize };
    let (text, warnings) = render_ansi(content, width);
    for warning in warnings {
        eprintln!("Aviso: {warning}");
    }

    let mut out = stdout.lock();
    out.write_all(text.as_bytes())?;
    out.flush()?;
    Ok(())
}

fn build_skin() -> MadSkin {
    let mut skin = MadSkin::default();
    skin.paragraph.align = Alignment::Left;
    skin.code_block.align = Alignment::Left;
    skin.table.align = Alignment::Left;
    for header in &mut skin.headers {
        header.align = Alignment::Left;
    }
    skin
}

/// Fuerza todas las celdas de tabla (incluida la cabecera) a la izquierda,
/// ignorando alineaciones `:---:` o `---:` del markdown.
fn force_tables_left(formatted: &mut FmtText) {
    for line in &mut formatted.lines {
        match line {
            FmtLine::TableRow(row) => {
                for cell in &mut row.cells {
                    if let Some(spacing) = cell.spacing.as_mut() {
                        spacing.align = Alignment::Left;
                    }
                }
            }
            FmtLine::TableRule(rule) => {
                rule.aligns.fill(Alignment::Left);
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    Markdown(String),
    Mermaid(String),
    DisplayMath(String),
}

/// Convierte markdown a texto con estilos ANSI listo para imprimir en una
/// terminal de ancho `width`, junto con avisos no fatales.
pub fn render_ansi(content: &str, width: usize) -> (String, Vec<String>) {
    let width = if width == 0 { 80 } else { width };
    let skin = build_skin();
    let segments = split_segments(content);
    let references = collect_references(&segments);
    let mut link_ctx = LinkContext::new(content, references);
    let mut output = String::new();
    let mut warnings = Vec::new();

    for segment in segments {
        match segment {
            Segment::Markdown(chunk) => {
                let processed = preprocess_markdown(&chunk, &mut link_ctx);
                let mut formatted = FmtText::from(&skin, &processed, Some(width));
                force_tables_left(&mut formatted);
                output.push_str(&formatted.to_string());
            }
            Segment::Mermaid(source) => match mermaid::render_diagram(&source, width) {
                Ok(diagram) => append_preformatted(&mut output, &diagram),
                Err(error) => {
                    warnings.push(format!(
                        "no se pudo renderizar el diagrama Mermaid ({error}); se muestra el código"
                    ));
                    let fallback = format!("```mermaid\n{}\n```\n", source.trim_end_matches('\n'));
                    let mut formatted = FmtText::from(&skin, &fallback, Some(width));
                    force_tables_left(&mut formatted);
                    output.push_str(&formatted.to_string());
                }
            },
            Segment::DisplayMath(latex) => {
                let rendered = math::render_display(&latex);
                if rendered.trim().is_empty() {
                    let fallback = format!("```\n{}\n```\n", latex.trim_end_matches('\n'));
                    let mut formatted = FmtText::from(&skin, &fallback, Some(width));
                    force_tables_left(&mut formatted);
                    output.push_str(&formatted.to_string());
                } else {
                    append_preformatted(&mut output, &rendered);
                }
            }
        }
    }

    (link_ctx.apply(&output), warnings)
}

fn append_preformatted(output: &mut String, block: &str) {
    let block = block.trim_end_matches('\n');
    if block.is_empty() {
        return;
    }
    output.push_str(block);
    output.push('\n');
}

#[derive(Debug, Clone, Copy)]
struct Fence {
    marker: char,
    len: usize,
}

fn parse_opening_fence(line: &str) -> Option<(Fence, String)> {
    let trimmed = line.trim_start_matches(' ');
    let marker = trimmed.chars().next()?;
    if marker != '`' && marker != '~' {
        return None;
    }
    let len = trimmed.chars().take_while(|ch| *ch == marker).count();
    if len < 3 {
        return None;
    }
    let info = &trimmed[len..];
    // Un fence de backticks no puede tener backticks en el info string.
    if marker == '`' && info.contains('`') {
        return None;
    }
    Some((Fence { marker, len }, info.trim().to_string()))
}

fn is_closing_fence(line: &str, fence: Fence) -> bool {
    let trimmed = line.trim();
    let count = trimmed.chars().take_while(|ch| *ch == fence.marker).count();
    count >= fence.len && trimmed.chars().skip(count).all(char::is_whitespace)
}

fn is_mermaid_info(info: &str) -> bool {
    let first = info.split_whitespace().next().unwrap_or("");
    let normalized = first.trim_matches(|ch| matches!(ch, '{' | '}' | '.'));
    normalized.eq_ignore_ascii_case("mermaid")
}

fn find_closing_fence(lines: &[&str], start: usize, fence: Fence) -> Option<usize> {
    lines
        .iter()
        .enumerate()
        .skip(start)
        .find(|(_, line)| is_closing_fence(line, fence))
        .map(|(offset, _)| offset)
}

fn flush_markdown(segments: &mut Vec<Segment>, buffer: &mut String) {
    if !buffer.is_empty() {
        segments.push(Segment::Markdown(std::mem::take(buffer)));
    }
}

/// Separa el markdown en segmentos: texto markdown normal, bloques Mermaid y
/// matemáticas en modo display (`$$...$$`, `\[...\]` o entornos sueltos).
fn split_segments(content: &str) -> Vec<Segment> {
    let lines: Vec<&str> = content.split_inclusive('\n').collect();
    let mut segments = Vec::new();
    let mut markdown = String::new();
    let mut plain_fence: Option<Fence> = None;
    let mut index = 0usize;

    while index < lines.len() {
        let line = lines[index];

        if let Some(fence) = plain_fence {
            markdown.push_str(line);
            if is_closing_fence(line, fence) {
                plain_fence = None;
            }
            index += 1;
            continue;
        }

        if let Some((fence, info)) = parse_opening_fence(line) {
            if is_mermaid_info(&info) {
                if let Some(close) = find_closing_fence(&lines, index + 1, fence) {
                    flush_markdown(&mut segments, &mut markdown);
                    let body: String = lines[index + 1..close].concat();
                    segments.push(Segment::Mermaid(body.trim_end_matches('\n').to_string()));
                    index = close + 1;
                    continue;
                }
                // Fence mermaid sin cerrar: se trata como bloque de código normal.
                plain_fence = Some(fence);
                markdown.push_str(line);
                index += 1;
                continue;
            }
            plain_fence = Some(fence);
            markdown.push_str(line);
            index += 1;
            continue;
        }

        if let Some((latex, next)) = parse_display_math(&lines, index) {
            flush_markdown(&mut segments, &mut markdown);
            segments.push(Segment::DisplayMath(latex));
            index = next;
            continue;
        }

        if let Some((latex, next)) = parse_bare_math_env(&lines, index) {
            flush_markdown(&mut segments, &mut markdown);
            segments.push(Segment::DisplayMath(latex));
            index = next;
            continue;
        }

        markdown.push_str(line);
        index += 1;
    }

    flush_markdown(&mut segments, &mut markdown);
    segments
}

/// Recoge las definiciones de referencia `[etiqueta]: url` de todos los
/// segmentos markdown (ignorando bloques de código). La primera definición de
/// una etiqueta es la que prevalece.
fn collect_references(segments: &[Segment]) -> HashMap<String, String> {
    let mut references = HashMap::new();
    for segment in segments {
        let Segment::Markdown(chunk) = segment else {
            continue;
        };
        let mut fence: Option<Fence> = None;
        for line in chunk.split_inclusive('\n') {
            if let Some(active) = fence {
                if is_closing_fence(line, active) {
                    fence = None;
                }
                continue;
            }
            if let Some((opened, _)) = parse_opening_fence(line) {
                fence = Some(opened);
                continue;
            }
            if let Some((label, target)) = links::parse_reference_definition(line) {
                references.entry(label).or_insert(target);
            }
        }
    }
    references
}

fn parse_display_math(lines: &[&str], start: usize) -> Option<(String, usize)> {
    let first = lines[start].trim_start();
    if let Some(after) = first.strip_prefix("$$") {
        return collect_display(lines, start, after, "$$");
    }
    if let Some(after) = first.strip_prefix("\\[") {
        return collect_display(lines, start, after, "\\]");
    }
    None
}

fn collect_display(
    lines: &[&str],
    start: usize,
    after_open: &str,
    close: &str,
) -> Option<(String, usize)> {
    if let Some(pos) = after_open.find(close) {
        let content = &after_open[..pos];
        let rest = &after_open[pos + close.len()..];
        if rest.trim().is_empty() && !content.trim().is_empty() {
            return Some((content.trim().to_string(), start + 1));
        }
        return None;
    }

    let mut body = String::new();
    if !after_open.trim().is_empty() {
        body.push_str(after_open);
        body.push('\n');
    }
    for (offset, line) in lines[start + 1..].iter().enumerate() {
        if let Some(pos) = line.find(close) {
            let before = &line[..pos];
            let rest = &line[pos + close.len()..];
            if !rest.trim().is_empty() {
                return None;
            }
            body.push_str(before);
            let content = body.trim();
            if content.is_empty() {
                return None;
            }
            return Some((content.to_string(), start + offset + 2));
        }
        body.push_str(line);
    }
    None
}

fn parse_bare_math_env(lines: &[&str], start: usize) -> Option<(String, usize)> {
    let first = lines[start].trim_start();
    let rest = first.strip_prefix("\\begin{")?;
    let close_brace = rest.find('}')?;
    let env = &rest[..close_brace];
    if !math::is_known_display_env(env) {
        return None;
    }
    let end_marker = format!("\\end{{{env}}}");
    if let Some(pos) = first.find(&end_marker) {
        let after = &first[pos + end_marker.len()..];
        if after.trim().is_empty() {
            return Some((first.trim().to_string(), start + 1));
        }
        return None;
    }
    let mut body = String::from(lines[start]);
    for (offset, line) in lines[start + 1..].iter().enumerate() {
        if let Some(pos) = line.find(&end_marker) {
            let after = &line[pos + end_marker.len()..];
            if !after.trim().is_empty() {
                return None;
            }
            body.push_str(line);
            return Some((body.trim().to_string(), start + offset + 2));
        }
        body.push_str(line);
    }
    None
}

/// Preprocesa un bloque markdown: quita definiciones de referencia, reemplaza
/// matemáticas inline, enlaces e imágenes, y respeta bloques de código e
/// inline code.
fn preprocess_markdown(markdown: &str, ctx: &mut LinkContext) -> String {
    let mut output = String::with_capacity(markdown.len());
    let mut fence: Option<Fence> = None;

    for line in markdown.split_inclusive('\n') {
        if let Some(active) = fence {
            output.push_str(line);
            if is_closing_fence(line, active) {
                fence = None;
            }
            continue;
        }
        if let Some((opened, _)) = parse_opening_fence(line) {
            fence = Some(opened);
            output.push_str(line);
            continue;
        }
        if links::parse_reference_definition(line).is_some() {
            continue;
        }
        output.push_str(&replace_inline_markdown(line, ctx, true));
    }

    output
}

fn render_link(ctx: &mut LinkContext, label: &str, target: &str) -> String {
    let target = links::sanitize_target(target);
    let processed_label = replace_inline_markdown(label, ctx, false);
    let display_label = processed_label.trim();
    if target.is_empty() {
        return display_label.to_string();
    }
    let visible = links::visible_target(&target);
    let display = if display_label.is_empty() {
        visible.to_string()
    } else if display_label == visible || display_label == target {
        display_label.to_string()
    } else {
        format!("{display_label} ({visible})")
    };
    ctx.wrap_link(&display, &target)
}

fn replace_inline_markdown(line: &str, ctx: &mut LinkContext, allow_links: bool) -> String {
    let mut output = String::with_capacity(line.len());
    let mut index = 0usize;

    while index < line.len() {
        let rest = &line[index..];
        let ch = rest.chars().next().expect("index en límite de carácter");

        match ch {
            '`' => {
                let run_len = rest.chars().take_while(|c| *c == '`').count();
                let run = "`".repeat(run_len);
                let after = index + run_len;
                if let Some(close_rel) = line[after..].find(&run) {
                    let end = after + close_rel + run_len;
                    output.push_str(&line[index..end]);
                    index = end;
                } else {
                    output.push_str(&run);
                    index = after;
                }
            }
            '\\' => {
                if let Some(after_open) = rest.strip_prefix("\\(") {
                    if let Some(close_rel) = after_open.find("\\)") {
                        let content = &after_open[..close_rel];
                        let end_rel = 2 + close_rel + 2;
                        match render_inline_span(content) {
                            Some(rendered) => output.push_str(&rendered),
                            None => output.push_str(&rest[..end_rel]),
                        }
                        index += end_rel;
                    } else {
                        output.push_str("\\(");
                        index += 2;
                    }
                } else {
                    // Secuencia escapada: se copia tal cual.
                    let end = if let Some(next) = rest[1..].chars().next() {
                        1 + next.len_utf8()
                    } else {
                        1
                    };
                    output.push_str(&rest[..end]);
                    index += end;
                }
            }
            '$' => {
                if let Some(after_open) = rest.strip_prefix("$$") {
                    if let Some(close_rel) = after_open.find("$$") {
                        let content = &after_open[..close_rel];
                        let end_rel = 2 + close_rel + 2;
                        match render_inline_span(content) {
                            Some(rendered) => output.push_str(&rendered),
                            None => output.push_str(&rest[..end_rel]),
                        }
                        index += end_rel;
                    } else {
                        output.push_str("$$");
                        index += 2;
                    }
                } else if let Some(close_rel) = find_single_dollar_close(&rest[1..]) {
                    let content = &rest[1..1 + close_rel];
                    let end_rel = 1 + close_rel + 1;
                    match render_inline_span(content) {
                        Some(rendered) => output.push_str(&rendered),
                        None => output.push_str(&rest[..end_rel]),
                    }
                    index += end_rel;
                } else {
                    output.push('$');
                    index += 1;
                }
            }
            '!' if allow_links && rest.starts_with("![") => {
                if let Some(link) = links::parse_link_at(&rest[1..], ctx.references()) {
                    output.push_str(&render_link(ctx, link.label, &link.target));
                    index += 1 + link.consumed;
                } else {
                    output.push('!');
                    index += 1;
                }
            }
            '[' if allow_links => {
                if let Some(link) = links::parse_link_at(rest, ctx.references()) {
                    output.push_str(&render_link(ctx, link.label, &link.target));
                    index += link.consumed;
                } else {
                    output.push('[');
                    index += 1;
                }
            }
            '<' if allow_links => {
                if let Some(auto) = links::parse_autolink(rest) {
                    output.push_str(&ctx.wrap_link(&auto.display, &auto.target));
                    index += auto.consumed;
                } else {
                    output.push('<');
                    index += 1;
                }
            }
            _ => {
                output.push(ch);
                index += ch.len_utf8();
            }
        }
    }

    output
}

/// Encuentra el `$` de cierre para un `$` de apertura ya consumido.
/// `text` es todo lo que sigue al `$` de apertura en la misma línea.
///
/// Heurística tipo MathJax: no acepta contenido vacío ni que empiece o termine
/// en espacio, y evita confundir precios como `$5+$10`.
fn find_single_dollar_close(text: &str) -> Option<usize> {
    let first = text.chars().next()?;
    if first == '$' || first.is_whitespace() {
        return None;
    }

    let mut chars = text.char_indices();
    while let Some((idx, ch)) = chars.next() {
        if ch == '\n' {
            return None;
        }
        if ch == '\\' {
            // Saltar el carácter escapado.
            chars.next();
            continue;
        }
        if ch != '$' {
            continue;
        }

        let content = &text[..idx];
        if content.is_empty() || content.ends_with(char::is_whitespace) {
            return None;
        }
        if text[idx + 1..].starts_with('$') {
            // Forma parte de un `$$`; no es un cierre simple.
            chars.next();
            continue;
        }
        let after = &text[idx + 1..];
        let opens_with_digit = content.chars().next().is_some_and(|c| c.is_ascii_digit());
        let closes_before_digit = after.chars().next().is_some_and(|c| c.is_ascii_digit());
        if opens_with_digit && closes_before_digit {
            return None;
        }
        return Some(idx);
    }
    None
}

fn render_inline_span(content: &str) -> Option<String> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return None;
    }
    let rendered = math::render_inline(trimmed)?;
    if rendered.is_empty() || rendered.contains('\n') {
        return None;
    }
    Some(rendered)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip_ansi(input: &str) -> String {
        let mut output = String::new();
        let mut chars = input.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch != '\x1b' {
                output.push(ch);
                continue;
            }
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some('\\') => {
                    chars.next();
                }
                _ => {}
            }
        }
        output
    }

    fn render_plain(markdown: &str) -> String {
        let (output, _) = render_ansi(markdown, 80);
        strip_ansi(&output)
    }

    #[test]
    fn headings_and_text_are_left_aligned() {
        let plain = render_plain("# Título\n\n## Subtítulo\n\nTexto normal.\n");
        let lines: Vec<&str> = plain.lines().collect();
        assert_eq!(lines[0], "Título");
        assert!(lines.contains(&"Subtítulo"), "salida:\n{plain}");
        assert!(lines.contains(&"Texto normal."), "salida:\n{plain}");
    }

    #[test]
    fn tables_are_fully_left_aligned() {
        let markdown = "| N | V |\n|:---:|:---:|\n| Nombre | Valor |\n| uno | 1 |\n";
        let plain = render_plain(markdown);
        let lines: Vec<&str> = plain.lines().collect();
        assert!(
            lines.iter().any(|l| l.starts_with("│N")),
            "salida:\n{plain}"
        );
        assert!(
            lines.iter().any(|l| l.starts_with("│Nombre")),
            "salida:\n{plain}"
        );
        assert!(
            lines.iter().any(|l| l.starts_with("│uno")),
            "salida:\n{plain}"
        );
        assert!(
            !plain.contains("  N "),
            "la cabecera no debe estar centrada:\n{plain}"
        );
    }

    #[test]
    fn display_math_is_rendered_left_aligned() {
        let markdown = "Antes.\n\n$$\n\\frac{a}{b}\n$$\n\nDespués.\n";
        let plain = render_plain(markdown);
        assert!(plain.contains("Antes."), "salida:\n{plain}");
        assert!(plain.contains("\n a\n───\n b\n"), "salida:\n{plain}");
        assert!(plain.contains("Después."), "salida:\n{plain}");
    }

    #[test]
    fn display_math_brackets_and_single_line() {
        let plain = render_plain("\\[\nx^2 + y^2 = z^2\n\\]\n");
        assert!(plain.contains("x² + y² = z²"), "salida:\n{plain}");

        let plain = render_plain("$$E = mc^2$$\n");
        assert!(plain.contains("E = mc²"), "salida:\n{plain}");
    }

    #[test]
    fn aligned_math_is_rendered_by_rows() {
        let markdown = "$$\n\\begin{aligned}\na &= b \\\\\nc &= d\n\\end{aligned}\n$$\n";
        let plain = render_plain(markdown);
        let lines: Vec<&str> = plain.lines().collect();
        assert!(lines.contains(&"a   = b"), "salida:\n{plain}");
        assert!(lines.contains(&"c   = d"), "salida:\n{plain}");
    }

    #[test]
    fn bare_math_environment_is_rendered() {
        let plain = render_plain("\\begin{equation}\nE = mc^2\n\\end{equation}\n");
        assert!(plain.contains("E = mc²"), "salida:\n{plain}");
    }

    #[test]
    fn inline_math_is_rendered() {
        let plain = render_plain("La fórmula $x^2 + y^2 = z^2$ y $\\frac{a}{b}$.\n");
        assert!(
            plain.contains("La fórmula x² + y² = z² y a/b."),
            "salida:\n{plain}"
        );

        let plain = render_plain("También \\(\\alpha + \\beta\\) funciona.\n");
        assert!(
            plain.contains("También α + β funciona."),
            "salida:\n{plain}"
        );
    }

    #[test]
    fn code_spans_and_code_blocks_are_not_touched() {
        let markdown = "`$x^2$` y `\\(\\alpha\\)`\n\n```sh\necho $x^2$\n```\n\n$y^2$\n";
        let plain = render_plain(markdown);
        assert!(plain.contains("$x^2$"), "salida:\n{plain}");
        assert!(plain.contains("\\(\\alpha\\)"), "salida:\n{plain}");
        assert!(plain.contains("echo $x^2$"), "salida:\n{plain}");
        assert!(plain.contains("y²"), "salida:\n{plain}");
    }

    #[test]
    fn currency_dollars_are_not_math() {
        let plain = render_plain("Cuesta $5 y $10 en total.\n");
        assert!(
            plain.contains("Cuesta $5 y $10 en total."),
            "salida:\n{plain}"
        );

        let plain = render_plain("Precio: $5+$10.\n");
        assert!(plain.contains("Precio: $5+$10."), "salida:\n{plain}");
    }

    #[test]
    fn mermaid_fence_is_rendered() {
        let markdown = "```mermaid\ngraph LR; A[Build] --> B[Test] --> C[Deploy]\n```\n";
        let (raw_output, warnings) = render_ansi(markdown, 80);
        assert!(warnings.is_empty(), "avisos: {warnings:?}");
        let plain = strip_ansi(&raw_output);
        assert!(plain.contains("Build"), "salida:\n{plain}");
        assert!(plain.contains("Deploy"), "salida:\n{plain}");
        assert!(plain.contains('┌'), "salida:\n{plain}");
        assert!(plain.contains('▸'), "salida:\n{plain}");
        assert!(!plain.contains("graph LR"), "salida:\n{plain}");
    }

    #[test]
    fn invalid_mermaid_falls_back_to_code_with_warning() {
        let markdown =
            "```mermaid\nclassDiagram\nclass Animal\nAnimal : +int edad\nAnimal <|-- Perro\n```\n";
        let (raw_output, warnings) = render_ansi(markdown, 80);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("Mermaid"), "avisos: {warnings:?}");
        let plain = strip_ansi(&raw_output);
        assert!(plain.contains("classDiagram"), "salida:\n{plain}");
        assert!(plain.contains("Animal"), "salida:\n{plain}");
    }

    #[test]
    fn other_code_fences_are_not_interpreted_as_mermaid_or_math() {
        let markdown = "```text\n$x^2$ y $$z^2$$\n```\n";
        let plain = render_plain(markdown);
        assert!(plain.contains("$x^2$ y $$z^2$$"), "salida:\n{plain}");
    }

    #[test]
    fn inline_math_inside_table_cells_is_rendered_left() {
        let markdown = "| Fórmula | Valor |\n|---|---|\n| $x^2$ | 1 |\n";
        let plain = render_plain(markdown);
        assert!(plain.contains("│x²"), "salida:\n{plain}");
    }

    #[test]
    fn links_show_visible_url_and_osc8_hyperlink() {
        let markdown = "Visita [Rust](https://www.rust-lang.org) ahora.\n";
        let (raw, warnings) = render_ansi(markdown, 80);
        assert!(warnings.is_empty());
        let plain = strip_ansi(&raw);
        assert_eq!(
            plain.trim_end(),
            "Visita Rust (https://www.rust-lang.org) ahora."
        );
        let open = "\x1b]8;;https://www.rust-lang.org\x1b\\";
        let close = "\x1b]8;;\x1b\\";
        let open_pos = raw.find(open).expect("falta OSC 8 de apertura");
        let label_pos = raw.find("Rust").unwrap();
        let close_pos = raw.find(close).expect("falta OSC 8 de cierre");
        assert!(
            open_pos < label_pos && label_pos < close_pos,
            "raw: {raw:?}"
        );
        assert!(!raw.contains('\u{2060}') && !raw.contains('\u{200B}'));
    }

    #[test]
    fn images_are_rendered_as_links_to_the_image() {
        let markdown = "![logo](https://example.com/logo.png)\n";
        let (raw, _) = render_ansi(markdown, 80);
        let plain = strip_ansi(&raw);
        assert_eq!(plain.trim_end(), "logo (https://example.com/logo.png)");
        assert!(raw.contains("\x1b]8;;https://example.com/logo.png\x1b\\"));
        assert!(!plain.contains("!["), "salida:\n{plain}");

        let empty_alt = render_plain("![](https://example.com/foto.png)\n");
        assert_eq!(empty_alt.trim_end(), "https://example.com/foto.png");
    }

    #[test]
    fn reference_links_and_images_resolve_and_definitions_are_hidden() {
        let markdown = "Ver [Docs][docs], [docs][] y [Docs], también ![foto][img].\n\n[docs]: https://example.com/docs \"Docs\"\n[img]: https://example.com/foto.png\n";
        let (raw, _) = render_ansi(markdown, 200);
        let plain = strip_ansi(&raw);
        assert!(
            plain.contains(
                "Ver Docs (https://example.com/docs), docs (https://example.com/docs) y Docs (https://example.com/docs), también foto (https://example.com/foto.png)."
            ),
            "salida:\n{plain}"
        );
        assert!(!plain.contains("[docs]:"), "salida:\n{plain}");
        assert!(!plain.contains("[img]:"), "salida:\n{plain}");
        assert!(raw.contains("\x1b]8;;https://example.com/docs\x1b\\"));
        assert!(raw.contains("\x1b]8;;https://example.com/foto.png\x1b\\"));
    }

    #[test]
    fn autolinks_and_emails_are_clickable() {
        let markdown = "<https://example.org> y <ana@example.com>\n";
        let (raw, _) = render_ansi(markdown, 80);
        let plain = strip_ansi(&raw);
        assert_eq!(plain.trim_end(), "https://example.org y ana@example.com");
        assert!(raw.contains("\x1b]8;;https://example.org\x1b\\"));
        assert!(raw.contains("\x1b]8;;mailto:ana@example.com\x1b\\"));
    }

    #[test]
    fn links_with_markdown_and_math_in_label_render_left() {
        let markdown = "Mira [**Rust** y $x^2$](https://www.rust-lang.org).\n";
        let plain = render_plain(markdown);
        assert!(
            plain.contains("Mira Rust y x² (https://www.rust-lang.org)."),
            "salida:\n{plain}"
        );
    }

    #[test]
    fn links_and_images_in_tables_and_across_lines_work() {
        let markdown = "| Enlace | Imagen |\n|---|---|\n| [Tabla](https://example.com/tabla) | ![foto](https://example.com/foto.png) |\n";
        let (raw, _) = render_ansi(markdown, 80);
        let plain = strip_ansi(&raw);
        assert!(
            plain.contains("Tabla (https://example.com/tabla)"),
            "salida:\n{plain}"
        );
        assert!(
            plain.contains("foto (https://example.com/foto.png)"),
            "salida:\n{plain}"
        );
        assert!(
            plain.lines().any(|line| line.starts_with("│Tabla")),
            "salida:\n{plain}"
        );
        assert!(raw.contains("\x1b]8;;https://example.com/tabla\x1b\\"));
        assert!(raw.contains("\x1b]8;;https://example.com/foto.png\x1b\\"));
    }

    #[test]
    fn links_and_images_inside_code_are_not_transformed() {
        let markdown = "`[no](https://no.example)` y `![no](https://no.example/x.png)`\n\n```text\n[no](https://no.example)\n![no](https://no.example/x.png)\n```\n";
        let (raw, _) = render_ansi(markdown, 80);
        let plain = strip_ansi(&raw);
        assert!(!raw.contains("\x1b]8;;"), "raw: {raw:?}");
        assert!(
            plain.contains("[no](https://no.example)"),
            "salida:\n{plain}"
        );
        assert!(
            plain.contains("![no](https://no.example/x.png)"),
            "salida:\n{plain}"
        );
    }

    #[test]
    fn link_url_with_parentheses_and_title_is_parsed() {
        let markdown = "[Wiki](https://es.wikipedia.org/wiki/Rust_(lenguaje) \"Rust\")\n";
        let (raw, _) = render_ansi(markdown, 120);
        let plain = strip_ansi(&raw);
        assert_eq!(
            plain.trim_end(),
            "Wiki (https://es.wikipedia.org/wiki/Rust_(lenguaje))"
        );
        assert!(raw.contains("\x1b]8;;https://es.wikipedia.org/wiki/Rust_(lenguaje)\x1b\\"));
    }
}
