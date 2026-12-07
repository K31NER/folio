// Sin consola: es una ventana.
#![windows_subsystem = "windows"]

//! Apunte: abre un .md en una ventana pequeña, lo muestra formateado y se edita ahí mismo (Vditor, modo de
//! renderizado instantáneo). Rust abre la ventana, sirve la interfaz y las imágenes, y guarda.

mod instalar;
mod nota;
mod ventana;

fn main() {
    let mut args = std::env::args_os().skip(1);
    match args.next() {
        Some(a) if a == "--instalar" => instalar::instalar(),
        Some(a) if a == "--desinstalar" => instalar::desinstalar(),
        primero => ventana::correr(primero.map(std::path::PathBuf::from)),
    }
}
