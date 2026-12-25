use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use tempfile::TempDir;

fn run(home: &Path, args: &[&str], stdin_data: Option<&str>) -> Output {
    run_with_env(home, args, stdin_data, &[])
}

fn run_with_env(
    home: &Path,
    args: &[&str],
    stdin_data: Option<&str>,
    extra_env: &[(&str, &str)],
) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_term"));
    command.args(args).env("TERM_HOME", home);
    command.env_remove("VISUAL").env_remove("EDITOR");
    for (key, value) in extra_env {
        command.env(key, value);
    }
    command
        .stdin(if stdin_data.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = command.spawn().expect("no se pudo ejecutar term");
    if let Some(data) = stdin_data {
        // El proceso puede terminar antes de leer stdin (p. ej. error de
        // validación), así que un BrokenPipe aquí es esperado.
        let _ = child
            .stdin
            .as_mut()
            .expect("stdin no disponible")
            .write_all(data.as_bytes());
    }
    child.wait_with_output().expect("no se pudo esperar a term")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

fn write_index(home: &Path, json: &str) {
    fs::create_dir_all(home).unwrap();
    fs::write(home.join("index.json"), json).unwrap();
}

fn write_config(home: &Path, editor: &str) {
    fs::write(
        home.join("config.json"),
        format!("{{\"editor\": \"{editor}\"}}\n"),
    )
    .unwrap();
}

fn read_index(home: &Path) -> Vec<serde_json::Value> {
    let raw = fs::read_to_string(home.join("index.json")).unwrap();
    serde_json::from_str(&raw).unwrap()
}

fn write_executable(path: &Path) {
    fs::write(path, "#!/bin/sh\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(path).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(path, permissions).unwrap();
    }
}

fn fixture(home: &Path) {
    fs::create_dir_all(home.join("terms/r")).unwrap();
    fs::create_dir_all(home.join("terms/p")).unwrap();
    fs::write(
        home.join("terms/r/rust.md"),
        "# Rust\n\nLenguaje de sistemas.\n",
    )
    .unwrap();
    fs::write(
        home.join("terms/r/rust_avanzado.md"),
        "# Rust avanzado\n\nContiene macros y más.\n",
    )
    .unwrap();
    fs::write(
        home.join("terms/p/python.md"),
        "# Python\n\nLenguaje interpretado.\n",
    )
    .unwrap();
    write_index(
        home,
        r#"[
  {"id": 1, "title": "Rust", "letter": "r", "file": "rust.md", "aliases": ["rustlang"], "tags": ["lenguaje"], "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"},
  {"id": 2, "title": "Rust avanzado", "letter": "r", "file": "rust_avanzado.md", "aliases": [], "tags": [], "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"},
  {"id": 3, "title": "Python", "letter": "p", "file": "python.md", "aliases": ["py"], "tags": [], "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"}
]
"#,
    );
}

#[test]
fn search_always_lists_ids_and_never_prints_content() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    fixture(home);

    let output = run(home, &["rust"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "1  Rust\n2  Rust avanzado\n");
    assert!(!stdout(&output).contains("Lenguaje"));

    // Una sola coincidencia: también se lista, no se imprime el contenido.
    let output = run(home, &["%macros%"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "2  Rust avanzado\n");

    let output = run(home, &["python"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "3  Python\n");

    let output = run(home, &["%interpretado%"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "3  Python\n");

    // La búsqueda normal no mira el contenido de los .md.
    let output = run(home, &["sistema"], None);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("Sin resultados"));

    // Búsqueda sin coincidencias.
    let output = run(home, &["%noexiste%"], None);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("Sin resultados"));
}

#[test]
fn search_normal_uses_aliases_and_ordering() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    fixture(home);

    // "rustlang" solo está en los alias de la entrada 1.
    let output = run(home, &["rustlang"], None);
    assert!(output.status.success());
    assert_eq!(stdout(&output), "1  Rust\n");

    // "rust" coincide exacto con 1 y parcial con 2; el exacto va primero.
    let output = run(home, &["RUST"], None);
    assert!(output.status.success());
    assert_eq!(stdout(&output), "1  Rust\n2  Rust avanzado\n");
}

#[test]
fn search_contains_orders_title_matches_before_content_matches() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    fs::create_dir_all(home.join("terms/u")).unwrap();
    fs::create_dir_all(home.join("terms/c")).unwrap();
    fs::write(home.join("terms/u/uno.md"), "Esto contiene una palabra.\n").unwrap();
    fs::write(home.join("terms/c/contiene.md"), "Texto cualquiera.\n").unwrap();
    write_index(
        home,
        r#"[
  {"id": 1, "title": "Uno", "letter": "u", "file": "uno.md", "aliases": [], "tags": [], "created_at": "", "updated_at": ""},
  {"id": 2, "title": "Contiene cosas", "letter": "c", "file": "contiene.md", "aliases": [], "tags": [], "created_at": "", "updated_at": ""}
]
"#,
    );

    let output = run(home, &["%contiene%"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "2  Contiene cosas\n1  Uno\n");
}

#[test]
fn term_id_prints_markdown_and_raw_when_piped() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    fixture(home);
    let expected = "# Python\n\nLenguaje interpretado.\n";

    let output = run(home, &["3"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), expected);

    let output = run(home, &["3", "--raw"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), expected);

    let output = run(home, &["--raw", "3"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), expected);

    let output = run(home, &["-r", "3"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), expected);

    let output = run(home, &["--query", "3"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), expected);

    let output = run(home, &["-q", "3", "-r"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), expected);

    let output = run(home, &["99"], None);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("No existe la entrada con id 99"));
}

#[test]
fn term_id_reports_missing_markdown_file() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    fixture(home);
    fs::remove_file(home.join("terms/p/python.md")).unwrap();

    let output = run(home, &["3"], None);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("No se pudo leer el contenido de la entrada 3"));
}

#[test]
fn list_filters_by_letter_and_lists_all_without_letter() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    fixture(home);

    let output = run(home, &["list", "r"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "1  Rust\n2  Rust avanzado\n");

    let output = run(home, &["list", "R"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "1  Rust\n2  Rust avanzado\n");

    let output = run(home, &["list"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "p  3  Python\nr  1  Rust\nr  2  Rust avanzado\n"
    );

    let output = run(home, &["list", "z"], None);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("No hay entradas para la letra \"z\""));
}

#[test]
fn flag_aliases_work_for_list_editor_and_e() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    fixture(home);
    write_config(home, "true");

    for args in [
        vec!["list", "-l", "r"],
        vec!["list", "--letter", "r"],
        vec!["list", "--let", "r"],
    ] {
        let output = run(home, &args, None);
        assert!(
            output.status.success(),
            "args {args:?}: {}",
            stderr(&output)
        );
        assert_eq!(stdout(&output), "1  Rust\n2  Rust avanzado\n");
    }

    let output = run(home, &["-q", "rust"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "1  Rust\n2  Rust avanzado\n");

    let output = run(home, &["editor", "-e", "true"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(
        fs::read_to_string(home.join("config.json"))
            .unwrap()
            .contains("\"editor\": \"true\"")
    );

    let output = run(home, &["e", "-i", "3"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
}

#[test]
fn new_accepts_long_and_abbreviated_flags() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    write_config(home, "true");

    let output = run(
        home,
        &["new", "--letter", "r", "--file", "Largo"],
        Some("\n"),
    );
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(home.join("terms/r/Largo.md").exists());

    let output = run(
        home,
        &["new", "--let", "a", "--fil", "Abreviado"],
        Some("\n"),
    );
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(home.join("terms/a/Abreviado.md").exists());
    assert_eq!(read_index(home).len(), 2);
}

#[test]
fn rm_deletes_entry_from_index_and_markdown_file() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    fixture(home);

    // Un id inexistente no modifica nada.
    let output = run(home, &["rm", "99"], None);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("No existe la entrada con id 99"));
    assert_eq!(read_index(home).len(), 3);
    assert!(home.join("terms/r/rust.md").exists());

    let output = run(home, &["rm", "1"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Eliminado:"));
    assert!(!home.join("terms/r/rust.md").exists());
    assert!(home.join("terms/r/rust_avanzado.md").exists());
    let ids: Vec<u64> = read_index(home)
        .iter()
        .map(|entry| entry["id"].as_u64().unwrap())
        .collect();
    assert_eq!(ids, vec![2, 3]);

    let output = run(home, &["rm", "2"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(!home.join("terms/r/rust_avanzado.md").exists());

    let output = run(home, &["rm", "3"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(!home.join("terms/p/python.md").exists());
    assert!(read_index(home).is_empty());

    // Quitar de nuevo el mismo id ahora falla.
    let output = run(home, &["rm", "3"], None);
    assert_eq!(output.status.code(), Some(1));

    // No se aceptan flags para rm.
    let output = run(home, &["rm", "-i", "1"], None);
    assert_ne!(output.status.code(), Some(0));
}

#[test]
fn new_creates_file_registers_entry_and_opens_editor() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    write_config(home, "true");

    let output = run(home, &["new", "-l", "r", "-f", "Nuevo Tema"], Some("\n"));
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Creado:"));
    assert!(stdout(&output).contains("Presiona Enter para editar con true"));
    assert!(stderr(&output).is_empty());

    let file = home.join("terms/r/Nuevo Tema.md");
    assert!(file.exists());
    assert_eq!(fs::read_to_string(&file).unwrap(), "");

    let entries = read_index(home);
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    assert_eq!(entry["id"], 1);
    assert_eq!(entry["title"], "Nuevo Tema");
    assert_eq!(entry["letter"], "r");
    assert_eq!(entry["file"], "Nuevo Tema.md");
    assert!(!entry["created_at"].as_str().unwrap().is_empty());
    assert_eq!(entry["created_at"], entry["updated_at"]);

    // Se añade .md si falta y el id se autoincrementa.
    let output = run(home, &["new", "-l", "a", "-f", "Otro"], Some("\n"));
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(home.join("terms/a/Otro.md").exists());
    let entries = read_index(home);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[1]["id"], 2);
    assert_eq!(entries[1]["title"], "Otro");
    assert_eq!(entries[1]["file"], "Otro.md");
}

#[test]
fn new_accepts_positional_args_and_prompts_for_missing_values() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    write_config(home, "true");

    let output = run(home, &["new", "r", "Posicional"], Some("\n"));
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(home.join("terms/r/Posicional.md").exists());

    let output = run(home, &["new", "-l", "r", "Mixto"], Some("\n"));
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(home.join("terms/r/Mixto.md").exists());

    let output = run(home, &["new", "r", "-f", "Mixto2"], Some("\n"));
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(home.join("terms/r/Mixto2.md").exists());

    // `term new l`: pide el nombre del archivo que falta.
    let output = run(home, &["new", "l"], Some("Preguntado\n\n"));
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Nombre del archivo:"));
    assert!(home.join("terms/l/Preguntado.md").exists());

    // `term new` sin argumentos: pide letra y archivo.
    let output = run(home, &["new"], Some("p\nAmbos\n\n"));
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Letra (a-z):"));
    assert!(stdout(&output).contains("Nombre del archivo:"));
    assert!(home.join("terms/p/Ambos.md").exists());
}

#[test]
fn new_rejects_duplicates_invalid_letters_and_invalid_names() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    write_config(home, "true");

    let output = run(home, &["new", "-l", "r", "-f", "Tema.md"], Some("\n"));
    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let output = run(home, &["new", "-l", "r", "-f", "Tema"], Some("\n"));
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("Ya existe una entrada en el índice"));

    fs::create_dir_all(home.join("terms/b")).unwrap();
    fs::write(home.join("terms/b/libre.md"), "x").unwrap();
    let output = run(home, &["new", "-l", "b", "-f", "libre.md"], Some("\n"));
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("El archivo ya existe"));

    for args in [
        vec!["new", "-l", "ab", "-f", "x"],
        vec!["new", "-l", "1", "-f", "x"],
        vec!["new", "-l", "r", "-f", "../x"],
        vec!["new", "-l", "r", "-f", "a/b"],
        vec!["new", "-l", "r", "-f", ""],
        vec!["new", "-l", "r", "-f", ".md"],
        vec!["new", "-l", "r", "-f", ".oculto"],
    ] {
        let output = run(home, &args, Some("\n"));
        assert_eq!(
            output.status.code(),
            Some(1),
            "args {args:?} stdout: {} stderr: {}",
            stdout(&output),
            stderr(&output)
        );
    }

    // No deben quedar entradas ni archivos de los intentos fallidos.
    assert_eq!(read_index(home).len(), 1);
    assert!(!home.join("terms/r/x.md").exists());
}

#[test]
fn new_prompts_for_editor_selection_when_not_configured() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let bin = dir.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    write_executable(&bin.join("nano"));
    write_executable(&bin.join("vim"));
    let path_value = bin.to_str().unwrap().to_string();

    // Primero elige el editor (2 = nano) y luego pulsa Enter para editar.
    let output = run_with_env(
        home,
        &["new", "-l", "r", "-f", "Tema"],
        Some("2\n\n"),
        &[("PATH", &path_value)],
    );
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Editores instalados:"));
    assert!(stdout(&output).contains("1) vim"));
    assert!(stdout(&output).contains("2) nano"));
    assert!(stdout(&output).contains("Editor guardado: nano"));
    assert!(stdout(&output).contains("Presiona Enter para editar con nano"));

    let config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(home.join("config.json")).unwrap()).unwrap();
    assert_eq!(config["editor"], "nano");
    assert!(home.join("terms/r/Tema.md").exists());
    assert_eq!(read_index(home).len(), 1);
}

#[test]
fn edit_updates_timestamp_and_fails_for_unknown_id() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    fixture(home);
    write_config(home, "true");

    let output = run(home, &["e", "1"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let entries = read_index(home);
    assert_ne!(entries[0]["updated_at"], "2026-01-01T00:00:00Z");
    assert_eq!(entries[0]["created_at"], "2026-01-01T00:00:00Z");
    // Las demás entradas no se tocan.
    assert_eq!(entries[1]["updated_at"], "2026-01-01T00:00:00Z");
    assert_eq!(entries[2]["updated_at"], "2026-01-01T00:00:00Z");

    let output = run(home, &["e", "99"], None);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("No existe la entrada con id 99"));

    // Entrada cuyo archivo falta.
    fs::remove_file(home.join("terms/r/rust.md")).unwrap();
    let output = run(home, &["e", "1"], None);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("No existe el archivo de la entrada 1"));
}

#[test]
fn editor_command_selects_interactively_and_non_interactively() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    let bin = dir.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    write_executable(&bin.join("nano"));
    write_executable(&bin.join("vim"));
    let path_value = bin.to_str().unwrap().to_string();
    let env = [("PATH", path_value.as_str())];

    let read_editor = || -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(home.join("config.json")).unwrap()).unwrap()
    };

    // Selección por menú (1 = vim, 2 = nano).
    let output = run_with_env(home, &["editor"], Some("1\n"), &env);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Editor guardado: vim"));
    assert_eq!(read_editor()["editor"], "vim");

    // El menú marca el editor actual.
    let output = run_with_env(home, &["editor"], Some("\n"), &env);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("1) vim  (actual)"));
    assert!(stdout(&output).contains("2) nano"));
    assert!(stdout(&output).contains("Selección cancelada."));
    assert_eq!(read_editor()["editor"], "vim");

    // Opción inválida y luego válida.
    let output = run_with_env(home, &["editor"], Some("9\n2\n"), &env);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Opción no válida"));
    assert_eq!(read_editor()["editor"], "nano");

    // Selección directa por nombre.
    let output = run_with_env(home, &["editor", "vim"], None, &env);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(read_editor()["editor"], "vim");

    let output = run_with_env(home, &["editor", "no-existe-xyz"], None, &env);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("no está instalado"));
    assert_eq!(read_editor()["editor"], "vim");
}

#[test]
fn corrupt_index_and_empty_index_are_handled() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    write_index(home, "{ esto no es json");

    let output = run(home, &["rust"], None);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("no contiene un JSON válido"));

    fs::write(home.join("index.json"), "   \n").unwrap();
    let output = run(home, &["%rust%"], None);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("Sin resultados"));

    // Índice inexistente: sigue siendo una lista vacía, sin crear archivos.
    let dir2 = TempDir::new().unwrap();
    let output = run(dir2.path(), &["rust"], None);
    assert_eq!(output.status.code(), Some(1));
    assert!(!dir2.path().join("index.json").exists());
}

#[test]
fn no_arguments_shows_help() {
    let dir = TempDir::new().unwrap();
    let output = run(dir.path(), &[], None);
    assert_eq!(output.status.code(), Some(2));
    let combined = format!("{}{}", stdout(&output), stderr(&output));
    assert!(combined.contains("Usage:"));
}

#[test]
fn numeric_looking_title_is_still_an_id() {
    let dir = TempDir::new().unwrap();
    let home = dir.path();
    fs::create_dir_all(home.join("terms/1")).unwrap();
    fs::write(home.join("terms/1/2024.md"), "# Año 2024\n").unwrap();
    write_index(
        home,
        r#"[{"id": 1, "title": "2024", "letter": "1", "file": "2024.md", "aliases": [], "tags": [], "created_at": "", "updated_at": ""}]"#,
    );

    let output = run(home, &["2024"], None);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("No existe la entrada con id 2024"));

    let output = run(home, &["%2024%"], None);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "1  2024\n");
}
