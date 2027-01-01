<p align="center">
  <img src="assets/icono.png" width="112" alt="Logo de Folio">
</p>

<h1 align="center">Folio</h1>

<p align="center">Notas Markdown nativas para Windows: ligeras, al instante y editables sobre lo formateado.</p>

<p align="center"><a href="README.md">English</a> · <b>Español</b></p>

<p align="center">
  <a href="https://github.com/K31NER/folio/releases/latest"><img src="https://img.shields.io/github/v/release/K31NER/folio?style=flat&label=release" alt="Última versión"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licencia-MIT-blue?style=flat" alt="Licencia MIT"></a>
  <a href="#instalación"><img src="https://img.shields.io/badge/plataforma-Windows%20x64-0078D4?style=flat" alt="Plataforma: Windows x64"></a>
  <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/hecho%20con-Rust-CE422B?style=flat&logo=rust&logoColor=white" alt="Hecho con Rust"></a>
</p>

Lector y editor de notas **Markdown** para Windows, al estilo de Notas de macOS: una ventana compacta, con la lista de
notas de la carpeta a un lado y la nota al otro. Se edita **directamente sobre el texto formateado** y se guarda solo. Es
100 % nativo, escrito en Rust y dibujado sin navegador: cada ventana gasta **entre 5 y 12 MB** de memoria propia.

La interfaz está por ahora solo en español.

<p align="center">
  <img src="docs/captura.png" width="760" alt="Folio en modo oscuro: la lista de notas a la izquierda y una nota formateada con una imagen a la derecha">
</p>

## Tus notas, guardadas en el borde de la pantalla

Pulsa **Ctrl + H** y la nota se esconde: queda una pestaña pequeña en el borde derecho de la pantalla, como un separador
de libro. Pasa el ratón por encima para ver qué nota es y haz clic para traerla de vuelta. Puedes esconder todas las que
quieras: se apilan, cada una con su color.

<p align="center">
  <img src="docs/separador.png" width="860" alt="Los tres estilos de pestaña en el borde derecho de la pantalla, con cuatro notas escondidas en cada uno: la que está bajo el ratón sale entera y muestra su nombre">
</p>

## Qué hace

- **Edición sobre lo formateado** (como Obsidian): el bloque donde está el cursor muestra sus marcas (`#`, `-`, `**`…)
  atenuadas y el resto se ve terminado. Con **Ctrl + /** ves todo el Markdown tal cual.
- **Respeta tu archivo**: se edita el texto original, así que lo que no tocaste queda byte a byte como estaba, con sus
  saltos de línea de Windows y su BOM. Abrir una nota no la modifica.
- **Guardado automático** a los 0,7 s de dejar de escribir, al cambiar de nota y al cerrar. Se escribe en un archivo
  temporal y luego se cambia por el original, así una nota nunca queda a medias.
- **Diagramas Mermaid** dibujados en Rust: flujo, secuencia, estados, Gantt, torta, clases, entidad-relación, mapa mental,
  línea de tiempo, recorrido y git.
- **Fórmulas LaTeX**: `$…$` dentro del texto y bloques `$$…$$`, con la calidad de KaTeX. Al poner el cursor en un bloque
  ves el LaTeX y la fórmula debajo, al día mientras escribes; si algo está mal escrito se ve en rojo.
- **Tablas, tareas y código**: casillas que se marcan con un clic, listas que continúan solas, código con colores y
  `==resaltado==`.
- **Imágenes**: las relativas a la nota se muestran; las que pegas o arrastras se guardan en `imagenes/` junto a la nota.
- **HTML sencillo**, como el de los README: `<p align="center">`, `<img width>`, `<h1>`, `<br>`, `<b>`, `<kbd>`, enlaces…
  Se dibuja sin navegador; al poner el cursor encima ves el HTML para editarlo.
- **Lista de notas** de la carpeta, la más reciente primero, con fecha y un adelanto, y con buscador. Con clic derecho
  cambias el nombre, la muestras en el Explorador o la mueves a la papelera de reciclaje. La «×» de cada nota la **quita de
  la lista** sin borrarla: vuelve si la abres otra vez, o desde «Ocultas» al pie de la lista.
- **Esconder en el borde**: la ventana se guarda como una pestaña en el borde derecho de la pantalla. Al pasar el ratón
  asoma y con un clic vuelve. Varias notas escondidas se apilan.
  - En **Ajustes** (engranaje o Ctrl + ,) eliges el estilo de la etiqueta (píldora con la inicial, cristal teñido o línea
    que se abre en tarjeta) y cuánto se ve.
  - Cada nota puede tener su color: clic derecho en su etiqueta.
- **[Modo resaltar](#modo-resaltar)** con cinco colores, notas y una lista con buscador.
- **Ancho del texto** en Ajustes: cómodo para leer, amplio o toda la ventana.
- **Fijar encima** de las demás ventanas y **modo lectura** (el candado): no se edita por error y los enlaces se abren con
  un clic.
- Si otro programa cambia el archivo, se actualiza al volver a la ventana.
- Sigue el tema claro u oscuro de Windows, o se queda en el que elijas. Sin archivo, abre la última nota.

| Diagramas Mermaid | Fórmulas LaTeX |
|---|---|
| ![Un diagrama de secuencia de Mermaid dibujado dentro de una nota](docs/diagramas.png) | ![Fórmulas LaTeX dentro del texto y en bloque](docs/formulas.png) |

## Instalación

1. Descarga `Folio-<versión>-x64.exe` de la [última versión](https://github.com/K31NER/folio/releases/latest). Es un solo
   archivo portátil, sin instalador aparte.
2. Ábrelo con doble clic para **probarlo sin instalar**. Muestra tu última nota o, la primera vez, la lista de notas de tu
   carpeta Documentos. No registra nada en Windows; solo guarda sus ajustes en `%APPDATA%\Folio`.
3. Para **instalarlo** y abrir tus `.md` con doble clic, ejecútalo una vez desde PowerShell con `--instalar`. Si
   descargaste otra versión o usas otra carpeta, ajusta la ruta:

   ```powershell
   & "$env:USERPROFILE\Downloads\Folio-0.3.0-x64.exe" --instalar
   ```

4. Se abre la página de aplicaciones predeterminadas de Windows. Elige ahí Folio para `.md`: Windows no deja que un
   programa se ponga solo como predeterminado.

> [!NOTE]
> El `.exe` no está firmado, así que SmartScreen de Windows puede avisar la primera vez. Si confías en la descarga, elige
> **Más información → Ejecutar de todas formas**. Cada versión incluye `SHA256SUMS.txt`, que puedes comparar con
> `Get-FileHash <archivo>`.

`--instalar` copia el programa a `%LOCALAPPDATA%\Programs\Folio` (no pide administrador), lo registra para `.md` y
`.markdown` y pone un acceso en el menú Inicio. Una vez instalado, puedes borrar el archivo descargado. Para
**actualizar**, cierra Folio y repite el paso 3 con la versión nueva.

Para **desinstalar**, este comando quita el registro y el acceso:

```powershell
& "$env:LOCALAPPDATA\Programs\Folio\Folio.exe" --desinstalar
```

Después borra `%LOCALAPPDATA%\Programs\Folio` y, si no quieres conservar tus ajustes, `%APPDATA%\Folio`. Mira antes
`%APPDATA%\Folio\recuperadas`: puede tener [notas recuperadas](#si-algo-falla). El resto de tus notas se queda donde está.

### Compilar desde el código

Necesitas [Rust](https://rustup.rs) 1.95 o posterior con las herramientas de compilación de MSVC:

```powershell
git clone https://github.com/K31NER/folio.git
cd folio
cargo build --release
.\target\release\folio.exe --instalar
```

## Atajos

| Atajo | Qué hace |
|---|---|
| Ctrl + N | Nota nueva en la carpeta |
| Ctrl + O | Abrir otra nota |
| Ctrl + S | Guardar ya (igual se guarda solo) |
| Ctrl + W | Cerrar la ventana |
| Ctrl + / | Formateado ↔ Markdown |
| Ctrl + E | Modo lectura |
| Ctrl + R | Modo resaltar (1–5 color, N nota, Supr quitar) |
| Ctrl + H | Esconder en el borde |
| Ctrl + L | Mostrar u ocultar la lista |
| Ctrl + F | Buscar en la lista |
| Ctrl + Mayús + O | Esquema de títulos |
| Ctrl + , | Ajustes |
| Ctrl + B / I / K | Negrita / cursiva / enlace |
| Ctrl + Z / Y | Deshacer / rehacer |
| Ctrl + rueda, Ctrl + + / − / 0 | Tamaño del texto |
| Ctrl + clic | Abrir un enlace (web en el navegador, otra nota en la misma ventana) |
| F2 o doble clic en el título | Cambiar el nombre |

La carpeta [`ejemplos`](ejemplos) trae notas con diagramas, fórmulas y tareas para probar todo esto.

## Modo resaltar

**Ctrl + R**, o el botón junto al candado, funciona como marcar un libro. El texto no se edita: seleccionas y eliges uno de
cinco colores (o pulsas 1–5), y con **N** dejas una nota que se ve al pasar el ratón.

La lista lateral pasa a mostrar los resaltados de esta nota, con buscador (en el texto y en las notas) y filtro por color;
un clic salta al resaltado. Ctrl + Z deshace un resaltado o una nota.

Todo queda dentro del mismo `.md`, legible en cualquier otro programa:

```markdown
==razón de cambio==<!--folio verde: es el límite del cociente-->
```

El comentario no se ve en GitHub ni en Obsidian. Los colores en el archivo son `amarillo`, `verde`, `rosa`, `azul` y
`naranja`.

## Si algo falla

- Si guardar falla, lo escrito queda en `%APPDATA%\Folio\recuperadas`.
- Si otro programa cambió la nota mientras la editabas, se guarda lo tuyo y su versión queda al lado como
  `nombre (cambio externo).md`.
- Si el archivo no es UTF-8 (ANSI o UTF-16 del Bloc de notas), se guarda en la misma codificación.

## Cómo está hecho

- Ventana **Win32** propia (sin marco, con esquinas redondeadas y sombra de Windows 11) dibujada por software con
  [tiny-skia](https://github.com/linebender/tiny-skia). El texto lo acomoda
  [cosmic-text](https://github.com/pop-os/cosmic-text) con las fuentes de Windows (Segoe UI, Cascadia Mono).
- El Markdown se lee por bloques con [pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark). Cada bloque guarda
  un mapa entre lo que se ve y los bytes del archivo, y así se edita sobre lo formateado.
- Los diagramas los convierte a SVG [merman](https://crates.io/crates/merman) (Mermaid escrito en Rust) y los dibuja
  [resvg](https://github.com/linebender/resvg), en un hilo aparte para no trabar la escritura.
- Las fórmulas las dibuja [RaTeX](https://github.com/erweixin/RaTeX) (KaTeX reescrito en Rust, con sus fuentes dentro del
  `.exe`) en unos 2 ms cada una. Las de una línea ocupan un hueco del ancho justo en el texto y se pintan encima, alineadas
  con la línea base.
- **Memoria** (versión optimizada, medida con las notas de ejemplo): 5 MB propios con una lista de compras, 9 MB con imagen
  y diagrama, 12 MB con seis diagramas (19–32 MB contando las bibliotecas de Windows compartidas). Escondida en el borde
  baja todavía más.
- Abre en unos 0,1 s. El `.exe` pesa unos 29 MB y no necesita nada más.

| Archivo de `src` | Contenido |
|---|---|
| `ventana.rs`, `separador.rs` | La ventana y la pestaña en el borde de la pantalla |
| `doc.rs`, `html.rs`, `resaltes.rs` | Lectura del Markdown, el HTML sencillo y los resaltados |
| `editor.rs`, `nota.rs` | Edición del texto; abrir, guardar y listar notas |
| `disposicion.rs`, `letras.rs`, `pincel.rs`, `tema.rs` | Disposición, texto, dibujo y colores |
| `taller.rs`, `formula.rs` | Imágenes y diagramas en segundo plano, y fórmulas |
| `instalar.rs`, `sistema.rs` | `--instalar`, `--desinstalar` y lo propio de Windows |

Las pruebas se pasan con `cargo test`.

## Licencia

[MIT](LICENSE). Las bibliotecas que incluye conservan la suya.
