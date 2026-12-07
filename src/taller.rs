//! Un hilo aparte para lo lento: dibujar diagramas Mermaid (merman → SVG → resvg) y abrir imágenes.
//! La ventana pide, sigue respondiendo y se repinta cuando llega el resultado.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use tiny_skia::Pixmap;

pub const WM_TALLER: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 1;

pub enum Estado {
    Pendiente,
    /// Tamaño natural (en píxeles de pantalla, ya con la escala si es un diagrama).
    Listo { w: u32, h: u32 },
    Error(String),
}

pub struct Recurso {
    pub estado: Estado,
    pub pixmap: Option<Pixmap>,
}

pub enum Pedido {
    Diagrama { clave: u64, codigo: String, oscuro: bool, escala: f32 },
    Imagen { clave: u64, ruta: PathBuf, max: u32 },
}

struct Hecho {
    clave: u64,
    resultado: Result<(Pixmap, u32, u32), String>,
}

pub struct Taller {
    tx: Sender<Pedido>,
    rx: Receiver<Hecho>,
}

pub fn clave<T: Hash>(v: T) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

impl Taller {
    pub fn nuevo(hwnd: isize) -> Self {
        let (tx, rx_p) = channel::<Pedido>();
        let (tx_h, rx) = channel::<Hecho>();
        std::thread::Builder::new()
            .name("taller".into())
            .stack_size(8 << 20)
            .spawn(move || {
                let mut motores: HashMap<bool, merman::Renderer> = HashMap::new();
                let mut opciones: Option<resvg::usvg::Options> = None;
                while let Ok(p) = rx_p.recv() {
                    let clave = match &p {
                        Pedido::Diagrama { clave, .. } | Pedido::Imagen { clave, .. } => *clave,
                    };
                    // Un fallo dentro de merman, resvg o image no debe matar el hilo (ni la app).
                    let hecho = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match p {
                        Pedido::Diagrama { codigo, oscuro, escala, .. } => {
                            let motor = motores.entry(oscuro).or_insert_with(|| motor(oscuro));
                            let op = opciones.get_or_insert_with(opciones_svg);
                            diagrama(motor, op, &codigo, escala)
                        }
                        Pedido::Imagen { ruta, max, .. } => imagen(&ruta, max),
                    }));
                    let resultado = hecho.unwrap_or_else(|_| {
                        motores.clear();
                        Err("No se pudo dibujar.".into())
                    });
                    if tx_h.send(Hecho { clave, resultado }).is_err() {
                        break;
                    }
                    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(hwnd as _, WM_TALLER, 0, 0) };
                }
            })
            .expect("hilo del taller");
        Taller { tx, rx }
    }

    pub fn pedir(&self, p: Pedido) {
        let _ = self.tx.send(p);
    }

    /// Lo que ya terminó, para guardarlo en los recursos.
    pub fn recoger(&self, recursos: &mut HashMap<u64, Recurso>) -> bool {
        let mut algo = false;
        for h in self.rx.try_iter() {
            algo = true;
            let r = match h.resultado {
                Ok((p, w, h)) => Recurso { estado: Estado::Listo { w, h }, pixmap: Some(p) },
                Err(e) => Recurso { estado: Estado::Error(e), pixmap: None },
            };
            recursos.insert(h.clave, r);
        }
        algo
    }
}

fn motor(oscuro: bool) -> merman::Renderer {
    use merman::theme::{Appearance, BuiltinPreset, ThemeSelection};
    let apariencia = if oscuro { Appearance::Dark } else { Appearance::Light };
    merman::Renderer::builder()
        .fast_defaults()
        .with_native_theme(ThemeSelection::preset(BuiltinPreset::Studio, Some(apariencia)))
        .with_background(merman::theme::Color::rgba(0, 0, 0, 0))
        .build()
        .expect("merman")
}

fn opciones_svg() -> resvg::usvg::Options<'static> {
    let mut db = resvg::usvg::fontdb::Database::new();
    let dir = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| r"C:\Windows".into()).join("Fonts");
    for f in ["segoeui.ttf", "seguisb.ttf", "segoeuib.ttf", "segoeuii.ttf", "CascadiaMono.ttf", "consola.ttf", "seguiemj.ttf", "seguisym.ttf"] {
        let _ = db.load_font_file(dir.join(f));
    }
    db.set_sans_serif_family("Segoe UI");
    db.set_serif_family("Segoe UI");
    db.set_monospace_family("Consolas");
    resvg::usvg::Options { fontdb: std::sync::Arc::new(db), font_family: "Segoe UI".into(), ..Default::default() }
}

fn diagrama(motor: &merman::Renderer, op: &resvg::usvg::Options, codigo: &str, escala: f32) -> Result<(Pixmap, u32, u32), String> {
    let svg = motor.render_svg(codigo).map_err(|e| e.to_string())?;
    let arbol = resvg::usvg::Tree::from_str(svg.svg(), op).map_err(|e| e.to_string())?;
    let t = arbol.size();
    let k = escala.min(2400.0 / t.width().max(1.0)).min(3000.0 / t.height().max(1.0));
    let (w, h) = ((t.width() * k).ceil().max(1.0) as u32, (t.height() * k).ceil().max(1.0) as u32);
    let mut p = Pixmap::new(w, h).ok_or("diagrama vacío")?;
    resvg::render(&arbol, tiny_skia::Transform::from_scale(k, k), &mut p.as_mut());
    Ok((p, w, h))
}

/// Abre la imagen y, si es más ancha que `max`, la reduce (se guarda reducida: así ocupa poco).
fn imagen(ruta: &std::path::Path, max: u32) -> Result<(Pixmap, u32, u32), String> {
    let lector = image::ImageReader::open(ruta).map_err(|_| "no se encontró".to_string())?;
    let img = lector.with_guessed_format().map_err(|e| e.to_string())?.decode().map_err(|e| e.to_string())?;
    let (nw, nh) = (img.width(), img.height());
    let img = if nw > max {
        img.resize(max, ((nh as u64 * max as u64) / nw.max(1) as u64).max(1) as u32, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut rgba = img.into_rgba8();
    for px in rgba.pixels_mut() {
        let a = px[3] as u32;
        if a < 255 {
            for c in 0..3 {
                px[c] = (px[c] as u32 * a / 255) as u8;
            }
        }
    }
    let (w, h) = rgba.dimensions();
    let p = Pixmap::from_vec(rgba.into_raw(), tiny_skia::IntSize::from_wh(w, h).ok_or("imagen vacía")?).ok_or("imagen inválida")?;
    Ok((p, nw, nh))
}
