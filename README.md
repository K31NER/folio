<p align="center">
  <img src="assets/icono.png" width="112" alt="Folio logo">
</p>

<h1 align="center">Folio</h1>

<p align="center">Native Markdown notes for Windows: light, instant, and editable right on the formatted text.</p>

<p align="center"><b>English</b> · <a href="README.es.md">Español</a></p>

<p align="center">
  <a href="https://github.com/K31NER/folio/releases/latest"><img src="https://img.shields.io/github/v/release/K31NER/folio?style=flat&label=release" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue?style=flat" alt="MIT license"></a>
  <a href="#install"><img src="https://img.shields.io/badge/platform-Windows%20x64-0078D4?style=flat" alt="Platform: Windows x64"></a>
  <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/made%20with-Rust-CE422B?style=flat&logo=rust&logoColor=white" alt="Made with Rust"></a>
</p>

A **Markdown** note reader and editor for Windows, in the style of macOS Notes: a compact window with the folder's notes
on one side and the open note on the other. You edit **directly on the formatted text** and it saves itself. It is
100% native, written in Rust and drawn without a browser: each window uses **between 5 and 12 MB** of its own memory.

The interface is currently in Spanish only; button and menu names are given below in parentheses.

<p align="center">
  <img src="docs/captura.png" width="760" alt="Folio in dark mode: the note list on the left and a formatted note with an image on the right">
</p>

## Your notes, tucked at the edge of the screen

Press **Ctrl + H** and the note slides away, leaving a small tab on the right edge of the screen, like a bookmark. Hover
over it to see which note it is, and click to bring it back. Tuck away as many as you like: they stack up, each with its
own color.

<p align="center">
  <img src="docs/separador.png" width="860" alt="The three tab styles at the right edge of the screen, with four tucked notes each: the one under the mouse slides out and shows its name">
</p>

## Features

- **Edit on the formatted text** (like Obsidian): the block under the cursor shows its marks (`#`, `-`, `**`…) dimmed,
  and everything else looks finished. **Ctrl + /** shows the raw Markdown.
- **Respects your file**: you edit the original text, so whatever you didn't touch stays byte for byte as it was,
  including Windows line endings and BOM. Opening a note doesn't modify it.
- **Autosave** 0.7 s after you stop typing, when you switch notes and on close. It writes to a temporary file and then
  swaps it for the original, so a note is never left half-written.
- **Mermaid diagrams** drawn in Rust: flowchart, sequence, state, Gantt, pie, class, entity relationship, mind map,
  timeline, journey and git.
- **LaTeX formulas**: `$…$` inside the text and `$$…$$` blocks, with KaTeX quality. Put the cursor in a block to see the
  LaTeX with the formula below it, updated as you type; mistakes show up in red.
- **Tables, tasks and code**: checkboxes you tick with a click, lists that continue on their own, syntax colors and
  `==highlighting==`.
- **Images**: images relative to the note are displayed; the ones you paste or drag in are saved to `imagenes/` next to
  the note.
- **Simple HTML**, like the kind found in READMEs: `<p align="center">`, `<img width>`, `<h1>`, `<br>`, `<b>`, `<kbd>`,
  links… It is drawn without a browser; put the cursor on it to see and edit the HTML.
- **Note list** for the folder, most recent first, with date and preview, plus a search box. Right-click to rename, show
  in Explorer or move to the Recycle Bin. The “×” on each note **removes it from the list** without deleting it: it comes
  back when you open it again, or from *Hidden* (“Ocultas”) at the bottom of the list.
- **Hide at the edge**: the window tucks away as a tab on the right edge of the screen. It peeks out when you hover over
  it and comes back with a click. Several hidden notes stack up.
  - In *Settings* (“Ajustes”, the gear or Ctrl + ,) you choose the tab style: a pill with the initial (“Píldora”), tinted
    glass (“Cristal”) or a line that opens into a card (“Línea que se abre”), and how much of it shows.
  - Each note can have its own color: right-click its tab.
- **[Highlight mode](#highlight-mode)** with five colors, notes and a searchable list.
- **Text width** in Settings: comfortable for reading (“Cómodo”), wide (“Amplio”) or the whole window (“Toda la ventana”).
- **Pin on top** of other windows, and **read mode** (the padlock): no accidental edits, and links open with one click.
- If another program changes the file, Folio refreshes it when you return to the window.
- Follows the Windows light or dark theme, or stays on the one you pick. Opened without a file, it shows your last note.

| Mermaid diagrams | LaTeX formulas |
|---|---|
| ![A Mermaid sequence diagram drawn inside a note](docs/diagramas.png) | ![LaTeX formulas inline and in blocks](docs/formulas.png) |

## Install

1. Download `Folio-<version>-x64.exe` from the [latest release](https://github.com/K31NER/folio/releases/latest). It is a
   single portable file, with no separate installer.
2. Double-click it to **try it without installing**. It opens your last note or, the first time, the list of notes in your
   Documents folder. Nothing is registered in Windows; it only keeps its settings in `%APPDATA%\Folio`.
3. To **install it** and open your `.md` files with a double click, run it once from PowerShell with `--instalar`. If you
   downloaded another version or use another folder, adjust the path:

   ```powershell
   & "$env:USERPROFILE\Downloads\Folio-0.2.0-x64.exe" --instalar
   ```

4. The Windows default apps page opens. Choose Folio for `.md` there: Windows doesn't let a program make itself the
   default.

> [!NOTE]
> The `.exe` is not code-signed, so Windows SmartScreen may warn you the first time. If you trust the download, choose
> **More info → Run anyway**. Each release includes `SHA256SUMS.txt`, which you can compare with
> `Get-FileHash <file>`.

`--instalar` copies the program to `%LOCALAPPDATA%\Programs\Folio` (no administrator rights needed), registers it for
`.md` and `.markdown`, and adds a Start menu shortcut. Once installed, you can delete the downloaded file. To **update**,
close Folio and repeat step 3 with the new version.

To **uninstall**, this command removes the registration and the shortcut:

```powershell
& "$env:LOCALAPPDATA\Programs\Folio\Folio.exe" --desinstalar
```

Then delete `%LOCALAPPDATA%\Programs\Folio` and, if you don't want to keep your settings, `%APPDATA%\Folio`. Check
`%APPDATA%\Folio\recuperadas` first: it may hold [recovered notes](#if-something-goes-wrong). Your other notes stay where
they are.

### Build from source

You need [Rust](https://rustup.rs) 1.95 or later with the MSVC build tools:

```powershell
git clone https://github.com/K31NER/folio.git
cd folio
cargo build --release
.\target\release\folio.exe --instalar
```

## Shortcuts

| Shortcut | What it does |
|---|---|
| Ctrl + N | New note in the folder |
| Ctrl + O | Open another note |
| Ctrl + S | Save now (it saves itself anyway) |
| Ctrl + W | Close the window |
| Ctrl + / | Formatted ↔ Markdown |
| Ctrl + E | Read mode |
| Ctrl + R | Highlight mode (1–5 color, N note, Delete to remove) |
| Ctrl + H | Hide at the edge |
| Ctrl + L | Show or hide the list |
| Ctrl + F | Search the list |
| Ctrl + Shift + O | Heading outline |
| Ctrl + , | Settings |
| Ctrl + B / I / K | Bold / italic / link |
| Ctrl + Z / Y | Undo / redo |
| Ctrl + wheel, Ctrl + + / − / 0 | Text size |
| Ctrl + click | Open a link (websites in the browser, another note in the same window) |
| F2 or double-click the title | Rename |

The [`ejemplos`](ejemplos) folder has sample notes, in Spanish, with diagrams, formulas and tasks to try all this.

## Highlight mode

**Ctrl + R**, or the button next to the padlock, works like marking up a book. The text can't be edited: you select and
pick one of five colors (or press 1–5), and **N** leaves a note that shows when you hover over it.

The side list then shows this note's highlights, with a search box (covering both text and notes) and a color filter; one
click jumps to the highlight. Ctrl + Z undoes a highlight or a note.

Everything stays inside the same `.md`, readable in any other program:

```markdown
==rate of change==<!--folio verde: it is the limit of the quotient-->
```

The comment is not visible on GitHub or in Obsidian. The color names in the file are `amarillo`, `verde`, `rosa`, `azul`
and `naranja` (yellow, green, pink, blue and orange).

## If something goes wrong

- If saving fails, what you wrote is kept in `%APPDATA%\Folio\recuperadas`.
- If another program changed the note while you were editing it, your version is saved and the other one is left beside it
  as `name (cambio externo).md`.
- If the file isn't UTF-8 (ANSI or UTF-16 from Notepad), it is saved in the same encoding.

## How it's built

- Its own **Win32** window (frameless, with Windows 11 rounded corners and shadow), software-rendered with
  [tiny-skia](https://github.com/linebender/tiny-skia). Text is laid out by
  [cosmic-text](https://github.com/pop-os/cosmic-text) with the Windows fonts (Segoe UI, Cascadia Mono).
- Markdown is read block by block with [pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark). Each block
  keeps a map between what you see and the bytes in the file, which is what makes editing on the formatted text possible.
- [merman](https://crates.io/crates/merman) (Mermaid written in Rust) turns diagrams into SVG and
  [resvg](https://github.com/linebender/resvg) draws them, on a separate thread so typing never stalls.
- [RaTeX](https://github.com/erweixin/RaTeX) (KaTeX rewritten in Rust, with its fonts inside the `.exe`) draws formulas in
  about 2 ms each. Inline ones take up a gap of the exact width in the text and are painted on top, aligned with the
  baseline.
- **Memory** (optimized build, measured with the sample notes): 5 MB of its own with a shopping list, 9 MB with an image
  and a diagram, 12 MB with six diagrams (19–32 MB counting shared Windows libraries). Hidden at the edge it drops further.
- It opens in about 0.1 s. The `.exe` is about 29 MB and needs nothing else.

| File in `src` | Contents |
|---|---|
| `ventana.rs`, `separador.rs` | The window, and the tab at the edge of the screen |
| `doc.rs`, `html.rs`, `resaltes.rs` | Reading Markdown, simple HTML and highlights |
| `editor.rs`, `nota.rs` | Editing the text; opening, saving and listing notes |
| `disposicion.rs`, `letras.rs`, `pincel.rs`, `tema.rs` | Layout, text, drawing and colors |
| `taller.rs`, `formula.rs` | Images and diagrams in the background, and formulas |
| `instalar.rs`, `sistema.rs` | `--instalar`, `--desinstalar` and Windows integration |

Run the tests with `cargo test`.

## License

[MIT](LICENSE). The libraries it includes keep their own licenses.
