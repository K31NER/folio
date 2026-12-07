// Sin consola: es una ventana.
#![windows_subsystem = "windows"]

//! Folio: abre un .md en una ventana pequeña, lo muestra formateado y se edita ahí mismo. Todo nativo
//! (ventana de Windows, dibujo por software, Mermaid y fórmulas en Rust) para que cada ventana gaste poca memoria.

mod disposicion;
mod doc;
mod editor;
mod formula;
mod html;
mod resaltes;
mod instalar;
mod letras;
mod nota;
mod pincel;
mod separador;
mod sistema;
mod taller;
mod tema;
mod ventana;

fn main() {
    // Si algo falla, que quede escrito (no hay consola donde verlo).
    std::panic::set_hook(Box::new(|info| {
        use std::io::Write as _;
        let ruta = nota::carpeta_datos().join("errores.log");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(ruta) {
            let _ = writeln!(f, "{info}");
        }
        sistema::registro(&format!("pánico: {info}"));
    }));
    let mut args = std::env::args_os().skip(1);
    match args.next() {
        Some(a) if a == "--instalar" => instalar::instalar(),
        Some(a) if a == "--desinstalar" => instalar::desinstalar(),
        primero => ventana::correr(primero.map(std::path::PathBuf::from)),
    }
}
