//! Mete en el .exe la interfaz (web/) y Vditor (vendor/vditor/dist), para no depender de archivos sueltos ni de
//! internet, y le pone el ícono.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn recorrer(dir: &Path, salida: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).expect("carpeta de recursos").flatten() {
        let p = e.path();
        if p.is_dir() {
            recorrer(&p, salida);
        } else {
            salida.push(p);
        }
    }
}

fn main() {
    let raiz = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let mut codigo = String::from("pub static RECURSOS: &[(&str, &[u8])] = &[\n");
    for (carpeta, prefijo) in [("web", ""), ("vendor/vditor/dist", "/dist")] {
        let base = raiz.join(carpeta);
        println!("cargo:rerun-if-changed={}", base.display());
        let mut archivos = vec![];
        recorrer(&base, &mut archivos);
        archivos.sort();
        for a in archivos {
            let rel = a.strip_prefix(&base).unwrap().to_string_lossy().replace('\\', "/");
            let _ = writeln!(codigo, "    ({:?}, include_bytes!({:?})),", format!("{prefijo}/{rel}"), a.to_string_lossy());
        }
    }
    codigo.push_str("];\n");
    std::fs::write(PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("recursos.rs"), codigo).unwrap();

    println!("cargo:rerun-if-changed=assets/icono.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/icono.ico");
        r.compile().expect("no se pudo poner el ícono");
    }
}
