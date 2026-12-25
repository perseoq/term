/// Renderiza un diagrama Mermaid como arte Unicode de ancho limitado.
///
/// El resultado no contiene secuencias ANSI ni sangría inicial: queda alineado
/// a la izquierda.
pub fn render_diagram(source: &str, width: usize) -> Result<String, String> {
    let source = source.trim();
    if source.is_empty() {
        return Err("el diagrama Mermaid está vacío".to_string());
    }
    let width = if width == 0 { 80 } else { width };
    mermaid_text::render_with_width(source, Some(width))
        .map(|rendered| rendered.trim_end().to_string())
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_flowchart_as_unicode_text() {
        let rendered = render_diagram("graph LR; A[Build] --> B[Test] --> C[Deploy]", 80).unwrap();
        assert!(rendered.contains("Build"));
        assert!(rendered.contains("Test"));
        assert!(rendered.contains("Deploy"));
        assert!(rendered.contains('┌'));
        // Alineado a la izquierda: la primera línea empieza en la columna 0.
        assert!(!rendered.starts_with(' '));
    }

    #[test]
    fn respects_width_budget() {
        let rendered = render_diagram("graph LR; A[Build] --> B[Test] --> C[Deploy]", 40).unwrap();
        assert!(rendered.lines().all(|line| line.chars().count() <= 40));
    }

    #[test]
    fn empty_source_is_an_error() {
        assert!(render_diagram("   \n ", 80).is_err());
    }

    #[test]
    fn invalid_source_returns_error() {
        assert!(
            render_diagram(
                "classDiagram\nclass Animal\nAnimal : +int edad\nAnimal <|-- Perro",
                80
            )
            .is_err()
        );
    }
}
