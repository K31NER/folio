<p align="center">
  <img src="assets/icono.png" width="112" alt="Logo de Folio">
</p>

<h1 align="center">Folio</h1>

<p align="center">Notas Markdown nativas para Windows: ligeras, al instante y editables sobre lo formateado.</p>

Lector y editor de notas **Markdown** para Windows, al estilo de Notas de macOS: una ventana de un cuarto de
pantalla, con la lista de notas de la carpeta a un lado y la nota al otro. Se edita **directamente sobre el texto
formateado** y se guarda solo. Es 100 % nativo: cada ventana gasta **entre 5 y 12 MB** de memoria propia.

![Folio](docs/captura.png)

## Qué hace

- **Edición sobre lo formateado** (como Obsidian): el bloque donde está el cursor muestra sus marcas (`#`, `-`,
  `**`…) atenuadas y el resto se ve terminado. Con **Ctrl + /** ves todo el Markdown tal cual.
- **Respeta tu archivo**: se edita el texto original, así que lo que no tocaste queda byte a byte como estaba
  (saltos de línea de Windows y BOM incluidos). Abrir una nota no la modifica.
- **Guardado automático** a los 0,7 s de dejar de escribir, al cambiar de nota y al cerrar. Se escribe en un archivo
  temporal y luego se cambia por el original, así una nota nunca queda a medias.
- **Diagramas Mermaid** dibujados en Rust (flujo, secuencia, estados, Gantt, torta, clases, entidad-relación,
  mapa mental, línea de tiempo, recorrido, git), tablas, tareas con casillas que se marcan con un clic, listas que
  continúan solas, código con colores y `==resaltado==`.
- **Fórmulas** LaTeX: `$…$` dentro del texto y bloques `$$…$$`, con la calidad de KaTeX. Al poner el cursor en un
  bloque ves el LaTeX y la fórmula debajo, al día mientras escribes; si algo está mal escrito se ve en rojo.
- **Imágenes**: las relativas a la nota se muestran; las que pegas o arrastras se guardan en `imagenes/` junto a la nota.
- **HTML sencillo**, como el de los README: `<p align="center">`, `<img width>`, `<h1>`, `<br>`, `<b>`, `<kbd>`,
  enlaces… Se dibuja sin navegador; al poner el cursor encima ves el HTML para editarlo.
- **Lista de notas** de la carpeta, la más reciente primero, con fecha y un adelanto; buscador; clic derecho para
  cambiar el nombre, mostrar en el Explorador o mover a la papelera de reciclaje. La «×» de cada nota la **quita de
  la lista** sin borrarla (vuelve sola si la abres otra vez, o desde «Ocultas» al pie de la lista).
- **Esconder en el borde** (separador): la ventana se guarda como una pestaña en el borde derecho de la pantalla;
  al pasar el ratón asoma y con un clic vuelve. Varias notas escondidas se apilan. En **Ajustes** (engranaje o
  Ctrl + ,) eliges el estilo de las etiquetas (píldora con la inicial, cristal teñido o línea que se abre en
  tarjeta) y cuánto se ven; cada nota puede tener su color (clic derecho en la etiqueta).
- **Modo resaltar** (Ctrl + R, junto al candado): como marcar un libro. El texto no se edita; seleccionas y eliges
  uno de cinco colores (o 1–5), y con **N** dejas una nota que se ve al pasar el ratón. La lista lateral pasa a ser
  *Resaltados de esta nota*, con buscador (en el texto y en las notas) y filtro por color; un clic salta al
  resaltado. Todo queda dentro del mismo .md, legible en cualquier otro programa:
  `==razón de cambio==<!--folio verde: es el límite del cociente-->` (el comentario no se ve en GitHub ni en
  Obsidian). Ctrl + Z deshace un resaltado o una nota.
- **Ancho del texto** en Ajustes: cómodo para leer, amplio o toda la ventana (para pantalla completa).
- **Fijar encima** de las demás ventanas y **modo lectura** (candado: no se puede editar por error; los enlaces se
  abren con un clic).
- Si otro programa cambia el archivo, se actualiza al volver a la ventana.
- Sigue el tema claro u oscuro de Windows. Sin archivo, abre la última nota.

## Atajos

| Atajo | Qué hace |
|---|---|
| Ctrl + N | Nota nueva en la carpeta |
| Ctrl + O | Abrir otra nota |
| Ctrl + S | Guardar ya (igual se guarda solo) |
| Ctrl + / | Formateado ↔ Markdown |
| Ctrl + E | Modo lectura |
| Ctrl + R | Modo resaltar (1–5 color, N nota, Supr quitar) |
| Ctrl + H | Esconder en el borde |
| Ctrl + L | Mostrar u ocultar la lista |
| Ctrl + F | Buscar en la lista |
| Ctrl + Mayús + O | Esquema de títulos |
| Ctrl + , | Ajustes |
| Ctrl + B / I / K | Negrita / cursiva / enlace |
| Ctrl + rueda, Ctrl + + / − / 0 | Tamaño del texto |
| Ctrl + clic | Abrir un enlace (web en el navegador, otra nota en otra ventana) |
| F2 o doble clic en el título | Cambiar el nombre |

## Instalación

```powershell
cargo build --release
.\target\release\folio.exe --instalar
```

Se copia a `%LOCALAPPDATA%\Programs\Folio` (no pide administrador), se registra para abrir `.md` y `.markdown`,
pone un acceso en el menú Inicio y abre la página de Windows para elegirlo como **app predeterminada** (Windows no
deja que un programa se ponga solo como predeterminado: ahí eliges Folio para `.md`).

`Folio.exe --desinstalar` quita el registro y el acceso.

## Cómo está hecho

- Ventana **Win32** propia (sin marco, con esquinas redondeadas y sombra de Windows 11) dibujada por software con
  [tiny-skia](https://github.com/linebender/tiny-skia); el texto lo acomoda
  [cosmic-text](https://github.com/pop-os/cosmic-text) con las fuentes de Windows (Segoe UI, Cascadia Mono).
- El Markdown se lee con [pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark) por bloques; cada bloque
  guarda un mapa entre lo que se ve y los bytes del archivo, y así se edita sobre lo formateado.
- Los diagramas los convierte a SVG [merman](https://crates.io/crates/merman) (Mermaid escrito en Rust) y los dibuja
  [resvg](https://github.com/linebender/resvg), en un hilo aparte para no trabar la escritura.
- Las fórmulas las dibuja [RaTeX](https://github.com/erweixin/RaTeX) (KaTeX reescrito en Rust, con sus fuentes
  dentro del `.exe`): unos 2 ms cada una. Las de una línea ocupan un hueco del ancho justo en el texto y se pintan
  encima, alineadas con la línea base.

![Fórmulas](docs/formulas.png)
- Memoria (versión optimizada, medida con las notas de ejemplo): 5 MB propios con una lista de compras, 9 MB con
  imagen y diagrama, 12 MB con seis diagramas (19–32 MB contando las bibliotecas de Windows compartidas). Escondida
  en el borde baja todavía más. Abre en unos 0,1 s. El `.exe` pesa 28 MB y no necesita nada más.
- Si el archivo no es UTF-8 (ANSI o UTF-16 del Bloc de notas) se guarda en la misma codificación. Si guardar falla,
  lo escrito queda en `%APPDATA%\Folio
ecuperadas`; si otro programa cambió la nota mientras la editabas, su
  versión queda al lado como «nombre (cambio externo).md».

![Diagrama en edición](docs/diagramas.png)

Pruebas: `cargo test`.
