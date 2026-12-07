# Apunte

Lector y editor de notas **Markdown** para Windows, al estilo de Notas de macOS: una ventana de un cuarto de
pantalla, con la lista de notas de la carpeta a un lado y la nota al otro. Se edita **directamente sobre el texto
formateado** y se guarda solo.

![Apunte](docs/captura.png)

## Qué hace

- **Edición sobre lo formateado** (como Typora u Obsidian): escribes `#`, `-`, `**`… y se ve el resultado al instante.
  Con **Ctrl + /** ves el Markdown tal cual.
- **Respeta tu archivo**: solo reescribe las líneas que cambiaste; el resto queda byte a byte como estaba
  (saltos de línea de Windows y BOM incluidos). Abrir una nota no la modifica.
- **Guardado automático** a los 0,7 s de dejar de escribir, al cambiar de nota y al cerrar. Se escribe en un archivo
  temporal y luego se cambia por el original, así una nota nunca queda a medias.
- **Diagramas Mermaid** (flujo, secuencia, estados, Gantt, torta, clases…), **fórmulas** (KaTeX), tablas, tareas,
  código con colores, notas al pie y `==resaltado==`.
- **Imágenes**: las relativas a la nota se muestran; las que pegas o arrastras se guardan en `imagenes/` junto a la nota.
- **Lista de notas** de la carpeta, la más reciente primero, con fecha y un adelanto; buscador; clic derecho para
  cambiar el nombre, mostrar en el Explorador o mover a la papelera de reciclaje.
- **Nota nueva** con Ctrl + N en la misma carpeta: escribes el nombre, Enter, y a escribir.
- Si otro programa cambia el archivo, se actualiza al volver a la ventana.
- Sigue el tema claro u oscuro de Windows. Sin archivo, abre la última nota.
- Funciona sin internet: todo va dentro del `.exe`.

## Atajos

| Atajo | Qué hace |
|---|---|
| Ctrl + N | Nota nueva en la carpeta |
| Ctrl + O | Abrir otra nota |
| Ctrl + S | Guardar ya (igual se guarda solo) |
| Ctrl + / | Formateado ↔ Markdown |
| Ctrl + L | Mostrar u ocultar la lista |
| Ctrl + Mayús + F | Buscar en la lista |
| Ctrl + Mayús + O | Esquema de títulos |
| Ctrl + clic | Abrir un enlace (web en el navegador, otra nota en otra ventana) |
| Doble clic en el título | Cambiar el nombre |

## Instalación

```powershell
cargo build --release
.\target\release\apunte.exe --instalar
```

Se copia a `%LOCALAPPDATA%\Programs\Apunte` (no pide administrador), se registra para abrir `.md` y `.markdown`,
pone un acceso en el menú Inicio y abre la página de Windows para elegirlo como **app predeterminada** (Windows no
deja que un programa se ponga solo como predeterminado: ahí eliges Apunte para `.md`).

`Apunte.exe --desinstalar` quita el registro y el acceso.

## Cómo está hecho

- **Rust** abre la ventana (sin marco de Windows, con esquinas redondeadas y sombra), sirve la interfaz desde el
  `.exe`, lee y guarda los archivos, y lista la carpeta.
- La interfaz usa **WebView2**, el motor web que ya trae Windows 10/11. Es lo único que muestra bien los diagramas
  Mermaid, que solo existen en JavaScript.
- El editor es **Vditor** en modo de renderizado instantáneo. `web/fusion.js` hace que solo se escriban las líneas
  editadas.
- Memoria: unos 170 MB propios con una nota abierta (el motor web, sin tarjeta gráfica y con un solo proceso de
  dibujo). Abre en unos 0,2 s. El `.exe` pesa 10,6 MB.

Pruebas: `cargo test` y `node pruebas/fusion.test.js`.

## Créditos

- [Vditor](https://github.com/Vanessa219/vditor) (MIT), con [Lute](https://github.com/88250/lute) (Mulan PSL v2),
  [Mermaid](https://github.com/mermaid-js/mermaid) (MIT), [KaTeX](https://github.com/KaTeX/KaTeX) (MIT) y
  [highlight.js](https://github.com/highlightjs/highlight.js) (BSD-3). Van sin cambios en `vendor/vditor`.
