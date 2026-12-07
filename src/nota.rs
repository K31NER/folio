//! El archivo abierto: leerlo, guardarlo sin dejarlo a medias y respetar cómo venía (saltos de línea de
//! Windows, BOM). Más las notas recientes y el tamaño de la ventana.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const BOM: &str = "\u{feff}";

pub struct Nota {
    pub ruta: PathBuf,
    /// Venía con \r\n: se guarda igual (el editor trabaja con \n).
    crlf: bool,
    bom: bool,
    /// Fecha de la última vez que se leyó o guardó: si cambia, otro programa lo tocó.
    pub fecha: Option<SystemTime>,
}

fn fecha(ruta: &Path) -> Option<SystemTime> {
    std::fs::metadata(ruta).and_then(|m| m.modified()).ok()
}

impl Nota {
    pub fn abrir(ruta: &Path) -> std::io::Result<(Nota, String)> {
        let ruta = std::path::absolute(ruta)?;
        let bytes = std::fs::read(&ruta)?;
        let mut texto = String::from_utf8_lossy(&bytes).into_owned();
        let bom = texto.starts_with(BOM);
        if bom {
            texto.drain(..BOM.len());
        }
        let crlf = texto.contains("\r\n");
        if crlf {
            texto = texto.replace("\r\n", "\n");
        }
        let fecha = fecha(&ruta);
        Ok((Nota { ruta, crlf, bom, fecha }, texto))
    }

    pub fn nueva(ruta: &Path) -> std::io::Result<Nota> {
        let ruta = std::path::absolute(ruta)?;
        if !ruta.exists() {
            std::fs::write(&ruta, "")?;
        }
        Ok(Nota::abrir(&ruta)?.0)
    }

    pub fn carpeta(&self) -> &Path {
        self.ruta.parent().unwrap_or(Path::new("."))
    }

    pub fn nombre(&self) -> String {
        self.ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// Escribe en un archivo al lado y lo cambia por el original: si algo falla a la mitad, la nota sigue entera.
    pub fn guardar(&mut self, texto: &str) -> std::io::Result<()> {
        let mut salida = String::with_capacity(texto.len() + 64);
        if self.bom {
            salida.push_str(BOM);
        }
        if self.crlf {
            salida.push_str(&texto.replace('\n', "\r\n"));
        } else {
            salida.push_str(texto);
        }
        let mut temporal = self.ruta.clone().into_os_string();
        temporal.push(".apunte-tmp");
        let temporal = PathBuf::from(temporal);
        std::fs::write(&temporal, salida.as_bytes())?;
        if let Err(e) = std::fs::rename(&temporal, &self.ruta) {
            let _ = std::fs::remove_file(&temporal);
            return Err(e);
        }
        self.fecha = fecha(&self.ruta);
        Ok(())
    }

    /// Si otro programa lo cambió desde la última vez, el texto nuevo.
    pub fn cambio_externo(&mut self) -> Option<String> {
        let ahora = fecha(&self.ruta)?;
        if Some(ahora) == self.fecha {
            return None;
        }
        let (n, texto) = Nota::abrir(&self.ruta).ok()?;
        *self = n;
        Some(texto)
    }
}

/// %APPDATA%\Apunte (recientes, ventana).
pub fn carpeta_datos() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let c = base.join("Apunte");
    let _ = std::fs::create_dir_all(&c);
    c
}

fn leer<T: for<'a> Deserialize<'a> + Default>(nombre: &str) -> T {
    std::fs::read(carpeta_datos().join(nombre)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn escribir<T: Serialize>(nombre: &str, v: &T) {
    if let Ok(b) = serde_json::to_vec_pretty(v) {
        let _ = std::fs::write(carpeta_datos().join(nombre), b);
    }
}

const MAX_RECIENTES: usize = 8;

/// Las notas abiertas hace poco que todavía existen (la más reciente primero).
pub fn recientes() -> Vec<PathBuf> {
    let v: Vec<PathBuf> = leer("recientes.json");
    v.into_iter().filter(|p| p.is_file()).collect()
}

pub fn recordar(ruta: &Path) {
    let mut v: Vec<PathBuf> = leer("recientes.json");
    v.retain(|p| p != ruta);
    v.insert(0, ruta.to_path_buf());
    v.truncate(MAX_RECIENTES);
    escribir("recientes.json", &v);
}

#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct Tamano {
    pub ancho: f64,
    pub alto: f64,
}

/// El tamaño que dejó el usuario la última vez (None la primera vez: se calcula según la pantalla).
pub fn tamano() -> Option<Tamano> {
    let b = std::fs::read(carpeta_datos().join("ventana.json")).ok()?;
    let t: Tamano = serde_json::from_slice(&b).ok()?;
    Some(Tamano { ancho: t.ancho.clamp(560.0, 2400.0), alto: t.alto.clamp(400.0, 1800.0) })
}

pub fn guardar_tamano(t: Tamano) {
    escribir("ventana.json", &t);
}

/// Una nota de la carpeta, para la barra lateral.
#[derive(Serialize)]
pub struct Item {
    pub nombre: String,
    pub ruta: String,
    /// Milisegundos desde 1970 (la fecha la formatea la página).
    pub fecha: u64,
    pub resumen: String,
}

pub fn es_md(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
}

/// Las notas .md de una carpeta, la más reciente primero (como Notas).
pub fn listar(carpeta: &Path) -> Vec<Item> {
    let Ok(rd) = std::fs::read_dir(carpeta) else { return vec![] };
    let mut v: Vec<Item> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && es_md(p))
        .take(500)
        .map(|p| {
            let fecha = fecha(&p).and_then(|f| f.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0);
            Item {
                nombre: p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                ruta: p.to_string_lossy().into_owned(),
                fecha,
                resumen: resumen(&p),
            }
        })
        .collect();
    v.sort_by(|a, b| b.fecha.cmp(&a.fecha));
    v
}

/// La primera línea con texto que no sea el título, sin los signos de Markdown.
fn resumen(p: &Path) -> String {
    use std::io::Read as _;
    let mut buf = vec![0u8; 4096];
    let n = std::fs::File::open(p).and_then(|mut f| f.read(&mut buf)).unwrap_or(0);
    let texto = String::from_utf8_lossy(&buf[..n]);
    let mut en_codigo = false;
    for linea in texto.lines().map(str::trim) {
        if linea.starts_with("```") {
            en_codigo = !en_codigo;
            continue;
        }
        if en_codigo || linea.is_empty() || linea.starts_with('#') || linea.starts_with("---") || linea.starts_with("![") || linea.starts_with('|') {
            continue;
        }
        let limpio: String = linea
            .trim_start_matches(['-', '*', '+', '>', ' '])
            .trim_start_matches("[ ] ")
            .trim_start_matches("[x] ")
            .trim_start_matches("[X] ")
            .replace(['*', '`', '_', '='], "");
        return limpio.chars().take(90).collect();
    }
    String::new()
}

/// Un nombre libre en la carpeta: «Sin título.md», «Sin título 2.md»…
pub fn nombre_libre(carpeta: &Path, base: &str) -> PathBuf {
    let mut i = 1;
    loop {
        let n = if i == 1 { format!("{base}.md") } else { format!("{base} {i}.md") };
        let p = carpeta.join(n);
        if !p.exists() {
            return p;
        }
        i += 1;
    }
}

/// Nombre de archivo válido en Windows a partir de lo que escribió el usuario (sin la extensión).
pub fn nombre_valido(nombre: &str) -> Option<String> {
    let limpio: String = nombre.trim().chars().filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control()).collect();
    let limpio = limpio.trim().trim_end_matches('.').trim().to_string();
    let reservado = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "LPT1", "LPT2"].iter().any(|r| r.eq_ignore_ascii_case(&limpio));
    (!limpio.is_empty() && !reservado && limpio.len() <= 150).then_some(limpio)
}

impl Nota {
    /// Cambia el nombre del archivo (en la misma carpeta).
    pub fn renombrar(&mut self, nombre: &str) -> Result<(), String> {
        let n = nombre_valido(nombre).ok_or("Ese nombre no sirve para un archivo.")?;
        let ext = self.ruta.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_else(|| "md".into());
        let nueva = self.carpeta().join(format!("{n}.{ext}"));
        if nueva == self.ruta {
            return Ok(());
        }
        if nueva.exists() && !nueva.to_string_lossy().eq_ignore_ascii_case(&self.ruta.to_string_lossy()) {
            return Err(format!("Ya hay una nota llamada «{n}»."));
        }
        std::fs::rename(&self.ruta, &nueva).map_err(|e| e.to_string())?;
        self.ruta = nueva;
        Ok(())
    }
}

/// A la papelera de reciclaje (se puede recuperar).
pub fn papelera(ruta: &Path) -> bool {
    use windows_sys::Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW};
    let desde: Vec<u16> = ruta.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = desde.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16;
    unsafe { SHFileOperationW(&mut op) == 0 && op.fAnyOperationsAborted == 0 }
}

use std::os::windows::ffi::OsStrExt as _;

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn respeta_crlf_y_bom() {
        let dir = std::env::temp_dir().join(format!("apunte-prueba-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ruta = dir.join("a.md");
        std::fs::write(&ruta, "\u{feff}# Hola\r\n\r\nlinea\r\n").unwrap();
        let (mut n, texto) = Nota::abrir(&ruta).unwrap();
        assert_eq!(texto, "# Hola\n\nlinea\n");
        n.guardar("# Hola\n\notra\n").unwrap();
        assert_eq!(std::fs::read_to_string(&ruta).unwrap(), "\u{feff}# Hola\r\n\r\notra\r\n");
        assert!(!dir.join("a.md.apunte-tmp").exists());
        assert!(n.cambio_externo().is_none());
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&ruta, "cambiado").unwrap();
        assert_eq!(n.cambio_externo().as_deref(), Some("cambiado"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nombres_validos() {
        assert_eq!(nombre_valido("  Ideas: 2026?  ").as_deref(), Some("Ideas 2026"));
        assert_eq!(nombre_valido("con"), None);
        assert_eq!(nombre_valido(" ... "), None);
    }

    #[test]
    fn resumen_salta_titulo_y_codigo() {
        let dir = std::env::temp_dir().join(format!("apunte-resumen-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("n.md");
        std::fs::write(&p, "# Título

```
codigo
```
- [ ] **Comprar** pan
").unwrap();
        assert_eq!(resumen(&p), "Comprar pan");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
