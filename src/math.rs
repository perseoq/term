use rust_latex_parser::{AccentKind, EqNode, MatrixKind, parse_equation};
use term_maths::RenderedBlock;
use term_maths::layout::layout;

/// Entornos de visualización (display) que se aceptan como envoltorio de una
/// fórmula al estilo MathJax/LaTeX. Se quita el `\begin{...}` / `\end{...}` y
/// se renderiza el contenido.
const OUTER_ENVS: &[&str] = &[
    "aligned",
    "align",
    "align*",
    "flalign",
    "flalign*",
    "split",
    "gathered",
    "gather",
    "gather*",
    "multline",
    "multline*",
    "equation",
    "equation*",
    "eqnarray",
    "eqnarray*",
];

/// Renderiza una fórmula en modo bloque (display), alineada a la izquierda.
///
/// Soporta entornos como `aligned`, `align*`, `gather`, `split`, `equation` y
/// filas separadas por `\\`, con celdas separadas por `&`.
pub fn render_display(latex: &str) -> String {
    let source = strip_outer_env(latex.trim());
    if source.is_empty() {
        return String::new();
    }

    let rows: Vec<String> = split_top_level(&source, TopSep::Row)
        .into_iter()
        .map(|row| row.trim().to_string())
        .filter(|row| !row.is_empty())
        .collect();
    if rows.is_empty() {
        return String::new();
    }

    let has_cells = rows
        .iter()
        .any(|row| split_top_level(row, TopSep::Cell).len() > 1);
    if rows.len() == 1 && !has_cells {
        return render_single(&rows[0]);
    }

    render_rows(&rows)
}

/// Renderiza una fórmula para insertarla en una línea de texto.
///
/// Si la representación 2D ocupa una sola línea se usa tal cual; si ocupa
/// varias (fracciones, raíces, integrales, matrices...), se produce una
/// versión lineal en una sola línea.
pub fn render_inline(latex: &str) -> Option<String> {
    let source = latex.trim();
    if source.is_empty() {
        return None;
    }
    let ast = parse_equation(source);
    let text = inline_node(&ast);
    let text = text.trim().to_string();
    if text.is_empty() || text.contains('\n') {
        return None;
    }
    Some(text)
}

pub fn is_known_display_env(env: &str) -> bool {
    OUTER_ENVS.contains(&env)
}

fn strip_outer_env(source: &str) -> String {
    for env in OUTER_ENVS {
        let begin = format!("\\begin{{{env}}}");
        let end = format!("\\end{{{env}}}");
        if let Some(rest) = source.strip_prefix(&begin)
            && let Some(inner) = rest.strip_suffix(&end)
        {
            return inner.trim().to_string();
        }
    }
    source.to_string()
}

fn render_single(latex: &str) -> String {
    let ast = parse_equation(latex);
    block_to_string(&layout(&ast))
}

fn render_rows(rows: &[String]) -> String {
    let parsed_rows: Vec<Vec<RenderedBlock>> = rows
        .iter()
        .map(|row| {
            split_top_level(row, TopSep::Cell)
                .into_iter()
                .map(|cell| {
                    let cell = cell.trim();
                    if cell.is_empty() {
                        RenderedBlock::empty()
                    } else {
                        layout(&parse_equation(cell))
                    }
                })
                .collect()
        })
        .collect();

    let max_cols = parsed_rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut col_widths = vec![0usize; max_cols];
    for row in &parsed_rows {
        for (column, block) in row.iter().enumerate() {
            col_widths[column] = col_widths[column].max(block.width());
        }
    }

    const COL_GAP: usize = 2;
    let mut output = String::new();
    for row in &parsed_rows {
        let mut combined = RenderedBlock::empty();
        for (column, &col_width) in col_widths.iter().enumerate().take(max_cols) {
            let block = row
                .get(column)
                .cloned()
                .unwrap_or_else(RenderedBlock::empty);
            let padded = pad_block_right(block, col_width);
            if column > 0 {
                combined = combined.beside(&RenderedBlock::from_text(&" ".repeat(COL_GAP)));
            }
            combined = combined.beside(&padded);
        }
        let text = block_to_string(&combined);
        if text.is_empty() {
            continue;
        }
        if !output.is_empty() {
            output.push('\n');
        }
        output.push_str(&text);
    }
    output
}

fn pad_block_right(block: RenderedBlock, width: usize) -> RenderedBlock {
    if block.is_empty() {
        if width == 0 {
            return RenderedBlock::empty();
        }
        return RenderedBlock::from_text(&" ".repeat(width));
    }
    if block.width() < width {
        block.pad(0, width - block.width(), 0, 0)
    } else {
        block
    }
}

fn block_to_string(block: &RenderedBlock) -> String {
    block
        .to_string()
        .lines()
        .map(|line| line.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end()
        .to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TopSep {
    Row,
    Cell,
}

/// Divide `source` por separadores de nivel superior: `\\` (filas) o `&`
/// (celdas), ignorando los que están dentro de llaves o de otros entornos
/// (`\begin{...}...\end{...}`).
fn split_top_level(source: &str, separator: TopSep) -> Vec<String> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut index = 0usize;
    let mut brace_depth = 0usize;
    let mut env_depth = 0usize;

    while index < source.len() {
        let rest = &source[index..];
        let ch = rest
            .chars()
            .next()
            .expect("index siempre está en un límite de carácter");
        match ch {
            '{' => {
                brace_depth += 1;
                index += 1;
            }
            '}' => {
                brace_depth = brace_depth.saturating_sub(1);
                index += 1;
            }
            '&' => {
                if separator == TopSep::Cell && brace_depth == 0 && env_depth == 0 {
                    parts.push(source[start..index].to_string());
                    index += 1;
                    start = index;
                } else {
                    index += 1;
                }
            }
            '\\' => {
                if rest.starts_with("\\\\") {
                    if separator == TopSep::Row && brace_depth == 0 && env_depth == 0 {
                        parts.push(source[start..index].to_string());
                        index += 2;
                        // `\\*` y `\\[2pt]` son variantes válidas del salto.
                        if source[index..].starts_with('*') {
                            index += 1;
                        }
                        if source[index..].starts_with('[')
                            && let Some(close) = source[index..].find(']')
                        {
                            index += close + 1;
                        }
                        start = index;
                    } else {
                        index += 2;
                    }
                } else if let Some(after_begin) = rest.strip_prefix("\\begin{") {
                    if let Some(close) = after_begin.find('}') {
                        env_depth += 1;
                        index += "\\begin{".len() + close + 1;
                    } else {
                        index += 1;
                    }
                } else if let Some(after_end) = rest.strip_prefix("\\end{") {
                    if let Some(close) = after_end.find('}') {
                        env_depth = env_depth.saturating_sub(1);
                        index += "\\end{".len() + close + 1;
                    } else {
                        index += 1;
                    }
                } else {
                    // Comando o símbolo escapado: se conserva y no cuenta como
                    // separador (p. ej. `\&` o `\{`).
                    index += 1;
                    if let Some(next) = source[index..].chars().next() {
                        index += next.len_utf8();
                    }
                }
            }
            _ => {
                index += ch.len_utf8();
            }
        }
    }
    parts.push(source[start..].to_string());
    parts
}

/// Representación lineal de un nodo LaTeX para uso inline.
fn inline_node(node: &EqNode) -> String {
    let block = layout(node);
    if block.height() <= 1 && !block.is_empty() {
        let rendered = block.to_string();
        let trimmed = rendered.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }

    match node {
        EqNode::Text(text) | EqNode::TextBlock(text) => text.clone(),
        EqNode::Space(points) => {
            if *points > 0.0 {
                " ".to_string()
            } else {
                String::new()
            }
        }
        EqNode::Seq(nodes) => nodes.iter().map(inline_node).collect::<String>(),
        EqNode::Frac(numerator, denominator) => {
            format!(
                "{}/{}",
                inline_operand(numerator),
                inline_operand(denominator)
            )
        }
        EqNode::Sqrt(inner) => {
            let inner_text = inline_node(inner);
            if inner_text.chars().count() == 1 {
                format!("√{inner_text}")
            } else {
                format!("√({inner_text})")
            }
        }
        EqNode::Sup(base, superscript) => {
            format!("{}^({})", inline_operand(base), inline_node(superscript))
        }
        EqNode::Sub(base, subscript) => {
            let base = inline_operand(base);
            let subscript = inline_node(subscript);
            format!("{base}_({subscript})")
        }
        EqNode::SupSub(base, superscript, subscript) => {
            format!(
                "{}^({})_({})",
                inline_operand(base),
                inline_node(superscript),
                inline_node(subscript)
            )
        }
        EqNode::BigOp {
            symbol,
            lower,
            upper,
        } => {
            let mut text = symbol.clone();
            if let Some(lower) = lower {
                text.push_str(&format!("_({})", inline_node(lower)));
            }
            if let Some(upper) = upper {
                text.push_str(&format!("^({})", inline_node(upper)));
            }
            text
        }
        EqNode::Accent(inner, kind) => {
            let base = inline_node(inner);
            if base.chars().count() == 1 {
                let mark = match kind {
                    AccentKind::Hat => '\u{0302}',
                    AccentKind::Bar => '\u{0304}',
                    AccentKind::Dot => '\u{0307}',
                    AccentKind::DoubleDot => '\u{0308}',
                    AccentKind::Tilde => '\u{0303}',
                    AccentKind::Vec => '\u{20D7}',
                };
                format!("{base}{mark}")
            } else {
                let name = match kind {
                    AccentKind::Hat => "hat",
                    AccentKind::Bar => "bar",
                    AccentKind::Dot => "dot",
                    AccentKind::DoubleDot => "ddot",
                    AccentKind::Tilde => "tilde",
                    AccentKind::Vec => "vec",
                };
                format!("{name}({base})")
            }
        }
        EqNode::Limit { name, lower } => match lower {
            Some(lower) => format!("{name}_({})", inline_node(lower)),
            None => name.clone(),
        },
        EqNode::MathFont { content, .. } => inline_node(content),
        EqNode::Delimited {
            left,
            right,
            content,
        } => format!("{left}{}{right}", inline_node(content)),
        EqNode::Matrix { kind, rows } => {
            let inner = rows
                .iter()
                .map(|row| row.iter().map(inline_node).collect::<Vec<_>>().join(", "))
                .collect::<Vec<_>>()
                .join("; ");
            let (left, right) = match kind {
                MatrixKind::Plain => ("[", "]"),
                MatrixKind::Paren => ("(", ")"),
                MatrixKind::Bracket => ("[", "]"),
                MatrixKind::VBar => ("|", "|"),
                MatrixKind::DoubleVBar => ("‖", "‖"),
                MatrixKind::Brace => ("{", "}"),
            };
            format!("{left}{inner}{right}")
        }
        EqNode::Cases { rows } => {
            let inner = rows
                .iter()
                .map(|(value, condition)| match condition {
                    Some(condition) => {
                        format!("{} if {}", inline_node(value), inline_node(condition))
                    }
                    None => inline_node(value),
                })
                .collect::<Vec<_>>()
                .join("; ");
            format!("{{{inner}}}")
        }
        EqNode::Binom(top, bottom) => {
            format!("C({}, {})", inline_node(top), inline_node(bottom))
        }
        EqNode::Brace {
            content,
            label,
            over,
        } => {
            let base = inline_node(content);
            match label {
                Some(label) if *over => format!("{base}^({})", inline_node(label)),
                Some(label) => format!("{base}_({})", inline_node(label)),
                None => base,
            }
        }
        EqNode::StackRel {
            base,
            annotation,
            over,
        } => {
            let base_text = inline_node(base);
            if *over {
                format!("{base_text}^({})", inline_node(annotation))
            } else {
                format!("{base_text}_({})", inline_node(annotation))
            }
        }
    }
}

fn inline_operand(node: &EqNode) -> String {
    let text = inline_node(node);
    if is_atomic(&text) {
        text
    } else {
        format!("({text})")
    }
}

fn is_atomic(text: &str) -> bool {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (None, _) => false,
        (Some(_), None) => true,
        _ => text.chars().all(|ch| {
            ch.is_alphanumeric()
                || matches!(ch as u32, 0x2070..=0x209F | 0x1D62..=0x1D6A)
                || ch == '√'
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_renders_simple_expression() {
        assert_eq!(render_display("x^2 + y^2 = z^2"), "x² + y² = z²");
    }

    #[test]
    fn display_renders_fraction_as_block() {
        let rendered = render_display(r"\frac{a}{b}");
        assert_eq!(rendered, " a\n───\n b");
    }

    #[test]
    fn display_handles_aligned_environment() {
        let rendered = render_display(r"\begin{aligned} a &= b \\ c &= d \end{aligned}");
        assert_eq!(rendered, "a   = b\nc   = d");
    }

    #[test]
    fn display_handles_align_star_with_multiple_columns() {
        let rendered =
            render_display(r"\begin{align*} x &= 1 & y &= 2 \\ largo &= 10 & z &= 3 \end{align*}");
        let lines: Vec<&str> = rendered.lines().collect();
        assert_eq!(lines.len(), 2);
        // Las columnas quedan alineadas y todo empieza en la columna 0.
        assert!(lines[0].starts_with("x"));
        assert!(lines[1].starts_with("largo"));
        let pos_eq_row0 = lines[0].find('=').unwrap();
        let pos_eq_row1 = lines[1].find('=').unwrap();
        assert_eq!(pos_eq_row0, pos_eq_row1);
    }

    #[test]
    fn display_handles_gather_rows_left_aligned() {
        let rendered = render_display(r"\begin{gather} a = b \\ c = d \end{gather}");
        assert_eq!(rendered, "a = b\nc = d");
    }

    #[test]
    fn display_handles_equation_wrapper() {
        assert_eq!(
            render_display(r"\begin{equation} E = mc^2 \end{equation}"),
            "E = mc²"
        );
    }

    #[test]
    fn display_keeps_matrix_rows_together() {
        let rendered = render_display(r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}");
        assert_eq!(rendered, "⎛a  b⎞\n⎝c  d⎠");
    }

    #[test]
    fn display_empty_input_is_empty() {
        assert_eq!(render_display("   "), "");
    }

    #[test]
    fn inline_renders_single_line_math() {
        assert_eq!(
            render_inline("x^2 + y^2 = z^2").as_deref(),
            Some("x² + y² = z²")
        );
        assert_eq!(render_inline(r"\alpha + \beta").as_deref(), Some("α + β"));
        assert_eq!(render_inline(r"\text{hola}").as_deref(), Some("hola"));
        assert_eq!(render_inline("").as_deref(), None);
    }

    #[test]
    fn inline_linearizes_multiline_constructs() {
        assert_eq!(render_inline(r"\frac{a}{b}").as_deref(), Some("a/b"));
        assert_eq!(
            render_inline(r"\frac{a+b}{c+d}").as_deref(),
            Some("(a + b)/(c + d)")
        );
        assert_eq!(render_inline(r"\sqrt{x}").as_deref(), Some("√x"));
        assert_eq!(render_inline(r"\sqrt{x+1}").as_deref(), Some("√(x + 1)"));
        assert_eq!(
            render_inline(r"\sum_{i=1}^{n} i").as_deref(),
            Some("∑_(i = 1)^(n) i")
        );
        assert_eq!(render_inline(r"\vec{v}").as_deref(), Some("v\u{20D7}"));
        assert_eq!(render_inline(r"\binom{n}{k}").as_deref(), Some("C(n, k)"));
    }

    #[test]
    fn inline_never_contains_newlines() {
        for expression in [
            r"\frac{a}{b}",
            r"\int_0^1 x^2 dx",
            r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}",
            r"\lim_{x \to 0} \frac{\sin x}{x}",
            r"\begin{cases} x & x>0 \\ 0 & x=0 \end{cases}",
        ] {
            let rendered = render_inline(expression).unwrap();
            assert!(!rendered.contains('\n'), "{expression} -> {rendered}");
        }
    }
}
