//! La ventana: sin marco de Windows (la barra la dibuja la página), redondeada y con sombra, con el motor web
//! de Windows (WebView2) y la interfaz embebida en el .exe. La página habla con Rust por mensajes (guardar,
//! abrir, imágenes pegadas, mover la ventana…) y Rust le responde llamando a `Apunte.*`.

use crate::nota::{self, Nota};
use base64::Engine as _;
use serde::Deserialize;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Icon, ResizeDirection, Window, WindowBuilder};
use wry::http::{Request, Response, header::CONTENT_TYPE};
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};

include!(concat!(env!("OUT_DIR"), "/recursos.rs"));

const ORIGEN: &str = "http://apunte.localhost";
/// Las imágenes de la nota se piden como /nota/<ruta relativa a su carpeta>.
const NOTA: &str = "/nota/";
/// Menos memoria: un solo proceso de dibujo, sin tarjeta gráfica (para texto no hace falta), la red dentro del
/// proceso principal y sin los extras de Edge. Con APUNTE_ARGS se pueden probar otros.
const ARGS_NAVEGADOR: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,AutofillServerCommunication,Translate,CalculateNativeWinOcclusion      --renderer-process-limit=1 --disable-background-networking --disable-gpu --enable-features=NetworkServiceInProcess2 --disable-crash-reporter";

enum Ev {
    Ipc(String),
}

#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
enum Mensaje {
    /// La página cargó: mandarle la nota (o la última abierta).
    Listo,
    Guardar { texto: String },
    /// Diálogo de Windows para abrir un .md de cualquier carpeta.
    Abrir,
    /// Nota nueva en la carpeta actual (o diálogo si no hay carpeta).
    Crear,
    /// Abrir una nota de la lista o de las recientes.
    Ir { ruta: PathBuf },
    Renombrar { nombre: String },
    Papelera { ruta: PathBuf },
    /// Mostrar el archivo en el Explorador.
    Mostrar { ruta: PathBuf },
    /// Ctrl + clic en un enlace.
    Enlace { url: String },
    /// Imagen pegada o arrastrada: se guarda junto a la nota.
    Imagen { id: u32, nombre: String, datos: String },
    Tema { oscuro: bool },
    /// Botones y arrastre de la barra propia.
    Ventana { accion: String },
    Redimensionar { borde: String },
    /// Ya guardó lo pendiente: se puede cerrar.
    Cerrar,
    /// Errores de la página (solo se escriben con APUNTE_LOG).
    Log { texto: String },
}

pub fn correr(inicial: Option<PathBuf>) {
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    // La primera vez: un cuarto de la pantalla (la mitad de ancho y algo más de la mitad de alto), centrada.
    let monitor = event_loop.primary_monitor();
    let (pantalla, escala) = monitor
        .as_ref()
        .map(|m| (m.size().to_logical::<f64>(m.scale_factor()), m.scale_factor()))
        .map(|(s, e)| ((s.width, s.height), e))
        .unwrap_or(((1536.0, 864.0), 1.0));
    let _ = escala;
    let t = nota::tamano().unwrap_or(nota::Tamano {
        ancho: (pantalla.0 * 0.5).clamp(640.0, 1100.0),
        alto: (pantalla.1 * 0.62).clamp(460.0, 860.0),
    });
    let posicion = LogicalPosition::new(((pantalla.0 - t.ancho) / 2.0).max(0.0), ((pantalla.1 - t.alto) / 2.2).max(0.0));
    let window = WindowBuilder::new()
        .with_title("Apunte")
        .with_inner_size(LogicalSize::new(t.ancho, t.alto))
        .with_min_inner_size(LogicalSize::new(480.0, 340.0))
        .with_position(posicion)
        .with_decorations(false)
        .with_undecorated_shadow(true)
        .with_visible(false)
        .with_window_icon(icono())
        .build(&event_loop)
        .expect("no se pudo abrir la ventana");
    esquinas(&window);

    // Carpeta de la nota abierta, para servir sus imágenes.
    let carpeta: Arc<Mutex<Option<PathBuf>>> = Arc::default();
    let para_protocolo = carpeta.clone();
    let datos_web = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Apunte").join("WebView2");
    let mut contexto = WebContext::new(Some(datos_web));
    let fondo = if oscuro_sistema() { (22, 22, 23, 255) } else { (251, 251, 250, 255) };
    let webview = WebViewBuilder::new_with_web_context(&mut contexto)
        .with_custom_protocol("apunte".into(), move |_, req| servir(&req, &para_protocolo))
        .with_url(format!("{ORIGEN}/index.html"))
        .with_ipc_handler(move |req: Request<String>| {
            let _ = proxy.send_event(Ev::Ipc(req.into_body()));
        })
        // Nada navega fuera de la app: los enlaces van al navegador (o a otra ventana si son .md).
        .with_navigation_handler(|url| url.starts_with(ORIGEN))
        .with_new_window_req_handler(|url, _| {
            abrir_fuera(&url);
            NewWindowResponse::Deny
        })
        .with_background_color(fondo)
        .with_devtools(cfg!(debug_assertions) || std::env::var_os("APUNTE_DEVTOOLS").is_some())
        .with_browser_accelerator_keys(false)
        .with_default_context_menus(false)
        .with_additional_browser_args(std::env::var("APUNTE_ARGS").unwrap_or_else(|_| ARGS_NAVEGADOR.into()))
        .build(&window)
        .expect("no se pudo iniciar WebView2 (¿está instalado el runtime de Edge WebView2?)");

    let mut app = App { nota: None, inicial, carpeta, cerrando: None, maximizada: false };
    event_loop.run(move |evento, _, control| {
        *control = match app.cerrando {
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        };
        match evento {
            Event::UserEvent(Ev::Ipc(texto)) => {
                registro(&format!("ipc {}", texto.chars().take(80).collect::<String>()));
                let Ok(m) = serde_json::from_str::<Mensaje>(&texto) else { return };
                if matches!(m, Mensaje::Cerrar) {
                    salir(&window, control);
                    return;
                }
                app.mensaje(m, &window, &webview);
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => app.pedir_cierre(&webview, control),
            Event::WindowEvent { event: WindowEvent::Focused(enfocada), .. } => {
                llamar(&webview, "enfoque", &serde_json::json!(enfocada));
                if enfocada {
                    if let Some(texto) = app.nota.as_mut().and_then(Nota::cambio_externo) {
                        llamar(&webview, "cambioExterno", &serde_json::json!(texto));
                    }
                    app.lista(&webview);
                }
            }
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => {
                let m = window.is_maximized();
                if m != app.maximizada {
                    app.maximizada = m;
                    llamar(&webview, "maximizada", &serde_json::json!(m));
                }
            }
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => salir(&window, control),
            _ => {}
        }
    });
}

fn salir(window: &Window, control: &mut ControlFlow) {
    if !window.is_maximized() && !window.is_minimized() {
        let t = window.inner_size().to_logical::<f64>(window.scale_factor());
        nota::guardar_tamano(nota::Tamano { ancho: t.width, alto: t.height });
    }
    *control = ControlFlow::Exit;
}

struct App {
    nota: Option<Nota>,
    inicial: Option<PathBuf>,
    carpeta: Arc<Mutex<Option<PathBuf>>>,
    cerrando: Option<Instant>,
    maximizada: bool,
}

impl App {
    fn pedir_cierre(&mut self, webview: &WebView, control: &mut ControlFlow) {
        if self.cerrando.is_none() {
            // La página guarda lo pendiente y responde «cerrar»; si no contesta, se cierra igual.
            let t = Instant::now() + Duration::from_secs(3);
            self.cerrando = Some(t);
            *control = ControlFlow::WaitUntil(t);
            let _ = webview.evaluate_script("Apunte.cerrar()");
        }
    }

    fn mensaje(&mut self, m: Mensaje, window: &Window, webview: &WebView) {
        match m {
            Mensaje::Listo => {
                // Sin archivo: la última nota, como Notas de macOS.
                let ruta = self.inicial.take().or_else(|| nota::recientes().into_iter().next());
                match ruta {
                    Some(r) => self.cargar(&r, window, webview),
                    None => self.vacia(window, webview),
                }
                window.set_visible(true);
                window.set_focus();
            }
            Mensaje::Guardar { texto } => {
                let r = match self.nota.as_mut() {
                    Some(n) => n.guardar(&texto).map_err(|e| e.to_string()),
                    None => Err("No hay ninguna nota abierta.".into()),
                };
                llamar(webview, "guardado", &serde_json::json!({ "ok": r.is_ok(), "error": r.err() }));
            }
            Mensaje::Abrir => {
                let mut dialogo = rfd::FileDialog::new().add_filter("Markdown", &["md", "markdown", "mdx", "txt"]).set_parent(window);
                if let Some(n) = &self.nota {
                    dialogo = dialogo.set_directory(n.carpeta());
                }
                if let Some(r) = dialogo.pick_file() {
                    self.cargar(&r, window, webview);
                }
            }
            Mensaje::Crear => {
                let destino = match &self.nota {
                    Some(n) => Some(nota::nombre_libre(n.carpeta(), "Sin título")),
                    None => rfd::FileDialog::new().add_filter("Markdown", &["md"]).set_file_name("Sin título.md").set_parent(window).save_file(),
                };
                if let Some(mut r) = destino {
                    if r.extension().is_none() {
                        r.set_extension("md");
                    }
                    match Nota::nueva(&r) {
                        Ok(_) => {
                            self.cargar(&r, window, webview);
                            llamar(webview, "nombrar", &serde_json::Value::Null);
                        }
                        Err(e) => llamar(webview, "error", &serde_json::json!(format!("No se pudo crear la nota: {e}"))),
                    }
                }
            }
            Mensaje::Ir { ruta } => self.cargar(&ruta, window, webview),
            Mensaje::Renombrar { nombre } => {
                let Some(n) = self.nota.as_mut() else { return };
                match n.renombrar(&nombre) {
                    Ok(()) => {
                        nota::recordar(&n.ruta);
                        window.set_title(&format!("{} — Apunte", n.nombre()));
                        llamar(webview, "renombrada", &serde_json::json!({ "nombre": titulo(&n.ruta), "ruta": n.ruta.to_string_lossy() }));
                        self.lista(webview);
                    }
                    Err(e) => {
                        llamar(webview, "renombrada", &serde_json::json!({ "nombre": titulo(&n.ruta), "ruta": n.ruta.to_string_lossy() }));
                        llamar(webview, "error", &serde_json::json!(e));
                    }
                }
            }
            Mensaje::Papelera { ruta } => {
                if !nota::es_md(&ruta) || !nota::papelera(&ruta) {
                    llamar(webview, "error", &serde_json::json!("No se pudo mover a la papelera."));
                    return;
                }
                let era_la_abierta = self.nota.as_ref().is_some_and(|n| n.ruta == ruta);
                let carpeta = ruta.parent().map(Path::to_path_buf);
                if era_la_abierta {
                    self.nota = None;
                    // La siguiente de la carpeta, o vacía.
                    match carpeta.as_deref().map(nota::listar).and_then(|l| l.into_iter().next()) {
                        Some(sig) => self.cargar(Path::new(&sig.ruta), window, webview),
                        None => self.vacia(window, webview),
                    }
                } else {
                    self.lista(webview);
                }
                llamar(webview, "aviso", &serde_json::json!("Se movió a la papelera de reciclaje."));
            }
            Mensaje::Mostrar { ruta } => {
                use std::os::windows::process::CommandExt as _;
                let _ = std::process::Command::new(sistema32("explorer.exe")).raw_arg(format!("/select,\"{}\"", ruta.display())).spawn();
            }
            Mensaje::Enlace { url } => self.enlace(&url),
            Mensaje::Imagen { id, nombre, datos } => {
                let r = self.guardar_imagen(&nombre, &datos);
                llamar(webview, "imagenLista", &serde_json::json!({ "id": id, "ruta": r.as_ref().ok(), "error": r.err() }));
            }
            Mensaje::Tema { oscuro } => {
                let _ = oscuro;
                esquinas(window);
            }
            Mensaje::Ventana { accion } => match accion.as_str() {
                "arrastrar" => {
                    let _ = window.drag_window();
                }
                "minimizar" => window.set_minimized(true),
                "maximizar" => window.set_maximized(!window.is_maximized()),
                "cerrar" => {
                    // Igual que la X: guarda lo pendiente antes.
                    let mut c = ControlFlow::Wait;
                    self.pedir_cierre(webview, &mut c);
                }
                _ => {}
            },
            Mensaje::Redimensionar { borde } => {
                let d = match borde.as_str() {
                    "n" => ResizeDirection::North,
                    "s" => ResizeDirection::South,
                    "e" => ResizeDirection::East,
                    "w" => ResizeDirection::West,
                    "ne" => ResizeDirection::NorthEast,
                    "nw" => ResizeDirection::NorthWest,
                    "se" => ResizeDirection::SouthEast,
                    "sw" => ResizeDirection::SouthWest,
                    _ => return,
                };
                let _ = window.drag_resize_window(d);
            }
            Mensaje::Cerrar => {}
            Mensaje::Log { texto } => registro(&texto),
        }
    }

    fn cargar(&mut self, ruta: &Path, window: &Window, webview: &WebView) {
        match Nota::abrir(ruta) {
            Ok((n, texto)) => {
                window.set_title(&format!("{} — Apunte", n.nombre()));
                *self.carpeta.lock().unwrap() = Some(n.carpeta().to_path_buf());
                nota::recordar(&n.ruta);
                llamar(webview, "abrir", &serde_json::json!({ "nombre": titulo(&n.ruta), "ruta": n.ruta.to_string_lossy(), "texto": texto }));
                self.nota = Some(n);
                self.lista(webview);
            }
            Err(e) => {
                if self.nota.is_none() {
                    self.vacia(window, webview);
                }
                llamar(webview, "error", &serde_json::json!(format!("No se pudo abrir {}: {e}", ruta.display())));
            }
        }
    }

    /// Sin nota: la lista muestra las recientes.
    fn vacia(&mut self, window: &Window, webview: &WebView) {
        window.set_title("Apunte");
        *self.carpeta.lock().unwrap() = None;
        llamar(webview, "vacia", &serde_json::Value::Null);
        self.lista(webview);
    }

    /// Las notas de la carpeta de la nota abierta (o las recientes si no hay ninguna).
    fn lista(&self, webview: &WebView) {
        let (titulo_lista, items, actual) = match &self.nota {
            Some(n) => (
                n.carpeta().file_name().map(|c| c.to_string_lossy().into_owned()).unwrap_or_else(|| n.carpeta().to_string_lossy().into_owned()),
                serde_json::to_value(nota::listar(n.carpeta())).unwrap_or_default(),
                n.ruta.to_string_lossy().into_owned(),
            ),
            None => {
                let recientes: Vec<_> = nota::recientes()
                    .iter()
                    .map(|p| {
                        serde_json::json!({
                            "nombre": titulo(p),
                            "ruta": p.to_string_lossy(),
                            "fecha": 0,
                            "resumen": p.parent().map(|c| c.to_string_lossy()).unwrap_or_default(),
                        })
                    })
                    .collect();
                ("Recientes".to_string(), serde_json::json!(recientes), String::new())
            }
        };
        llamar(webview, "notas", &serde_json::json!({ "titulo": titulo_lista, "items": items, "actual": actual }));
    }

    /// Ctrl + clic: web al navegador, otro .md de la carpeta en esta ventana, el resto con su programa.
    fn enlace(&mut self, url: &str) {
        if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:") {
            abrir_fuera(url);
            return;
        }
        let Some(n) = &self.nota else { return };
        let sin_ancla = url.split('#').next().unwrap_or("");
        if sin_ancla.is_empty() {
            return;
        }
        let destino = n.carpeta().join(decodificar(sin_ancla));
        if !destino.exists() {
            return;
        }
        if nota::es_md(&destino) {
            // Se abre en otra ventana: así no se pierde la nota actual.
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe).arg(&destino).spawn();
            }
        } else {
            abrir_fuera(&destino.to_string_lossy());
        }
    }

    /// Guarda la imagen en «imagenes/» junto a la nota y devuelve la ruta relativa para el Markdown.
    fn guardar_imagen(&self, nombre: &str, datos: &str) -> Result<String, String> {
        let n = self.nota.as_ref().ok_or("Abre o crea una nota antes de pegar imágenes.")?;
        let ext = Path::new(nombre).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| "png".into());
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp") {
            return Err("Solo se pueden pegar imágenes.".into());
        }
        let bytes = base64::engine::general_purpose::STANDARD.decode(datos).map_err(|e| e.to_string())?;
        let dir = n.carpeta().join("imagenes");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let base: String = Path::new(nombre)
            .file_stem()
            .map(|s| s.to_string_lossy().chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect())
            .filter(|s: &String| !s.is_empty() && s != "image")
            .unwrap_or_else(|| "imagen".into());
        let mut i = 1;
        let archivo = loop {
            let candidato = if i == 1 { format!("{base}.{ext}") } else { format!("{base}-{i}.{ext}") };
            if !dir.join(&candidato).exists() {
                break candidato;
            }
            i += 1;
        };
        std::fs::write(dir.join(&archivo), bytes).map_err(|e| e.to_string())?;
        Ok(format!("imagenes/{archivo}"))
    }
}

/// El nombre de la nota sin «.md».
fn titulo(ruta: &Path) -> String {
    ruta.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Solo con APUNTE_LOG=<archivo>: para depurar.
fn registro(texto: &str) {
    if let Some(r) = std::env::var_os("APUNTE_LOG") {
        use std::io::Write as _;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(r) {
            let _ = writeln!(f, "{texto}");
        }
    }
}

/// Llama a `Apunte.<funcion>(<dato>)` en la página.
fn llamar(webview: &WebView, funcion: &str, dato: &serde_json::Value) {
    let _ = webview.evaluate_script(&format!("Apunte.{funcion}({dato})"));
}

fn servir(req: &Request<Vec<u8>>, carpeta: &Mutex<Option<PathBuf>>) -> Response<Cow<'static, [u8]>> {
    let ruta = req.uri().path();
    let ruta = if ruta == "/" { "/index.html" } else { ruta };
    if let Some(rel) = ruta.strip_prefix(NOTA) {
        let rel = decodificar(rel);
        let tipo = tipo(&rel);
        // Solo imágenes (es lo único que la nota pide a su carpeta).
        if tipo.starts_with("image/")
            && let Some(dir) = carpeta.lock().unwrap().clone()
            && let Ok(bytes) = std::fs::read(dir.join(&rel))
        {
            return respuesta(200, tipo, Cow::Owned(bytes));
        }
        return respuesta(404, "text/plain", Cow::Borrowed(b"no encontrado"));
    }
    match RECURSOS.iter().find(|(r, _)| *r == ruta) {
        Some((r, bytes)) => respuesta(200, tipo(r), Cow::Borrowed(bytes)),
        None => respuesta(404, "text/plain", Cow::Borrowed(b"no encontrado")),
    }
}

fn respuesta(estado: u16, tipo: &str, cuerpo: Cow<'static, [u8]>) -> Response<Cow<'static, [u8]>> {
    Response::builder().status(estado).header(CONTENT_TYPE, tipo).body(cuerpo).unwrap()
}

fn tipo(ruta: &str) -> &'static str {
    let ext = ruta.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    }
}

/// %20 → espacio, etc. (las rutas de las imágenes vienen codificadas en la URL).
fn decodificar(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("x"), 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn sistema32(programa: &str) -> PathBuf {
    let raiz = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    if programa == "explorer.exe" { raiz.join(programa) } else { raiz.join("System32").join(programa) }
}

/// Abre con el programa de Windows (navegador para la web).
fn abrir_fuera(destino: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let ancho = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (verbo, dir) = (ancho("open"), ancho(destino));
    unsafe { ShellExecuteW(std::ptr::null_mut(), verbo.as_ptr(), dir.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
}

/// ¿Windows está en modo oscuro? (para el primer fotograma, antes de que la página lo diga).
fn oscuro_sistema() -> bool {
    use std::os::windows::process::CommandExt as _;
    let salida = std::process::Command::new(sistema32("reg.exe"))
        .args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "/v", "AppsUseLightTheme"])
        .creation_flags(0x0800_0000)
        .output();
    !salida.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("0x1"))
}

/// Esquinas redondeadas de Windows 11 aunque la ventana no tenga marco (en Windows 10 no hace nada).
fn esquinas(window: &Window) {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
    let hwnd = window.hwnd() as windows_sys::Win32::Foundation::HWND;
    let p = DWMWCP_ROUND;
    unsafe { DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&p as *const i32).cast(), 4) };
}

fn icono() -> Option<Icon> {
    let rgba = include_bytes!("../assets/icono-64.rgba");
    Icon::from_rgba(rgba.to_vec(), 64, 64).ok()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn decodifica_rutas() {
        assert_eq!(decodificar("mis%20fotos/a%C3%B1o.png"), "mis fotos/año.png");
        assert_eq!(decodificar("100%"), "100%");
    }

    #[test]
    fn la_interfaz_esta_embebida() {
        for r in ["/index.html", "/app.js", "/app.css", "/dist/index.min.js", "/dist/js/lute/lute.min.js", "/dist/js/mermaid/mermaid.min.js"] {
            assert!(RECURSOS.iter().any(|(x, _)| *x == r), "falta {r}");
        }
    }
}
