[![GitHub Repo](https://img.shields.io/badge/github-repo-brightgreen?style=for-the-badge)](https://github.com/perseoq/term)
[![Download DEB](https://img.shields.io/badge/download-deb-pink?style=for-the-badge)](https://github.com/perseoq/term/releases/download/v0.1.0/term_0.1.0-1_amd64.deb)
[![Download RPM](https://img.shields.io/badge/download-rpm-red?style=for-the-badge)](https://github.com/perseoq/term/releases/download/v0.1.0/term-0.1.0-1.x86_64.rpm)



# term

CLI en Rust para consultar y gestionar contenido markdown almacenado en `~/.term`.

## Uso rápido

```sh
term "rust"                  # lista coincidencias por título/alias: id  título
term "%contiene%"            # busca subcadena en título/alias y en el contenido
term 3                       # imprime el markdown de la entrada 3
term --raw 3                 # lo imprime sin renderizar (o -r)
term list r                  # lista las entradas de la letra r
term list -l r               # igual, con flag (también --letter)
term list                    # lista todas las entradas
term editor                  # elige el editor entre los instalados
term editor nano             # elige el editor directamente (o -e/--editor)
term new -l r -f "Rust.md"   # crea el archivo, lo registra y lo abre en el editor
term new --letter r --file "Rust.md"  # forma larga equivalente
term new r "Rust.md"         # forma posicional (o `term new r`: pide el archivo)
term e 3                     # edita la entrada 3 con el editor elegido (o -i/--id)
term rm 3                    # quita la entrada 3 del índice y borra su .md
```

Las opciones aceptan sus formas corta y larga (`-r/--raw`, `-q/--query`,
`-l/--letter`, `-f/--file`, `-e/--editor`, `-i/--id`), además de admitir
abreviaturas inequívocas de las formas largas (`--let`, `--fil`, etc.).
Las formas posicionales anteriores (`term list r`, `term editor nano`,
`term e 3`) siguen funcionando.

### Búsqueda

- `term "<término o frase>"` busca en `title` y `aliases` (sin distinguir
  mayúsculas ni acentos). Las coincidencias exactas se listan primero y luego
  las parciales (subcadena), ordenadas por `id` dentro de cada grupo.
- `term "%contiene%"` busca la subcadena entre `%...%` en `title`, `aliases`
  y en el contenido de los `.md`. Primero lista las coincidencias por
  título/alias y después las que solo aparecen en el contenido.
- Toda búsqueda por texto lista `id  título`, **aunque haya una sola
  coincidencia**. Nunca imprime el contenido directamente.
- `term <id>` (argumento numérico) es lo único que imprime el markdown.
- Si no hay resultados se muestra un mensaje por stderr y se sale con código 1.

### Render

- En una terminal (TTY) el markdown se renderiza con estilos ANSI (títulos,
  negritas, listas, código, citas, etc.).
- **Todo queda alineado a la izquierda**: títulos, párrafos, listas, tablas
  (incluidas cabeceras y columnas con `:---:` o `---:`) y bloques de código.
  No se centra nada.
- **Matemáticas tipo MathJax/LaTeX** (render Unicode 2D, sin navegador):
  - En línea: `$...$` y `\(...\)`. Las expresiones con fracciones, raíces,
    sumatorias, integrales o matrices se linealizan en una sola línea.
  - En bloque: `$$...$$`, `\[...\]` y entornos sueltos como `equation`,
    `align`, `align*`, `aligned`, `gather`, `gathered`, `split`, `multline`
    o `eqnarray`. Se admite `\\` para separar filas y `&` para alinear
    columnas; el resultado se imprime tal cual, empezando en la columna 0.
  - Se respetan los code spans (`...`) y los bloques de código: ahí no se
    interpreta el `$` ni `\(`.
- **Mermaid**: un bloque con valla ```` ```mermaid ```` se convierte en un
  diagrama Unicode (flowchart, sequence, state, class, pie, ER, gantt, etc.)
  ajustado al ancho de la terminal. Si el diagrama no es válido se muestra el
  código original como bloque de código, avisando por stderr.
- **Enlaces e imágenes**:
  - `[texto](url)` y `[texto](url "título")` se muestran como
    `texto (url)` con un hipervínculo OSC 8 clicable (en terminales
    compatibles) y la URL visible.
  - Las imágenes `![alt](url)` se presentan como enlaces hacia la imagen:
    `alt (url)` clicable; si no hay texto alternativo se muestra la URL.
  - Se soportan enlaces por referencia `[texto][ref]`, `[texto][]`,
    `[texto]` e imágenes `![alt][ref]`, con definiciones
    `[ref]: url "título"` (las líneas de definición no se muestran).
  - También se convierten en enlaces los autolinks `<https://...>` y
    `<correo@dominio>`.
  - Funciona en párrafos, listas, tablas y títulos, y admite formato o
    matemáticas inline en el texto del enlace. Los code spans y bloques de
    código no se transforman.
- Con `--raw` o cuando la salida está redirigida se imprime el markdown tal
  cual, sin transformar las matemáticas ni los diagramas Mermaid ni los
  enlaces e imágenes.

### Editores

- `term editor` detecta los editores instalados: primero `$VISUAL` y `$EDITOR`
  (si son ejecutables), y luego `nvim`, `vim`, `nano`, `micro`, `hx`, `helix`,
  `emacs`, `mcedit`, `joe` y `vi` en `PATH`. Muestra un menú numerado y guarda
  la elección en `~/.term/config.json`.
- `term editor <nombre>` guarda el editor sin mostrar el menú.
- `term new` y `term e <id>` usan el editor configurado. Si no hay ninguno
  configurado, lanzan antes el menú de selección.
- En `term new ...`, tras crear el archivo y registrarlo, se pulsa Enter para
  empezar a editar.

## Datos

```
~/.term/
├── index.json                # lista de contenidos (array de entradas)
├── config.json               # editor elegido
└── terms/
    ├── p/
    │   └── Python.md
    └── r/
        └── Rust.md
```

`~/.term/index.json`:

```json
[
  {
    "id": 1,
    "title": "Rust",
    "letter": "r",
    "file": "Rust.md",
    "aliases": ["rustlang"],
    "tags": ["lenguaje"],
    "created_at": "2026-12-25T15:00:00Z",
    "updated_at": "2026-12-25T15:00:00Z"
  }
]
```

- La ruta del contenido es `~/.term/terms/<letter>/<file>`.
- Los `id` son numéricos, estables y autoincrementales (`max(id) + 1`).
- `term rm <id>` elimina la entrada de `index.json` y borra su archivo `.md`.
- `aliases`, `tags`, `created_at` y `updated_at` son opcionales al leer.
- `config.json`: `{ "editor": "nano" }`.
- `TERM_HOME` permite cambiar `~/.term` por otro directorio (útil para pruebas).
- Si `index.json` no existe o está vacío se trata como una lista vacía.
  Los archivos se escriben de forma atómica (temporal + `rename`).

### `term new`

- `-l, --letter <letra>` o primer argumento posicional: una sola letra `a-z`;
  el archivo se guarda en `~/.term/terms/<letra>/`.
- `-f, --file <archivo>` o segundo argumento posicional: nombre del archivo;
  si no termina en `.md` se le añade. Se rechazan rutas (`/`, `\`, `..`) y
  nombres vacíos u ocultos.
- Las formas posicional y con flag se pueden mezclar (`term new -l r "Rust.md"`
  o `term new r -f "Rust.md"`). Si falta la letra o el archivo, se piden por
  terminal (`term new l` pregunta el nombre del archivo).
- El título es el nombre del archivo sin `.md`.
- Falla si el archivo ya existe o si ya hay una entrada en el índice para esa
  letra y archivo.

## Notas

- `editor`, `list`, `new`, `e`, `rm` y `help` son subcomandos. Para buscar un término
  que coincida exactamente con uno de ellos usa `%...%` (por ejemplo
  `term "%editor%"`).
- Un argumento formado solo por dígitos se interpreta siempre como `id`.

## Compilar, probar e instalar

```sh
cargo test
cargo build --release
install -m 755 target/release/term ~/.local/bin/term
```

## Paquetes `.deb` y `.rpm`

Cada release de GitHub incluye paquetes para Linux x86_64 generados con
`cargo-deb` y `cargo-generate-rpm`:

```sh
sudo apt install ./term_0.1.0-1_amd64.deb      # Debian/Ubuntu
sudo dnf install ./term-0.1.0-1.x86_64.rpm      # Fedora/RHEL
```

Para regenerarlos en local:

```sh
cargo build --release
cargo deb --no-build
cargo generate-rpm
```
