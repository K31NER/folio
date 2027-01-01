//! El archivo abierto: leerlo, guardarlo sin dejarlo a medias y respetar cómo venía (saltos de línea de
//! Windows, BOM). Más las notas recientes y el tamaño de la ventana.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const BOM: &str = "\u{feff}";

/// Cómo venía codificado el archivo: se guarda igual.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Cod {
    Utf8,
    /// UTF-16 LE con BOM (el «Unicode» del Bloc de notas).
    Utf16,
    /// No era UTF-8 válido: Windows-1252.
    Ansi,
}

/// Bytes 0x80–0x9F de Windows-1252 (los indefinidos se quedan como el mismo código, así vuelven igual).
const W1252: [u16; 32] = [
    0x20AC, 0x0081, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x008D, 0x017D, 0x008F,
    0x0090, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x009D, 0x017E, 0x0178,
];

fn decodificar(bytes: Vec<u8>) -> (String, Cod) {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let u: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return (String::from_utf16_lossy(&u), Cod::Utf16);
    }
    match String::from_utf8(bytes) {
        Ok(t) => (t, Cod::Utf8),
        Err(e) => {
            let t = e
                .into_bytes()
                .iter()
                .map(|&b| match b {
                    0x80..=0x9F => char::from_u32(W1252[(b - 0x80) as usize] as u32).unwrap_or('?'),
                    _ => b as char,
                })
                .collect();
            (t, Cod::Ansi)
        }
    }
}

fn codificar(t: &str, cod: Cod) -> std::io::Result<Vec<u8>> {
    Ok(match cod {
        Cod::Utf8 => t.as_bytes().to_vec(),
        Cod::Utf16 => [0xFF, 0xFE].into_iter().chain(t.encode_utf16().flat_map(|u| u.to_le_bytes())).collect(),
        Cod::Ansi => {
            let mut v = Vec::with_capacity(t.len());
            for c in t.chars() {
                let u = c as u32;
                let b = if u < 0x80 || (0xA0..=0xFF).contains(&u) {
                    Some(u as u8)
                } else {
                    W1252.iter().position(|&x| x as u32 == u).map(|i| 0x80 + i as u8)
                };
                match b {
                    Some(b) => v.push(b),
                    None => {
                        return Err(std::io::Error::other(format!(
                            "la nota está en ANSI y «{c}» no cabe en esa codificación (ábrela en el Bloc de notas y guárdala como UTF-8)"
                        )))
                    }
                }
            }
            v
        }
    })
}

/// Mueve `de` a `a` y no vuelve hasta que está en el disco. Con `reemplazar`, pisa `a` si existe.
fn mover(de: &Path, a: &Path, reemplazar: bool) -> std::io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH};
    let w = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
    let banderas = MOVEFILE_WRITE_THROUGH | if reemplazar { MOVEFILE_REPLACE_EXISTING } else { 0 };
    if unsafe { MoveFileExW(w(de).as_ptr(), w(a).as_ptr(), banderas) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

pub struct Nota {
    pub ruta: PathBuf,
    /// Venía con \r\n: se guarda igual (el editor trabaja con \n).
    crlf: bool,
    bom: bool,
    cod: Cod,
    /// Si al guardar se vio que otro programa había cambiado el archivo, dónde quedó esa versión.
    pub conflicto: Option<PathBuf>,
    /// Fecha de la última vez que se leyó o guardó: si cambia, otro programa lo tocó.
    pub fecha: Option<SystemTime>,
}

fn fecha(ruta: &Path) -> Option<SystemTime> {
    std::fs::metadata(ruta).and_then(|m| m.modified()).ok()
}

impl Nota {
    pub fn abrir(ruta: &Path) -> std::io::Result<(Nota, String)> {
        let ruta = std::path::absolute(ruta)?;
        let (mut texto, cod) = decodificar(std::fs::read(&ruta)?);
        let bom = cod == Cod::Utf8 && texto.starts_with(BOM);
        if bom {
            texto.drain(..BOM.len());
        }
        let crlf = texto.contains("\r\n");
        if crlf {
            texto = texto.replace("\r\n", "\n");
        }
        let fecha = fecha(&ruta);
        Ok((Nota { ruta, crlf, bom, cod, conflicto: None, fecha }, texto))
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

    #[allow(dead_code)]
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
        let bytes = codificar(&salida, self.cod)?;
        // Otro programa lo cambió desde que lo leímos: esa versión se guarda aparte en vez de perderse.
        if let (Some(antes), Some(ahora)) = (self.fecha, fecha(&self.ruta)) {
            if antes != ahora {
                let base = self.ruta.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let copia = nombre_libre(self.carpeta(), &format!("{base} (cambio externo)"));
                std::fs::copy(&self.ruta, &copia)?;
                self.conflicto = Some(copia);
            }
        }
        let mut temporal = self.ruta.clone().into_os_string();
        temporal.push(".folio-tmp");
        let temporal = PathBuf::from(temporal);
        let escrito = (|| {
            use std::io::Write as _;
            let mut f = std::fs::File::create(&temporal)?;
            f.write_all(&bytes)?;
            f.sync_all()
        })();
        if let Err(e) = escrito.and_then(|_| mover(&temporal, &self.ruta, true)) {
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

/// %APPDATA%\Folio (recientes, ventana, preferencias). La primera vez se trae la de cuando se llamaba «Apunte».
pub fn carpeta_datos() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let c = base.join("Folio");
    let viejo = base.join("Apunte");
    if !c.exists() && viejo.is_dir() {
        let _ = std::fs::rename(&viejo, &c);
    }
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

/// Clave para comparar rutas en Windows (sin distinguir mayúsculas).
pub fn clave(ruta: &Path) -> String {
    ruta.to_string_lossy().to_lowercase()
}

/// Las notas que el usuario quitó de la lista (el archivo sigue ahí).
pub fn ocultas() -> std::collections::HashSet<String> {
    let v: Vec<String> = leer("ocultas.json");
    v.into_iter().collect()
}

/// Quita una nota de la lista (y de las recientes) o la devuelve.
pub fn ocultar(ruta: &Path, si: bool) {
    let mut v: Vec<String> = leer("ocultas.json");
    let k = clave(ruta);
    v.retain(|p| *p != k);
    if si {
        v.push(k);
        let mut r: Vec<PathBuf> = leer("recientes.json");
        r.retain(|p| p != ruta);
        escribir("recientes.json", &r);
    }
    escribir("ocultas.json", &v);
}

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

/// Lo que el usuario dejó elegido (lista lateral visible, tamaño de la letra).
#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct Preferencias {
    #[serde(default = "si")]
    pub lateral: bool,
    #[serde(default = "uno")]
    pub zoom: f32,
    /// Cuánto asoma el separador en el borde: 0 discreto, 1 medio, 2 amplio, 3 completo.
    #[serde(default)]
    pub asomo: u8,
    /// Estilo de la etiqueta: 0 píldora, 1 cristal, 2 línea que se abre.
    #[serde(default)]
    pub estilo: u8,
    /// Tema: 0 como Windows, 1 claro, 2 oscuro.
    #[serde(default)]
    pub tema: u8,
    /// Ancho del texto: 0 cómodo, 1 amplio, 2 toda la ventana.
    #[serde(default)]
    pub ancho: u8,
}

fn si() -> bool {
    true
}

fn uno() -> f32 {
    1.0
}

impl Default for Preferencias {
    fn default() -> Self {
        Preferencias { lateral: true, zoom: 1.0, asomo: 0, estilo: 0, tema: 0, ancho: 0 }
    }
}

pub fn preferencias() -> Preferencias {
    let mut p: Preferencias = leer("preferencias.json");
    p.zoom = p.zoom.clamp(0.7, 1.8);
    p
}

/// Color de la etiqueta del separador de cada nota (índice en `tema::COLORES_ETIQUETA`; 0 = el naranja de siempre).
pub fn color_etiqueta(ruta: &Path) -> u8 {
    let m: std::collections::HashMap<String, u8> = leer("colores.json");
    m.get(&clave_color(ruta)).copied().unwrap_or(0)
}

pub fn guardar_color_etiqueta(ruta: &Path, color: u8) {
    let mut m: std::collections::HashMap<String, u8> = leer("colores.json");
    if color == 0 {
        m.remove(&clave_color(ruta));
    } else {
        m.insert(clave_color(ruta), color);
    }
    escribir("colores.json", &m);
}

fn clave_color(ruta: &Path) -> String {
    ruta.to_string_lossy().to_lowercase()
}

pub fn guardar_preferencias(p: Preferencias) {
    escribir("preferencias.json", &p);
}

/// Una nota de la carpeta, para la barra lateral.
#[derive(Serialize, Clone)]
pub struct Item {
    pub nombre: String,
    pub ruta: String,
    /// Milisegundos desde 1970 (la fecha la formatea la página).
    pub fecha: u64,
    pub resumen: String,
}

/// El nombre que se enseña: sin la extensión, o entero en los que no son Markdown (.env.local).
pub fn titulo(ruta: &Path) -> String {
    let n = if crate::doc::formato(ruta).is_some() { ruta.file_name() } else { ruta.file_stem() };
    n.map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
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
pub fn resumen(p: &Path) -> String {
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
        if en_codigo || linea.is_empty() || linea.starts_with('#') || linea.starts_with("---") || linea.starts_with("![") || linea.starts_with('|') || linea.starts_with("$$") {
            continue;
        }
        // Sin etiquetas HTML (<p align="center">…): si no queda texto, la línea no sirve de adelanto.
        let mut sin_html = String::new();
        let mut dentro = false;
        for c in linea.chars() {
            match c {
                '<' => dentro = true,
                '>' if dentro => dentro = false,
                _ if !dentro => sin_html.push(c),
                _ => {}
            }
        }
        let sin_html = crate::html::entidades(sin_html.trim());
        if sin_html.is_empty() {
            continue;
        }
        let limpio: String = sin_html
            .trim_start_matches(['-', '*', '+', '>', ' '])
            .trim_start_matches("[ ] ")
            .trim_start_matches("[x] ")
            .trim_start_matches("[X] ")
            .replace("==", "")
            .replace(['*', '`', '_'], "");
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
        let archivo = if crate::doc::formato(&self.ruta).is_some() {
            n.clone()
        } else {
            format!("{n}.{}", self.ruta.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_else(|| "md".into()))
        };
        let nueva = self.carpeta().join(archivo);
        if nueva == self.ruta {
            return Ok(());
        }
        if nueva.exists() && !nueva.to_string_lossy().eq_ignore_ascii_case(&self.ruta.to_string_lossy()) {
            return Err(format!("Ya hay una nota llamada «{n}»."));
        }
        mover(&self.ruta, &nueva, false).map_err(|e| e.to_string())?;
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
    fn respeta_ansi_y_utf16() {
        let dir = std::env::temp_dir().join(format!("folio-cod-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ansi = dir.join("ansi.md");
        std::fs::write(&ansi, b"canci\xf3n \x80 \x81\r\n").unwrap();
        let (mut n, t) = Nota::abrir(&ansi).unwrap();
        assert_eq!(t, "canción € \u{81}\n");
        n.guardar(&t).unwrap();
        assert_eq!(std::fs::read(&ansi).unwrap(), b"canci\xf3n \x80 \x81\r\n");
        assert!(n.guardar("日本").is_err());
        assert_eq!(std::fs::read(&ansi).unwrap(), b"canci\xf3n \x80 \x81\r\n");
        let u = dir.join("u16.md");
        let orig: Vec<u8> = [0xFF, 0xFE].into_iter().chain("ñ 😀\r\n".encode_utf16().flat_map(|x| x.to_le_bytes())).collect();
        std::fs::write(&u, &orig).unwrap();
        let (mut n, t) = Nota::abrir(&u).unwrap();
        assert_eq!(t, "ñ 😀\n");
        n.guardar(&t).unwrap();
        assert_eq!(std::fs::read(&u).unwrap(), orig);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn guarda_aparte_el_cambio_externo() {
        let dir = std::env::temp_dir().join(format!("folio-conf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let r = dir.join("c.md");
        std::fs::write(&r, "uno").unwrap();
        let (mut n, _) = Nota::abrir(&r).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(&r, "de fuera").unwrap();
        n.guardar("mío").unwrap();
        assert_eq!(std::fs::read_to_string(&r).unwrap(), "mío");
        let copia = n.conflicto.clone().unwrap();
        assert_eq!(std::fs::read_to_string(&copia).unwrap(), "de fuera");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn respeta_crlf_y_bom() {
        let dir = std::env::temp_dir().join(format!("folio-prueba-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ruta = dir.join("a.md");
        std::fs::write(&ruta, "\u{feff}# Hola\r\n\r\nlinea\r\n").unwrap();
        let (mut n, texto) = Nota::abrir(&ruta).unwrap();
        assert_eq!(texto, "# Hola\n\nlinea\n");
        n.guardar("# Hola\n\notra\n").unwrap();
        assert_eq!(std::fs::read_to_string(&ruta).unwrap(), "\u{feff}# Hola\r\n\r\notra\r\n");
        assert!(!dir.join("a.md.folio-tmp").exists());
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
        let dir = std::env::temp_dir().join(format!("folio-resumen-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("n.md");
        std::fs::write(&p, "# Título

```
codigo
```
- [ ] **Comprar** pan
").unwrap();
        assert_eq!(resumen(&p), "Comprar pan");
        std::fs::write(&p, "<p align=\"center\">
  <img src=\"a.png\">
</p>

<p>Notas &amp; más</p>
").unwrap();
        assert_eq!(resumen(&p), "Notas & más");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nombre_entero_si_va_tal_cual() {
        assert_eq!(titulo(Path::new(r"C:\p\Ideas.md")), "Ideas");
        assert_eq!(titulo(Path::new(r"C:\p\.env.local")), ".env.local");
        assert_eq!(titulo(Path::new(r"C:\p\.gitignore")), ".gitignore");
        let d = std::env::temp_dir().join(format!("folio-plano-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let r = d.join(".env");
        std::fs::write(&r, "\u{feff}A=1\r\nB=2\r\n").unwrap();
        let (mut n, t) = Nota::abrir(&r).unwrap();
        assert_eq!(t, "A=1\nB=2\n");
        n.renombrar(".env.local").unwrap();
        assert_eq!(n.ruta, d.join(".env.local"));
        n.guardar(&t.replace('2', "3")).unwrap();
        assert_eq!(std::fs::read(&n.ruta).unwrap(), "\u{feff}A=1\r\nB=3\r\n".as_bytes());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
