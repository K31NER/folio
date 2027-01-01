//! La ventana: nativa de Windows, sin barra del sistema (la de arriba es propia), pintada por software.
//! Conserva lo de Windows 11: esquinas redondeadas, sombra, acoplar a los bordes y maximizar con doble clic.

use crate::disposicion::{self, Caja, Ctx, Golpe, Medidas};
use crate::doc::{self, Bloque, Tipo};
use crate::editor::Editor;
use crate::letras::{self, Fam, Letras, Recorte, Rgba};
use crate::nota::{self, Item, Nota};
use crate::pincel;
use crate::resaltes::{self, Resalte};
use crate::separador;
use crate::sistema::{self, ancho, portapapeles};
use crate::taller::{self, Recurso, Taller};
use crate::tema::{con_alfa, Tema};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::MARGINS;
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_MOUSELEAVE: u32 = 0x02A3;
const BARRA: f32 = 46.0;
const LATERAL: f32 = 200.0;
const FILA: f32 = 60.0;
const T_GUARDAR: usize = 1;
const T_PARPADEO: usize = 2;
const T_ANIM: usize = 3;
const T_AYUDA: usize = 4;
pub const WM_RESTAURAR: u32 = WM_APP + 2;
/// La pestaña pide otro color (wParam = índice en `tema::COLORES_ETIQUETA`).
pub const WM_COLOR_ETIQUETA: u32 = WM_APP + 3;
/// Para las pruebas automáticas: una tecla con Ctrl/Mayús sin tocar el teclado real (wp = tecla,
/// lp bit 0 = Ctrl, bit 1 = Mayús).
const WM_PRUEBA_TECLA: u32 = WM_APP + 9;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Zona {
    Lateral,
    Nueva,
    Buscar,
    Item(usize),
    /// La «×» de una nota de la lista (o el botón para devolverla, en la vista de ocultas).
    OcultarItem(usize),
    /// «Ocultas (N)» / volver a la lista.
    VerOcultas,
    Titulo,
    Esquema,
    Ajustes,
    Lectura,
    Fijar,
    Separar,
    Abrir,
    Minimizar,
    Maximizar,
    Cerrar,
    Editor,
    BarraDesplazar,
    VaciaNueva,
    VaciaAbrir,
    // Pantalla de ajustes.
    Volver,
    AjTema(u8),
    AjZoom(i8),
    AjLateral,
    AjEstilo(u8),
    AjAsomo(u8),
    AjColor(u8),
    AjAncho(u8),
    // Modo resaltar.
    Resaltar,
    ResColor(u8),
    ResNota,
    ResQuitar,
    ItemRes(usize),
    /// La cajita donde se escribe la nota.
    ResCaja,
    /// «⋯»: los botones que no caben.
    Mas,
    FiltroRes(u8),
    /// Una opción del menú «⋯» (índice en `en_mas`).
    OpcionMas(u8),
}

#[derive(Clone, Copy, PartialEq)]
enum Foco {
    Editor,
    Buscar,
    Renombrar,
    /// Escribiendo la nota de un resaltado.
    Nota,
}

/// La barrita flotante del modo resaltar (sobre la selección o sobre un resaltado).
#[derive(Clone, Copy)]
struct BarraRes {
    /// El resaltado que se está tocando (índice en `App::resaltes`), o ninguno si es una selección nueva.
    existente: Option<usize>,
}

#[derive(Clone, Copy)]
struct R {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl R {
    fn tiene(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

enum Arrastre {
    Seleccion,
    Barra { desde_y: f32, scroll0: f32 },
}

#[derive(Clone)]
enum Menu {
    Esquema,
    /// Los botones de la barra que no caben en una ventana angosta.
    Mas,
    Nota(PathBuf),
    Editor,
}

enum Orden {
    Minimizar,
    MaxRestaurar,
    Cerrar,
    MoverVentana,
    Dialogo,
    Menu { tipo: Menu, opciones: Vec<(u32, String, bool)>, x: i32, y: i32 },
    Fijar(bool),
    Esconder { pestana: separador::Pestana, color: u8 },
    Restaurar,
    Aviso(String),
    Titulo(String),
    /// Abrir con el programa de Windows (enlace web, archivo).
    Abrir(String),
    MostrarEnCarpeta(PathBuf),
    Papelera(PathBuf),
}

struct Geo {
    lat: f32,
    area: R,
    col_x: f32,
    col_w: f32,
    arriba: f32,
}

pub struct App {
    hwnd: HWND,
    e: f32,
    w: i32,
    h: i32,
    lienzo: Pixmap,
    le: Letras,
    tema: Tema,
    zoom: f32,
    /// Ancho del texto (ver `Preferencias::ancho`).
    ancho: u8,
    nota: Option<Nota>,
    ed: Editor,
    bloques: Vec<Bloque>,
    version_bloques: u64,
    cajas: Vec<Caja>,
    claves: Vec<u64>,
    alto_doc: f32,
    palabras: usize,
    redisponer: bool,
    seguir_caret: bool,
    scroll: f32,
    scroll_meta: f32,
    congelado: Option<Range<usize>>,
    x_deseada: Option<f32>,
    lateral: bool,
    carpeta: PathBuf,
    items: Vec<Item>,
    scroll_lat: f32,
    busqueda: String,
    foco: Foco,
    entrada: String,
    /// Modo resaltar: va con `lectura` encendido (no se edita el texto), pero se puede marcar y anotar.
    resaltar: bool,
    /// Los resaltados de la nota, en orden (se rehacen cuando cambia el texto).
    resaltes: Vec<Resalte>,
    barra_res: Option<BarraRes>,
    /// Botones de la barra que quedaron en el menú «⋯».
    en_mas: Vec<Zona>,
    /// Notas quitadas de la lista (claves de `nota::clave`).
    ocultas: HashSet<String>,
    /// La lista muestra las ocultas (para devolverlas).
    ver_ocultas: bool,
    /// El menú «⋯» está abierto.
    menu_mas: bool,
    /// La tecla N abrió la nota: su WM_CHAR («n») no se escribe.
    tragar_char: bool,
    ultimo_color: u8,
    filtro_color: Option<u8>,
    /// Nota que se muestra al pasar el ratón por un resaltado: (índice, x, y).
    globo: Option<(usize, f32, f32)>,
    entrada_todo: bool,
    zonas: Vec<(R, Zona)>,
    /// Nota de cada `Zona::Item` tal como se pintó (la lista puede reordenarse antes del siguiente pintado).
    rutas_zona: Vec<PathBuf>,
    sobre: Option<Zona>,
    presionado: Option<Zona>,
    ayuda: bool,
    lectura: bool,
    /// Todo el Markdown tal cual (Ctrl+/).
    fuente: bool,
    /// Recién abierta y sin tocar: todo se ve formateado (ni el primer bloque muestra su Markdown) hasta que
    /// se hace clic, se mueve el cursor o se escribe.
    sin_tocar: bool,
    fijada: bool,
    sucio: bool,
    error_guardar: Option<String>,
    recursos: HashMap<u64, Recurso>,
    formulas: crate::formula::Formulas,
    taller: Taller,
    parpadeo: bool,
    ultima_tecla: Instant,
    activa: bool,
    arrastre: Option<Arrastre>,
    clics: (Instant, f32, f32, u32),
    sustituto: Option<u16>,
    pendientes: Vec<Orden>,
    separador: HWND,
    oculta: bool,
    /// La pantalla de ajustes ocupa el lugar de la nota.
    ajustes: bool,
    scroll_aj: f32,
    alto_aj: f32,
    /// Vista previa de los tres estilos de etiqueta (clave: color, tema, escala, nombre).
    vistas_aj: Option<(u64, Vistas)>,
    /// Ctrl y Mayús simulados por las pruebas.
    mods: Option<(bool, bool)>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Usa la app si no está ocupada (los mensajes que Windows manda mientras ya se atiende otro se ignoran).
fn con_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}

fn carpeta_documentos() -> PathBuf {
    let base = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let d = base.join("Documents");
    if d.is_dir() { d } else { base }
}

pub fn correr(ruta: Option<PathBuf>) {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instancia = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
        let clase = ancho("FolioVentana");
        let mut icono = LoadIconW(instancia, 1 as _);
        if icono.is_null() {
            icono = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
        }
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(procedimiento),
            hInstance: instancia,
            hIcon: icono,
            hIconSm: icono,
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            lpszClassName: clase.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassExW(&wc);
        separador::registrar(instancia);
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            clase.as_ptr(),
            ancho("Folio").as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            900,
            700,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instancia,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }
        let e = GetDpiForWindow(hwnd) as f32 / 96.0;
        let tema = Tema::del_sistema();
        aplicar_tema_ventana(hwnd, &tema);
        let margenes = MARGINS { cxLeftWidth: 1, cxRightWidth: 1, cyTopHeight: 1, cyBottomHeight: 1 };
        DwmExtendFrameIntoClientArea(hwnd, &margenes);
        let redondo: u32 = 2;
        DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&redondo as *const u32).cast(), 4);
        DragAcceptFiles(hwnd, 1);

        // Tamaño: el que dejó el usuario o la mitad de la pantalla, centrada en el monitor del ratón.
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let wa = mi.rcWork;
        let (aw, ah) = ((wa.right - wa.left) as f32, (wa.bottom - wa.top) as f32);
        let (w, h) = match nota::tamano() {
            Some(t) => ((t.ancho as f32 * e).min(aw), (t.alto as f32 * e).min(ah)),
            None => ((aw * 0.5).clamp(640.0 * e, 1100.0 * e).min(aw), (ah * 0.62).clamp(460.0 * e, 860.0 * e).min(ah)),
        };
        let x = wa.left + ((aw - w) / 2.0) as i32;
        let y = wa.top + ((ah - h) / 2.0) as i32;
        SetWindowPos(hwnd, std::ptr::null_mut(), x, y, w as i32, h as i32, SWP_NOZORDER | SWP_FRAMECHANGED);

        let prefs = nota::preferencias();
        sistema::menus_oscuros(tema.oscuro);
        let mut app = App {
            hwnd,
            e,
            w: 1,
            h: 1,
            lienzo: Pixmap::new(1, 1).unwrap(),
            le: Letras::cargar(),
            tema,
            zoom: prefs.zoom,
            ancho: prefs.ancho.min(2),
            nota: None,
            ed: Editor::default(),
            bloques: vec![],
            version_bloques: u64::MAX,
            cajas: vec![],
            claves: vec![],
            alto_doc: 0.0,
            palabras: 0,
            redisponer: true,
            seguir_caret: false,
            scroll: 0.0,
            scroll_meta: 0.0,
            congelado: None,
            x_deseada: None,
            lateral: prefs.lateral,
            carpeta: carpeta_documentos(),
            items: vec![],
            scroll_lat: 0.0,
            busqueda: String::new(),
            foco: Foco::Editor,
            entrada: String::new(),
            entrada_todo: false,
            zonas: vec![],
            rutas_zona: vec![],
            sobre: None,
            presionado: None,
            ayuda: false,
            lectura: false,
            fuente: false,
            sin_tocar: true,
            fijada: false,
            sucio: false,
            error_guardar: None,
            recursos: HashMap::new(),
            formulas: Default::default(),
            taller: Taller::nuevo(hwnd as isize),
            parpadeo: true,
            ultima_tecla: Instant::now(),
            activa: true,
            arrastre: None,
            clics: (Instant::now() - Duration::from_secs(5), 0.0, 0.0, 0),
            sustituto: None,
            pendientes: vec![],
            separador: std::ptr::null_mut(),
            oculta: false,
            resaltar: false,
            resaltes: Vec::new(),
            barra_res: None,
            en_mas: Vec::new(),
            ocultas: nota::ocultas(),
            ver_ocultas: false,
            menu_mas: false,
            tragar_char: false,
            ultimo_color: 0,
            filtro_color: None,
            globo: None,
            ajustes: false,
            scroll_aj: 0.0,
            alto_aj: 0.0,
            vistas_aj: None,
            mods: None,
        };
        let inicial = ruta.or_else(|| nota::recientes().into_iter().next());
        match inicial {
            Some(r) => app.abrir_nota(&r),
            None => app.refrescar_lista(),
        }
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        app.redimensionar(rc.right - rc.left, rc.bottom - rc.top);
        APP.with(|a| *a.borrow_mut() = Some(app));
        ejecutar_pendientes(hwnd);
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(hwnd);
        SetTimer(hwnd, T_PARPADEO, 530, None);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        APP.with(|a| a.borrow_mut().take());
    }
}

fn aplicar_tema_ventana(hwnd: HWND, t: &Tema) {
    let oscuro: u32 = t.oscuro as u32;
    unsafe { DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, (&oscuro as *const u32).cast(), 4) };
}

fn ejecutar_pendientes(hwnd: HWND) {
    loop {
        let ordenes = con_app(|a| std::mem::take(&mut a.pendientes)).unwrap_or_default();
        if ordenes.is_empty() {
            return;
        }
        for o in ordenes {
            ejecutar(hwnd, o);
        }
    }
}

fn ejecutar(hwnd: HWND, o: Orden) {
    unsafe {
        match o {
            Orden::Minimizar => {
                ShowWindow(hwnd, SW_MINIMIZE);
            }
            Orden::MaxRestaurar => {
                ShowWindow(hwnd, if IsZoomed(hwnd) != 0 { SW_RESTORE } else { SW_MAXIMIZE });
            }
            Orden::Cerrar => {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            Orden::MoverVentana => {
                ReleaseCapture();
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
            }
            Orden::Dialogo => {
                let carpeta = con_app(|a| a.carpeta.clone());
                if let Some(p) = sistema::elegir_nota(hwnd, carpeta.as_deref()) {
                    con_app(|a| a.abrir_nota(&p));
                }
            }
            Orden::Menu { tipo, opciones, x, y } => {
                let m = CreatePopupMenu();
                for (id, texto, activo) in &opciones {
                    if *id == 0 {
                        AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
                    } else {
                        AppendMenuW(m, MF_STRING | if *activo { MF_ENABLED } else { MF_GRAYED }, *id as usize, ancho(texto).as_ptr());
                    }
                }
                SetForegroundWindow(hwnd);
                let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_TOPALIGN, x, y, 0, hwnd, std::ptr::null());
                DestroyMenu(m);
                if id > 0 {
                    con_app(|a| a.elegido(tipo, id as u32));
                }
            }
            Orden::Fijar(b) => {
                SetWindowPos(hwnd, if b { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            Orden::Esconder { pestana, color } => {
                ShowWindow(hwnd, SW_HIDE);
                let s = separador::crear(hwnd, &pestana, color);
                if s.is_null() {
                    con_app(|a| a.restaurar());
                    ShowWindow(hwnd, SW_SHOW);
                } else {
                    con_app(|a| a.separador = s);
                    sistema::recortar_memoria();
                }
            }
            Orden::Restaurar => {
                ShowWindow(hwnd, SW_SHOW);
                SetForegroundWindow(hwnd);
            }
            Orden::Aviso(t) => sistema::aviso(hwnd, "Folio", &t),
            Orden::Abrir(u) => sistema::abrir(&u),
            Orden::MostrarEnCarpeta(r) => sistema::mostrar_en_carpeta(&r),
            Orden::Papelera(r) => {
                let ok = nota::papelera(&r);
                con_app(|a| a.tras_papelera(&r, ok));
            }
            Orden::Titulo(t) => {
                SetWindowTextW(hwnd, ancho(&t).as_ptr());
            }
        }
    }
}

fn xy(lp: LPARAM) -> (f32, f32) {
    ((lp & 0xffff) as i16 as f32, ((lp >> 16) & 0xffff) as i16 as f32)
}

fn tecla(vk: u16) -> bool {
    unsafe { GetKeyState(vk as i32) < 0 }
}

unsafe extern "system" fn procedimiento(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let r: Option<LRESULT> = match msg {
        WM_NCCALCSIZE if wp != 0 => {
            if unsafe { IsZoomed(hwnd) } != 0 {
                let dpi = unsafe { GetDpiForWindow(hwnd) };
                let f = unsafe { GetSystemMetricsForDpi(SM_CXFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) };
                let p = unsafe { &mut *(lp as *mut NCCALCSIZE_PARAMS) };
                p.rgrc[0].left += f;
                p.rgrc[0].top += f;
                p.rgrc[0].right -= f;
                p.rgrc[0].bottom -= f;
            }
            Some(0)
        }
        WM_NCHITTEST => {
            let mut pt = POINT { x: (lp & 0xffff) as i16 as i32, y: ((lp >> 16) & 0xffff) as i16 as i32 };
            unsafe { ScreenToClient(hwnd, &mut pt) };
            con_app(|a| a.golpe_ventana(pt.x as f32, pt.y as f32) as LRESULT)
        }
        WM_ERASEBKGND => Some(1),
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            con_app(|a| {
                a.pintar();
                a.presentar(hdc);
            });
            unsafe { EndPaint(hwnd, &ps) };
            Some(0)
        }
        WM_SIZE => {
            let (w, h) = ((lp & 0xffff) as i32, ((lp >> 16) & 0xffff) as i32);
            con_app(|a| a.redimensionar(w, h));
            Some(0)
        }
        WM_GETMINMAXINFO => {
            let e = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
            let mm = unsafe { &mut *(lp as *mut MINMAXINFO) };
            mm.ptMinTrackSize.x = (480.0 * e) as i32;
            mm.ptMinTrackSize.y = (340.0 * e) as i32;
            Some(0)
        }
        WM_DPICHANGED => {
            let e = ((wp >> 16) & 0xffff) as f32 / 96.0;
            let rc = unsafe { &*(lp as *const RECT) };
            let (x, y, w, h) = (rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top);
            con_app(|a| a.cambiar_escala(e));
            unsafe { SetWindowPos(hwnd, std::ptr::null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE) };
            Some(0)
        }
        WM_SETCURSOR if (lp & 0xffff) as u32 == HTCLIENT => {
            let c = con_app(|a| a.cursor()).unwrap_or(IDC_ARROW);
            unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), c)) };
            Some(1)
        }
        WM_MOUSEMOVE => {
            let (x, y) = xy(lp);
            con_app(|a| a.mover_raton(x, y));
            Some(0)
        }
        WM_MOUSELEAVE => {
            // FOLIO_PRUEBA_RATON: las pruebas mueven un ratón simulado mientras el real está fuera de la ventana.
            if std::env::var_os("FOLIO_PRUEBA_RATON").is_none() {
                con_app(|a| a.salir_raton());
            }
            Some(0)
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let (x, y) = xy(lp);
            unsafe { SetCapture(hwnd) };
            con_app(|a| a.presionar(x, y));
            Some(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = xy(lp);
            unsafe { ReleaseCapture() };
            con_app(|a| a.soltar(x, y));
            Some(0)
        }
        WM_RBUTTONUP => {
            let (x, y) = xy(lp);
            con_app(|a| a.clic_derecho(x, y));
            Some(0)
        }
        WM_MOUSEWHEEL => {
            let d = ((wp >> 16) & 0xffff) as i16 as f32 / 120.0;
            let mut pt = POINT { x: (lp & 0xffff) as i16 as i32, y: ((lp >> 16) & 0xffff) as i16 as i32 };
            unsafe { ScreenToClient(hwnd, &mut pt) };
            con_app(|a| a.rueda(d, pt.x as f32, pt.y as f32));
            Some(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let hecho = con_app(|a| a.tecla(wp as u16)).unwrap_or(false);
            if hecho || msg == WM_KEYDOWN { Some(0) } else { None }
        }
        WM_PRUEBA_TECLA => {
            con_app(|a| {
                a.mods = Some((lp & 1 != 0, lp & 2 != 0));
                a.tecla(wp as u16);
                a.mods = None;
            });
            Some(0)
        }
        WM_CHAR => {
            con_app(|a| a.caracter(wp as u16));
            Some(0)
        }
        WM_TIMER => {
            con_app(|a| a.temporizador(wp));
            Some(0)
        }
        taller::WM_TALLER => {
            con_app(|a| {
                if a.taller.recoger(&mut a.recursos) {
                    a.redisponer = true;
                    a.repintar();
                }
            });
            Some(0)
        }
        WM_RESTAURAR => {
            con_app(|a| a.restaurar());
            Some(0)
        }
        WM_COLOR_ETIQUETA => {
            con_app(|a| a.poner_color_etiqueta(wp as u8));
            Some(0)
        }
        WM_ACTIVATE => {
            let activa = (wp & 0xffff) != 0;
            con_app(|a| a.activar(activa));
            None
        }
        WM_SETTINGCHANGE => {
            con_app(|a| a.revisar_tema());
            None
        }
        WM_DROPFILES => {
            let hd = wp as HDROP;
            let n = unsafe { DragQueryFileW(hd, u32::MAX, std::ptr::null_mut(), 0) };
            let mut rutas = vec![];
            for i in 0..n {
                let mut b = vec![0u16; 1024];
                let l = unsafe { DragQueryFileW(hd, i, b.as_mut_ptr(), b.len() as u32) } as usize;
                rutas.push(PathBuf::from(String::from_utf16_lossy(&b[..l])));
            }
            unsafe { DragFinish(hd) };
            con_app(|a| a.soltar_archivos(rutas));
            Some(0)
        }
        WM_CLOSE => {
            if APP.with(|a| a.try_borrow_mut().is_err()) {
                // Ocupada (un diálogo del sistema dentro de una acción): se vuelve a intentar enseguida.
                unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
                return 0;
            }
            match con_app(|a| a.al_cerrar()) {
                Some(Err(m)) => sistema::aviso(hwnd, "Folio", &m),
                r => {
                    if let Some(Ok(Some(m))) = r {
                        sistema::aviso(hwnd, "Folio", &m);
                    }
                    unsafe { DestroyWindow(hwnd) };
                }
            }
            Some(0)
        }
        // Apagar o cerrar sesión: Windows no manda WM_CLOSE.
        WM_ENDSESSION => {
            if wp != 0 {
                con_app(|a| {
                    let _ = a.al_cerrar();
                });
            }
            Some(0)
        }
        WM_DESTROY => {
            con_app(|a| {
                if !a.separador.is_null() {
                    unsafe { DestroyWindow(a.separador) };
                }
            });
            unsafe { PostQuitMessage(0) };
            Some(0)
        }
        _ => None,
    };
    if !matches!(msg, WM_NCHITTEST | WM_SETCURSOR | WM_NCCALCSIZE | WM_GETMINMAXINFO) {
        ejecutar_pendientes(hwnd);
    }
    match r {
        Some(v) => v,
        None => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

impl App {
    fn m(&self) -> Medidas {
        Medidas::nuevas(self.e * self.zoom)
    }

    fn repintar(&self) {
        unsafe { InvalidateRect(self.hwnd, std::ptr::null(), 0) };
    }

    fn geo(&self) -> Geo {
        let e = self.e;
        let lat = if self.lateral { (LATERAL * e).round() } else { 0.0 };
        let area = R { x: lat, y: (BARRA * e).round(), w: self.w as f32 - lat, h: self.h as f32 - (BARRA * e).round() };
        let margen = (if area.w > 1400.0 * e { 80.0 } else if area.w > 700.0 * e { 56.0 } else { 28.0 }) * e;
        // Cómodo (para leer), amplio o toda la ventana.
        let tope = match self.ancho {
            0 => 720.0 * e * self.zoom,
            1 => 1080.0 * e * self.zoom,
            _ => f32::INFINITY,
        };
        let col_w = tope.min(area.w - 2.0 * margen).max(160.0 * e).round();
        let col_x = (area.x + (area.w - col_w) / 2.0).round();
        Geo { lat, area, col_x, col_w, arriba: (14.0 * e).round() }
    }

    fn redimensionar(&mut self, w: i32, h: i32) {
        if w <= 0 || h <= 0 || (w == self.w && h == self.h) {
            return;
        }
        self.w = w;
        self.h = h;
        self.lienzo = Pixmap::new(w as u32, h as u32).unwrap_or_else(|| Pixmap::new(1, 1).unwrap());
        self.redisponer = true;
        self.repintar();
    }

    fn cambiar_escala(&mut self, e: f32) {
        self.e = e;
        self.le.aligerar();
        self.recursos.clear();
        self.formulas.vaciar();
        self.cajas.clear();
        self.claves.clear();
        self.redisponer = true;
    }

    fn revisar_tema(&mut self) {
        let t = Tema::del_sistema();
        if t.oscuro != self.tema.oscuro {
            self.tema = t;
            aplicar_tema_ventana(self.hwnd, &self.tema);
            sistema::menus_oscuros(self.tema.oscuro);
            self.cajas.clear();
            self.claves.clear();
            self.redisponer = true;
            self.repintar();
        }
    }

    // ───────────── Notas ─────────────

    fn titulo(&self) -> String {
        self.nota.as_ref().map(|n| nota::titulo(&n.ruta)).unwrap_or_else(|| "Folio".into())
    }

    /// Los colores con los que se lee tal cual, si la nota no es Markdown.
    fn formato(&self) -> Option<&'static str> {
        self.nota.as_ref().and_then(|n| doc::formato(&n.ruta))
    }

    fn refrescar_lista(&mut self) {
        self.items = nota::listar(&self.carpeta);
        self.ocultas = nota::ocultas();
    }

    fn oculta(&self, i: usize) -> bool {
        self.ocultas.contains(&nota::clave(Path::new(&self.items[i].ruta)))
    }

    /// Cuántas notas de esta carpeta están quitadas de la lista.
    fn cuantas_ocultas(&self) -> usize {
        (0..self.items.len()).filter(|&i| self.oculta(i)).count()
    }

    fn items_visibles(&self) -> Vec<usize> {
        let q = self.busqueda.trim().to_lowercase();
        (0..self.items.len())
            .filter(|&i| self.oculta(i) == self.ver_ocultas)
            .filter(|&i| q.is_empty() || self.items[i].nombre.to_lowercase().contains(&q) || self.items[i].resumen.to_lowercase().contains(&q))
            .collect()
    }

    /// Quita una nota de la lista (sin borrarla) o la devuelve.
    fn ocultar_nota(&mut self, ruta: &Path, si: bool) {
        nota::ocultar(ruta, si);
        self.ocultas = nota::ocultas();
        if self.ver_ocultas && self.cuantas_ocultas() == 0 {
            self.ver_ocultas = false;
        }
        self.repintar();
    }

    /// Guarda; si no se puede, deja una copia en la carpeta de datos para no perder nada.
    /// `Err` = ni eso se pudo: quien llama no debe seguir (cambiar de nota, cerrar…).
    fn asegurar(&mut self) -> Result<Option<String>, String> {
        self.guardar();
        if !self.sucio {
            return Ok(None);
        }
        let Some(n) = self.nota.as_ref() else { return Ok(None) };
        let error = self.error_guardar.clone().unwrap_or_default();
        let dir = nota::carpeta_datos().join("recuperadas");
        let base = nota::titulo(&n.ruta);
        let copia = nota::nombre_libre(&dir, &base);
        match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&copia, &self.ed.texto)) {
            Ok(()) => {
                self.sucio = false;
                Ok(Some(format!("No se pudo guardar «{}» ({error}).\n\nTus cambios quedaron en:\n{}", n.ruta.display(), copia.display())))
            }
            Err(e) => Err(format!("No se pudo guardar «{}» ({error}) ni hacer una copia ({e}). La nota sigue abierta para que no pierdas lo escrito.", n.ruta.display())),
        }
    }

    /// `asegurar` con los avisos ya puestos; false si hay que detenerse.
    fn asegurar_o_avisar(&mut self) -> bool {
        match self.asegurar() {
            Ok(None) => true,
            Ok(Some(m)) => {
                self.pendientes.push(Orden::Aviso(m));
                true
            }
            Err(m) => {
                self.pendientes.push(Orden::Aviso(m));
                self.repintar();
                false
            }
        }
    }

    pub fn abrir_nota(&mut self, ruta: &Path) {
        if !self.asegurar_o_avisar() {
            return;
        }
        match Nota::abrir(ruta) {
            Ok((n, texto)) => {
                self.carpeta = n.carpeta().to_path_buf();
                // Abrirla (salvo desde la vista de ocultas) es volver a usarla: vuelve a la lista.
                if !self.ver_ocultas && nota::ocultas().contains(&nota::clave(&n.ruta)) {
                    nota::ocultar(&n.ruta, false);
                    self.ocultas = nota::ocultas();
                }
                nota::recordar(&n.ruta);
                self.nota = Some(n);
                self.ed = Editor::nuevo(texto);
                self.ed.plano = self.formato().is_some();
                self.sin_tocar = true;
                self.ajustes = false;
                self.scroll = 0.0;
                self.scroll_meta = 0.0;
                self.sucio = false;
                self.error_guardar = None;
                self.foco = Foco::Editor;
                self.version_bloques = u64::MAX;
                self.recursos.clear();
                self.redisponer = true;
                self.refrescar_lista();
                self.pendientes.push(Orden::Titulo(format!("{} — Folio", self.titulo())));
            }
            Err(e) => self.pendientes.push(Orden::Aviso(format!("No se pudo abrir «{}»: {e}", ruta.display()))),
        }
        self.repintar();
    }

    fn nueva_nota(&mut self) {
        if !self.asegurar_o_avisar() {
            return;
        }
        let ruta = nota::nombre_libre(&self.carpeta, "Sin título");
        match Nota::nueva(&ruta) {
            Ok(_) => {
                self.abrir_nota(&ruta);
                self.empezar_renombrar();
            }
            Err(e) => self.pendientes.push(Orden::Aviso(format!("No se pudo crear la nota: {e}"))),
        }
    }

    fn guardar(&mut self) {
        if !self.sucio || self.lectura && !self.sucio {
            return;
        }
        let Some(n) = self.nota.as_mut() else { return };
        match n.guardar(&self.ed.texto) {
            Ok(()) => {
                self.sucio = false;
                self.error_guardar = None;
                if let Some(c) = n.conflicto.take() {
                    self.pendientes.push(Orden::Aviso(format!(
                        "Otro programa había cambiado esta nota mientras la editabas. Se guardó lo tuyo, y la otra versión quedó en «{}».",
                        c.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()
                    )));
                    self.refrescar_lista();
                }
            }
            Err(e) => self.error_guardar = Some(e.to_string()),
        }
        unsafe { KillTimer(self.hwnd, T_GUARDAR) };
        self.repintar();
    }

    fn al_cerrar(&mut self) -> Result<Option<String>, String> {
        let r = self.asegurar();
        if r.is_err() {
            return r;
        }
        if unsafe { IsZoomed(self.hwnd) } == 0 && !self.oculta && unsafe { IsIconic(self.hwnd) } == 0 {
            let mut rc: RECT = unsafe { std::mem::zeroed() };
            unsafe { GetWindowRect(self.hwnd, &mut rc) };
            nota::guardar_tamano(nota::Tamano { ancho: ((rc.right - rc.left) as f32 / self.e) as f64, alto: ((rc.bottom - rc.top) as f32 / self.e) as f64 });
        }
        // Lo demás (asomo, estilo) se guarda al elegirlo y puede venir de otra ventana: no se pisa.
        let mut prefs = nota::preferencias();
        prefs.lateral = self.lateral;
        prefs.zoom = self.zoom;
        nota::guardar_preferencias(prefs);
        r
    }

    fn activar(&mut self, activa: bool) {
        self.activa = activa;
        if !activa {
            self.menu_mas = false;
        }
        if activa && !self.oculta {
            self.revisar_tema();
            if !self.sucio {
                if let Some(t) = self.nota.as_mut().and_then(|n| n.cambio_externo()) {
                    let c = self.ed.cursor.min(t.len());
                    self.ed = Editor::nuevo(t);
                    self.ed.plano = self.formato().is_some();
                    self.ed.mover(c, false);
                    self.version_bloques = u64::MAX;
                    self.redisponer = true;
                }
            }
            self.refrescar_lista();
        }
        self.repintar();
    }

    fn empezar_renombrar(&mut self) {
        if self.nota.is_none() {
            return;
        }
        self.foco = Foco::Renombrar;
        self.entrada = self.titulo();
        self.entrada_todo = true;
        self.repintar();
    }

    fn terminar_renombrar(&mut self, aceptar: bool) {
        self.foco = Foco::Editor;
        if aceptar && self.entrada.trim() != self.titulo() {
            self.guardar();
            let r = self.nota.as_mut().map(|n| n.renombrar(&self.entrada));
            match r {
                Some(Ok(())) => {
                    if let Some(n) = &self.nota {
                        nota::recordar(&n.ruta);
                    }
                    // Con otro nombre puede pasar a leerse de otra forma.
                    self.ed.plano = self.formato().is_some();
                    self.version_bloques = u64::MAX;
                    self.redisponer = true;
                    self.refrescar_lista();
                    self.pendientes.push(Orden::Titulo(format!("{} — Folio", self.titulo())));
                }
                Some(Err(e)) => self.pendientes.push(Orden::Aviso(e)),
                None => {}
            }
        }
        self.repintar();
    }

    fn tras_editar(&mut self) {
        self.sin_tocar = false;
        self.sucio = true;
        self.redisponer = true;
        self.seguir_caret = true;
        self.x_deseada = None;
        self.parpadeo = true;
        self.ultima_tecla = Instant::now();
        unsafe { SetTimer(self.hwnd, T_GUARDAR, 700, None) };
        self.repintar();
    }

    fn tras_mover(&mut self) {
        self.sin_tocar = false;
        self.redisponer = true;
        self.seguir_caret = true;
        self.parpadeo = true;
        self.ultima_tecla = Instant::now();
        self.repintar();
    }

    // ───────────── Disposición ─────────────

    fn activos(&self) -> Range<usize> {
        if self.fuente {
            return if self.lectura || self.nota.is_none() { 0..0 } else { 0..self.bloques.len() };
        }
        if self.lectura || self.nota.is_none() || self.sin_tocar {
            return 0..0;
        }
        if let Some(c) = &self.congelado {
            return c.clone();
        }
        let (a, b) = match self.ed.seleccion() {
            Some(r) => (r.start, r.end),
            None => (self.ed.cursor, self.ed.cursor),
        };
        let i = self.bloques.iter().position(|bl| bl.contiene(a)).unwrap_or(0);
        let j = self.bloques.iter().rposition(|bl| bl.rango.start <= b).unwrap_or(i).max(i);
        i..j + 1
    }

    /// Bloques, palabras y resaltados según el texto actual.
    fn bloques_al_dia(&mut self) {
        if self.version_bloques != self.ed.version {
            self.bloques = doc::partir(&self.ed.texto, self.formato());
            self.version_bloques = self.ed.version;
            self.palabras = self.ed.texto.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count();
            self.resaltes = resaltes::del_documento(&self.ed.texto, &self.bloques);
            // Los índices de la barrita ya no valen.
            self.barra_res = None;
            self.globo = None;
        }
    }

    fn asegurar_disposicion(&mut self) {
        if self.redisponer {
            self.disponer_todo();
        }
    }

    fn disponer_todo(&mut self) {
        self.redisponer = false;
        self.bloques_al_dia();
        let activos = self.activos();
        let g = self.geo();
        let m = self.m();
        let mut viejas: HashMap<u64, Caja> = self.claves.drain(..).zip(self.cajas.drain(..)).collect();
        let mut pedidos = vec![];
        let mut cajas = Vec::with_capacity(self.bloques.len());
        let mut claves = Vec::with_capacity(self.bloques.len());
        let mut y = 0.0;
        {
            let mut ctx = Ctx { letras: &mut self.le, tema: &self.tema, m, ancho: g.col_w, recursos: &self.recursos, pedidos: &mut pedidos, carpeta: &self.carpeta, formulas: &mut self.formulas };
            for i in 0..self.bloques.len() {
                let crudo = activos.contains(&i);
                let k = disposicion::clave_caja(&self.ed.texto, &self.bloques[i], crudo, &ctx);
                let mut c = match viejas.remove(&k) {
                    Some(c) => c,
                    None => disposicion::disponer(&mut ctx, &self.ed.texto, &self.bloques, i, crudo),
                };
                c.bloque = i;
                c.inicio = self.bloques[i].rango.start;
                c.fin = self.bloques[i].rango.end;
                c.y = y;
                y += c.alto;
                cajas.push(c);
                claves.push(k);
            }
        }
        self.cajas = cajas;
        self.claves = claves;
        self.alto_doc = y;
        for p in pedidos {
            let k = match &p {
                taller::Pedido::Diagrama { clave, .. } | taller::Pedido::Imagen { clave, .. } => *clave,
            };
            self.recursos.insert(k, Recurso { estado: taller::Estado::Pendiente, pixmap: None });
            self.taller.pedir(p);
        }
        // Recursos que ya nadie usa (por ejemplo, un diagrama que se editó).
        if self.recursos.len() > 24 {
            let usados: std::collections::HashSet<u64> = self
                .cajas
                .iter()
                .flat_map(|c| c.adornos.iter())
                .filter_map(|a| if let disposicion::Adorno::Grafico { clave, .. } = a { Some(*clave) } else { None })
                .collect();
            self.recursos.retain(|k, r| usados.contains(k) || matches!(r.estado, taller::Estado::Pendiente));
        }
        self.limitar_scroll();
    }

    fn max_scroll(&self) -> f32 {
        let g = self.geo();
        (self.alto_doc + g.arriba + g.area.h * 0.35 - g.area.h).max(0.0)
    }

    fn limitar_scroll(&mut self) {
        let m = self.max_scroll();
        self.scroll_meta = self.scroll_meta.clamp(0.0, m);
        self.scroll = self.scroll.clamp(0.0, m);
    }

    fn caja_de(&self, pos: usize) -> Option<&Caja> {
        let i = self.cajas.partition_point(|c| c.fin < pos);
        self.cajas.get(i).filter(|c| c.inicio <= pos).or_else(|| self.cajas.last())
    }

    /// Cursor en coordenadas del documento (x, y, alto).
    fn caret_doc(&self) -> Option<(f32, f32, f32)> {
        let c = self.caja_de(self.ed.cursor)?;
        let (x, y, h) = c.caret(self.ed.cursor, &self.m())?;
        Some((x, c.y + y, h))
    }

    fn golpe_doc(&self, x: f32, y: f32) -> Golpe {
        if self.cajas.is_empty() {
            return Golpe::Texto { pos: 0, enlace: None };
        }
        if y < 0.0 {
            return Golpe::Texto { pos: 0, enlace: None };
        }
        let i = self.cajas.partition_point(|c| c.y + c.alto <= y);
        match self.cajas.get(i) {
            Some(c) => c.golpe(x, y - c.y),
            None => Golpe::Texto { pos: self.ed.texto.len(), enlace: None },
        }
    }

    fn a_doc(&self, x: f32, y: f32) -> (f32, f32) {
        let g = self.geo();
        (x - g.col_x, y - g.area.y - g.arriba + self.scroll)
    }

    fn mostrar_caret(&mut self) {
        let Some((_, y, h)) = self.caret_doc() else { return };
        let g = self.geo();
        let vis = g.area.h - g.arriba;
        let margen = (self.m().lh * 1.5).min(vis / 3.0);
        if y - margen < self.scroll_meta {
            self.scroll_meta = (y - margen).max(0.0);
        } else if y + h + margen > self.scroll_meta + vis {
            self.scroll_meta = y + h + margen - vis;
        }
        self.scroll_meta = self.scroll_meta.clamp(0.0, self.max_scroll());
        self.scroll = self.scroll_meta;
    }

    // ───────────── Pintar ─────────────

    fn pintar(&mut self) {
        if self.oculta {
            return;
        }
        self.asegurar_disposicion();
        if self.seguir_caret {
            self.seguir_caret = false;
            self.mostrar_caret();
        }
        let e = self.e;
        let t = self.tema.clone();
        let g = self.geo();
        self.zonas.clear();
        self.rutas_zona.clear();
        let (w, h) = (self.w as f32, self.h as f32);
        let lz = &mut self.lienzo;
        lz.fill(tiny_skia::Color::from_rgba8(t.fondo[0], t.fondo[1], t.fondo[2], 255));

        // Documento.
        let rec = Recorte::de(g.area.x, g.area.y, g.area.w, g.area.h);
        if self.ajustes {
            self.pintar_ajustes(&g);
        } else if self.nota.is_some() {
            self.zonas.push((g.area, Zona::Editor));
            let oy = g.area.y + g.arriba - self.scroll;
            let sel = self.ed.seleccion();
            let ini = self.cajas.partition_point(|c| c.y + c.alto < self.scroll - 10.0);
            for c in &self.cajas[ini..] {
                let y = oy + c.y;
                if y > h {
                    break;
                }
                c.pintar(&mut self.lienzo, &mut self.le, &self.recursos, g.col_x, y, rec, &t, e, sel.clone());
            }
            // Cursor.
            let ver_caret = self.foco == Foco::Editor && !self.lectura && !self.sin_tocar && self.activa && sel.is_none() && (self.parpadeo || self.arrastre.is_some());
            if let Some((x, y, hh)) = self.caret_doc() {
                let (sx, sy) = (g.col_x + x, oy + y);
                if ver_caret && sy + hh > g.area.y && sy < h {
                    pincel::rect(&mut self.lienzo, sx.round() - (e * 0.5).round(), sy, (2.0 * e).round().max(2.0), hh, e, t.acento);
                }
                posicionar_ime(self.hwnd, sx as i32, (sy + hh) as i32);
            }
            // Barra de desplazamiento.
            let total = self.alto_doc + g.arriba + g.area.h * 0.35;
            if total > g.area.h + 1.0 {
                let ancho_b = if matches!(self.sobre, Some(Zona::BarraDesplazar)) || matches!(self.arrastre, Some(Arrastre::Barra { .. })) { 8.0 } else { 5.0 } * e;
                let alto_b = (g.area.h * g.area.h / total).max(36.0 * e);
                let y_b = g.area.y + (g.area.h - alto_b) * (self.scroll / self.max_scroll().max(1.0));
                let x_b = w - ancho_b - 3.0 * e;
                pincel::rect(&mut self.lienzo, x_b, y_b, ancho_b, alto_b, ancho_b / 2.0, con_alfa(t.tenue, 150));
                self.zonas.push((R { x: w - 14.0 * e, y: g.area.y, w: 14.0 * e, h: g.area.h }, Zona::BarraDesplazar));
            }
        } else {
            self.pintar_vacia(&g);
        }

        if self.resaltar && !self.ajustes && self.nota.is_some() {
            self.pintar_barra_res(&g);
        }

        // Barra de arriba.
        let lz = &mut self.lienzo;
        pincel::rect(lz, g.lat, 0.0, w - g.lat, g.area.y, 0.0, t.fondo);
        if (if self.ajustes { self.scroll_aj } else { self.scroll }) > 1.0 {
            pincel::rect(lz, g.lat, g.area.y - e.round(), w - g.lat, e.round().max(1.0), 0.0, t.borde);
        }
        let bh = g.area.y;
        let cerrar_w = (46.0 * e).round();
        let bot_h = (34.0 * e).round();
        let mut x_der = w;
        for (z, glifo) in [(Zona::Cerrar, '\u{E8BB}'), (Zona::Maximizar, if unsafe { IsZoomed(self.hwnd) } != 0 { '\u{E923}' } else { '\u{E922}' }), (Zona::Minimizar, '\u{E921}')] {
            x_der -= cerrar_w;
            let r = R { x: x_der, y: 0.0, w: cerrar_w, h: bot_h };
            let sobre = self.sobre == Some(z);
            if sobre {
                pincel::rect(&mut self.lienzo, r.x, r.y, r.w, r.h, 0.0, if z == Zona::Cerrar { t.cerrar } else { t.superficie });
            }
            let color = if sobre && z == Zona::Cerrar { [255, 255, 255, 255] } else if self.activa { t.suave } else { t.tenue };
            self.icono(glifo, r, 10.0, color);
            self.zonas.push((r, z));
        }
        x_der -= 8.0 * e;
        let paso = (34.0 * e).round();
        let yb = ((bh - paso) / 2.0).round();
        let herramientas = [
            (Zona::Ajustes, '\u{E713}', false),
            (Zona::Abrir, '\u{E838}', false),
            (Zona::Separar, '\u{EDE1}', false),
            (Zona::Fijar, if self.fijada { '\u{E841}' } else { '\u{E718}' }, self.fijada),
            (Zona::Resaltar, '\u{E7E6}', self.resaltar),
            (Zona::Lectura, if self.lectura && !self.resaltar { '\u{E72E}' } else { '\u{E785}' }, self.lectura && !self.resaltar),
            (Zona::Esquema, '\u{E8FD}', false),
        ];
        let mut visibles: Vec<(Zona, char, bool)> =
            herramientas.into_iter().filter(|(z, _, _)| !self.ajustes && (self.nota.is_some() || matches!(z, Zona::Abrir | Zona::Ajustes))).collect();
        // Si no caben junto al título, los menos usados pasan al menú «⋯» (el título guarda un mínimo).
        let izq = g.lat + 10.0 * e + if self.lateral { 6.0 * e } else { 2.0 * (paso + 2.0 * e) + 6.0 * e };
        let minimo_titulo = if self.nota.is_some() { 110.0 * e } else { 0.0 };
        let caben = ((x_der - izq - minimo_titulo) / paso).floor().max(0.0) as usize;
        self.en_mas.clear();
        if visibles.len() > caben {
            for z in [Zona::Abrir, Zona::Fijar, Zona::Ajustes, Zona::Esquema, Zona::Lectura, Zona::Resaltar, Zona::Separar] {
                if visibles.len() + 1 <= caben {
                    break;
                }
                if let Some(k) = visibles.iter().position(|v| v.0 == z) {
                    self.en_mas.push(visibles.remove(k).0);
                }
            }
            if !self.en_mas.is_empty() {
                visibles.insert(0, (Zona::Mas, '\u{E712}', false));
            }
        }
        for (z, glifo, encendido) in visibles {
            x_der -= paso;
            let r = R { x: x_der, y: yb, w: paso, h: paso };
            self.boton(r, z, glifo, encendido);
        }
        // A la izquierda: lista y nueva (si la lista está cerrada) y el título.
        let mut x_izq = g.lat + 10.0 * e;
        if !self.lateral {
            for (z, glifo) in [(Zona::Lateral, '\u{E8A0}'), (Zona::Nueva, '\u{E932}')] {
                let r = R { x: x_izq, y: yb, w: paso, h: paso };
                self.boton(r, z, glifo, false);
                x_izq += paso + 2.0 * e;
            }
            x_izq += 6.0 * e;
        } else {
            x_izq += 6.0 * e;
        }
        if self.ajustes {
            // Volver y el título de la pantalla.
            let r = R { x: x_izq - 6.0 * e, y: yb, w: paso, h: paso };
            self.boton(r, Zona::Volver, '\u{E72B}', false);
            let b = self.le.etiqueta("Ajustes", (14.0 * e).round(), 600, Fam::Sans, 0.0);
            let y = ((bh - b.metrics().line_height) / 2.0).round();
            self.le.pintar(&mut self.lienzo, &b, x_izq + paso + 2.0 * e, y, t.texto, Recorte::de(0.0, 0.0, w, h));
        } else {
            self.pintar_titulo(x_izq, x_der - 8.0 * e, bh);
        }

        // Lista lateral.
        if self.lateral {
            self.pintar_lateral(&g);
        }

        // Ayuda del botón.
        if self.ayuda {
            if let Some((r, z)) = self.sobre.and_then(|z| self.zonas.iter().rev().find(|(_, zz)| *zz == z).copied()) {
                if let Some(txt) = texto_ayuda(z, self.lectura, self.fijada, self.ver_ocultas) {
                    let b = self.le.etiqueta(txt, (12.0 * e).round(), 400, Fam::Sans, 0.0);
                    let tw = letras::ancho(&b) + 16.0 * e;
                    let th = (26.0 * e).round();
                    let x = (r.x + r.w / 2.0 - tw / 2.0).clamp(4.0 * e, w - tw - 4.0 * e);
                    let y = r.y + r.h + 6.0 * e;
                    pincel::rect(&mut self.lienzo, x, y, tw, th, 6.0 * e, t.superficie2);
                    pincel::borde(&mut self.lienzo, x, y, tw, th, 6.0 * e, e.max(1.0), t.borde);
                    let ly = y + (th - b.metrics().line_height) / 2.0;
                    self.le.pintar(&mut self.lienzo, &b, x + 8.0 * e, ly, t.texto, Recorte::de(0.0, 0.0, w, h));
                }
            }
        }
        self.pintar_globo();
        self.pintar_menu_mas();
    }

    fn icono(&mut self, glifo: char, r: R, tam: f32, color: Rgba) {
        let b = self.le.etiqueta(&glifo.to_string(), (tam * self.e).round(), 400, Fam::Iconos, 0.0);
        let bw = letras::ancho(&b);
        let lh = b.metrics().line_height;
        let (w, h) = (self.w as f32, self.h as f32);
        self.le.pintar(&mut self.lienzo, &b, (r.x + (r.w - bw) / 2.0).round(), (r.y + (r.h - lh) / 2.0).round(), color, Recorte::de(0.0, 0.0, w, h));
    }

    fn boton(&mut self, r: R, z: Zona, glifo: char, encendido: bool) {
        let t = &self.tema;
        let fondo = if self.presionado == Some(z) && self.sobre == Some(z) {
            t.superficie2
        } else if self.sobre == Some(z) {
            t.superficie
        } else {
            [0, 0, 0, 0]
        };
        let color = if encendido { t.acento } else if self.activa { t.suave } else { t.tenue };
        pincel::rect(&mut self.lienzo, r.x, r.y, r.w, r.h, 7.0 * self.e, fondo);
        self.icono(glifo, r, 15.0, color);
        self.zonas.push((r, z));
    }

    fn pintar_titulo(&mut self, x0: f32, x1: f32, bh: f32) {
        let e = self.e;
        let t = self.tema.clone();
        let (w, h) = (self.w as f32, self.h as f32);
        let todo = Recorte::de(0.0, 0.0, w, h);
        let tam = (14.0 * e).round();
        if self.foco == Foco::Renombrar {
            let ancho_c = (x1 - x0).min(320.0 * e);
            let r = R { x: x0 - 6.0 * e, y: (bh - 30.0 * e) / 2.0, w: ancho_c, h: 30.0 * e };
            pincel::rect(&mut self.lienzo, r.x, r.y, r.w, r.h, 6.0 * e, t.superficie);
            pincel::borde(&mut self.lienzo, r.x, r.y, r.w, r.h, 6.0 * e, (1.5 * e).round(), t.acento);
            self.pintar_entrada(r.x + 6.0 * e, r.y, r.w - 12.0 * e, r.h, tam, 600);
            self.zonas.push((r, Zona::Titulo));
            return;
        }
        if self.nota.is_none() {
            return;
        }
        let titulo = self.titulo();
        let b = self.le.etiqueta(&titulo, tam, 600, Fam::Sans, ((x1 - x0) * 0.7).max(60.0 * e));
        let tw = letras::ancho(&b);
        let lh = b.metrics().line_height;
        let y = ((bh - lh) / 2.0).round();
        self.le.pintar(&mut self.lienzo, &b, x0, y, if self.activa { t.texto } else { t.suave }, todo);
        self.zonas.push((R { x: x0 - 4.0 * e, y: y - 4.0 * e, w: tw + 8.0 * e, h: lh + 8.0 * e }, Zona::Titulo));
        // Estado: palabras, sin guardar, error.
        let (estado, color) = if let Some(err) = &self.error_guardar {
            (format!("No se pudo guardar: {err}"), t.error)
        } else if self.resaltar {
            let n = self.resaltes.len();
            (format!("Resaltando · {n} {}", if n == 1 { "resaltado" } else { "resaltados" }), t.tenue)
        } else if self.lectura {
            (format!("Solo lectura · {} palabras", self.palabras), t.tenue)
        } else {
            (format!("{}{} palabras", if self.sucio { "• " } else { "" }, self.palabras), t.tenue)
        };
        let max = x1 - x0 - tw - 16.0 * e;
        let b2 = self.le.etiqueta(&estado, (12.0 * e).round(), 400, Fam::Sans, 0.0);
        if letras::ancho(&b2) <= max || self.error_guardar.is_some() {
            let b2 = if self.error_guardar.is_some() { self.le.etiqueta(&estado, (12.0 * e).round(), 400, Fam::Sans, max.max(40.0 * e)) } else { b2 };
            let y2 = ((bh - b2.metrics().line_height) / 2.0).round() + e;
            self.le.pintar(&mut self.lienzo, &b2, x0 + tw + 12.0 * e, y2, color, todo);
        }
    }

    /// Texto editable de una línea (buscar, renombrar) con su cursor al final.
    fn pintar_entrada(&mut self, x: f32, y: f32, w: f32, h: f32, tam: f32, peso: u16) {
        let t = self.tema.clone();
        let e = self.e;
        let b = self.le.etiqueta(&self.entrada, tam, peso, Fam::Sans, 0.0);
        let tw = letras::ancho(&b);
        let lh = b.metrics().line_height;
        let desplaz = (tw - w + 4.0 * e).max(0.0);
        let rec = Recorte::de(x, y, w, h);
        let ty = (y + (h - lh) / 2.0).round();
        if self.entrada_todo && !self.entrada.is_empty() {
            pincel::rect(&mut self.lienzo, x - desplaz, ty, tw, lh, 3.0 * e, t.seleccion);
        }
        self.le.pintar(&mut self.lienzo, &b, x - desplaz, ty, t.texto, rec);
        if self.parpadeo && self.activa {
            pincel::rect(&mut self.lienzo, x - desplaz + tw + e, ty + 2.0 * e, (1.5 * e).round().max(1.0), lh - 4.0 * e, 0.0, t.acento);
        }
    }

    fn pintar_lateral(&mut self, g: &Geo) {
        let e = self.e;
        let t = self.tema.clone();
        let (w, h) = (self.w as f32, self.h as f32);
        let lw = g.lat;
        pincel::rect(&mut self.lienzo, 0.0, 0.0, lw, h, 0.0, t.lateral);
        pincel::rect(&mut self.lienzo, lw - e.round().max(1.0), 0.0, e.round().max(1.0), h, 0.0, t.borde);
        let paso = (34.0 * e).round();
        let yb = ((g.area.y - paso) / 2.0).round();
        self.boton(R { x: 10.0 * e, y: yb, w: paso, h: paso }, Zona::Lateral, '\u{E8A0}', false);
        self.boton(R { x: lw - paso - 10.0 * e, y: yb, w: paso, h: paso }, Zona::Nueva, '\u{E932}', false);

        // Buscador.
        let bx = 12.0 * e;
        let by = g.area.y;
        let bw = lw - 24.0 * e;
        let bhh = (32.0 * e).round();
        let rb = R { x: bx, y: by, w: bw, h: bhh };
        pincel::rect(&mut self.lienzo, rb.x, rb.y, rb.w, rb.h, 8.0 * e, t.superficie);
        if self.foco == Foco::Buscar {
            pincel::borde(&mut self.lienzo, rb.x, rb.y, rb.w, rb.h, 8.0 * e, (1.5 * e).round(), t.acento);
        }
        self.icono('\u{E721}', R { x: bx + 4.0 * e, y: by, w: 26.0 * e, h: bhh }, 12.0, t.tenue);
        let tx = bx + 32.0 * e;
        let tam = (13.0 * e).round();
        if self.foco == Foco::Buscar {
            let guardada = std::mem::take(&mut self.entrada);
            self.entrada = self.busqueda.clone();
            let todo = self.entrada_todo;
            self.entrada_todo = false;
            self.pintar_entrada(tx, by, bw - 40.0 * e, bhh, tam, 400);
            self.entrada_todo = todo;
            self.entrada = guardada;
        } else {
            let vacio = if self.resaltar { "Buscar en resaltados" } else { "Buscar" };
            let (txt, c) = if self.busqueda.is_empty() { (vacio, t.tenue) } else { (self.busqueda.as_str(), t.texto) };
            let b = self.le.etiqueta(txt, tam, 400, Fam::Sans, bw - 40.0 * e);
            let ly = (by + (bhh - b.metrics().line_height) / 2.0).round();
            self.le.pintar(&mut self.lienzo, &b, tx, ly, c, Recorte::de(0.0, 0.0, w, h));
        }
        self.zonas.push((rb, Zona::Buscar));
        if self.resaltar {
            self.pintar_lista_resaltes(g, by + bhh + 10.0 * e);
            return;
        }

        // Notas de la carpeta.
        let ly0 = by + bhh + 10.0 * e;
        let fila = (FILA * e).round();
        // Pie: «Ocultas (N)» o, viéndolas, volver a la lista.
        let n_ocultas = self.cuantas_ocultas();
        let pie = if n_ocultas > 0 || self.ver_ocultas { (36.0 * e).round() } else { 0.0 };
        let h = h - pie;
        if pie > 0.0 {
            let r = R { x: 8.0 * e, y: h + 2.0 * e, w: lw - 16.0 * e, h: pie - 8.0 * e };
            pincel::rect(&mut self.lienzo, 0.0, h, lw - e.round().max(1.0), e.round().max(1.0), 0.0, t.borde);
            if self.sobre == Some(Zona::VerOcultas) {
                pincel::rect(&mut self.lienzo, r.x, r.y, r.w, r.h, 7.0 * e, t.superficie);
            }
            let (glifo, txt) = if self.ver_ocultas { ('\u{E72B}', "Volver a la lista".to_string()) } else { ('\u{ED1A}', format!("Ocultas ({n_ocultas})")) };
            self.icono(glifo, R { x: r.x + 2.0 * e, y: r.y, w: 26.0 * e, h: r.h }, 12.0, t.tenue);
            let b = self.le.etiqueta(&txt, (12.5 * e).round(), 400, Fam::Sans, r.w - 36.0 * e);
            self.le.pintar(&mut self.lienzo, &b, r.x + 30.0 * e, (r.y + (r.h - b.metrics().line_height) / 2.0).round(), t.suave, Recorte::de(0.0, 0.0, w, self.h as f32));
            self.zonas.push((r, Zona::VerOcultas));
        }
        let vis = self.items_visibles();
        // Un título largo sigue en un segundo renglón (y la fila crece).
        let tam_t = (13.5 * e).round();
        let ancho_t = lw - 40.0 * e;
        let extra = (19.0 * e).round();
        let titulos: Vec<Vec<String>> = vis
            .iter()
            .map(|&i| {
                let nombre = self.items[i].nombre.clone();
                if letras::ancho(&self.le.etiqueta(&nombre, tam_t, 600, Fam::Sans, 0.0)) <= ancho_t {
                    return vec![nombre];
                }
                let l = self.envolver(&nombre, tam_t, 600, ancho_t);
                if l.len() <= 2 { l } else { vec![l[0].clone(), l[1..].join(" ")] }
            })
            .collect();
        let altos: Vec<f32> = titulos.iter().map(|l| fila + (l.len().max(1) - 1) as f32 * extra).collect();
        let max_scroll = (altos.iter().sum::<f32>() - (h - ly0)).max(0.0);
        self.scroll_lat = self.scroll_lat.clamp(0.0, max_scroll);
        let rec = Recorte::de(0.0, ly0, lw, h - ly0);
        let actual = self.nota.as_ref().map(|n| n.ruta.to_string_lossy().into_owned());
        let ahora = ahora_local();
        if vis.is_empty() {
            let txt = if !self.busqueda.is_empty() { "Nada coincide" } else if self.ver_ocultas { "No hay notas ocultas" } else if n_ocultas > 0 { "Todas las notas están ocultas" } else { "No hay notas en esta carpeta" };
            let b = self.le.etiqueta(txt, (12.5 * e).round(), 400, Fam::Sans, lw - 24.0 * e);
            let bw2 = letras::ancho(&b);
            self.le.pintar(&mut self.lienzo, &b, (lw - bw2) / 2.0, ly0 + 20.0 * e, t.tenue, rec);
        }
        let mut y = ly0 - self.scroll_lat;
        for (n, &i) in vis.iter().enumerate() {
            let alto = altos[n];
            let y_fila = y;
            y += alto;
            if y_fila + alto < ly0 {
                continue;
            }
            if y_fila > h {
                break;
            }
            let y = y_fila;
            let it = self.items[i].clone();
            let r = R { x: 8.0 * e, y, w: lw - 16.0 * e, h: alto - 2.0 * e };
            let es_actual = actual.as_deref() == Some(it.ruta.as_str());
            let k = self.rutas_zona.len();
            let fondo = if es_actual { t.acento_suave } else if matches!(self.sobre, Some(Zona::Item(j)) | Some(Zona::OcultarItem(j)) if j == k) { t.superficie } else { [0, 0, 0, 0] };
            if fondo[3] > 0 {
                let yy = r.y.max(ly0);
                pincel::rect(&mut self.lienzo, r.x, yy, r.w, r.h - (yy - r.y), 8.0 * e, fondo);
            }
            let px = r.x + 12.0 * e;
            let ancho_t = r.w - 24.0 * e;
            for (m, linea) in titulos[n].iter().enumerate() {
                let b = self.le.etiqueta(linea, tam_t, 600, Fam::Sans, ancho_t);
                self.le.pintar(&mut self.lienzo, &b, px, r.y + 9.0 * e + m as f32 * extra, t.texto, rec);
            }
            let fecha = fecha_corta(it.fecha, &ahora);
            let bf = self.le.etiqueta(&fecha, (12.0 * e).round(), 400, Fam::Sans, 0.0);
            let fw = letras::ancho(&bf);
            let y2 = r.y + 32.0 * e + (titulos[n].len().max(1) - 1) as f32 * extra;
            self.le.pintar(&mut self.lienzo, &bf, px, y2, t.suave, rec);
            if !it.resumen.is_empty() && ancho_t - fw - 8.0 * e > 20.0 * e {
                let br = self.le.etiqueta(&it.resumen, (12.0 * e).round(), 400, Fam::Sans, ancho_t - fw - 8.0 * e);
                self.le.pintar(&mut self.lienzo, &br, px + fw + 8.0 * e, y2, t.tenue, rec);
            }
            let rz = R { x: r.x, y: r.y.max(ly0), w: r.w, h: (r.y + r.h - r.y.max(ly0)).max(0.0) };
            self.zonas.push((rz, Zona::Item(k)));
            // Al pasar el ratón: «×» para quitarla de la lista (o, viendo las ocultas, para devolverla).
            if matches!(self.sobre, Some(Zona::Item(j)) | Some(Zona::OcultarItem(j)) if j == k) {
                let d = (26.0 * e).round();
                let rb = R { x: r.x + r.w - d - 5.0 * e, y: r.y + 6.0 * e, w: d, h: d };
                if rb.y >= ly0 && rb.y + rb.h <= h {
                    let base = if es_actual { t.acento_suave } else { t.superficie };
                    let fondo_b = if self.sobre == Some(Zona::OcultarItem(k)) { t.superficie2 } else { base };
                    pincel::rect(&mut self.lienzo, rb.x - 4.0 * e, rb.y, rb.w + 4.0 * e, rb.h, 7.0 * e, if es_actual { t.lateral } else { base });
                    if es_actual {
                        pincel::rect(&mut self.lienzo, rb.x - 4.0 * e, rb.y, rb.w + 4.0 * e, rb.h, 7.0 * e, t.acento_suave);
                    }
                    pincel::rect(&mut self.lienzo, rb.x, rb.y, rb.w, rb.h, 7.0 * e, fondo_b);
                    let glifo = if self.ver_ocultas { '\u{E7A7}' } else { '\u{E711}' };
                    self.icono(glifo, rb, 10.0, if self.sobre == Some(Zona::OcultarItem(k)) { t.texto } else { t.suave });
                    self.zonas.push((rb, Zona::OcultarItem(k)));
                }
            }
            self.rutas_zona.push(PathBuf::from(&it.ruta));
        }
    }

    fn pintar_vacia(&mut self, g: &Geo) {
        let e = self.e;
        let t = self.tema.clone();
        let (w, h) = (self.w as f32, self.h as f32);
        let cx = g.area.x + g.area.w / 2.0;
        let cy = g.area.y + g.area.h * 0.42;
        let todo = Recorte::de(0.0, 0.0, w, h);
        let b = self.le.etiqueta("Sin nota abierta", (15.0 * e).round(), 600, Fam::Sans, 0.0);
        let bw = letras::ancho(&b);
        self.le.pintar(&mut self.lienzo, &b, cx - bw / 2.0, cy - 40.0 * e, t.texto, todo);
        let bw_btn = 150.0 * e;
        let bh = 34.0 * e;
        for (k, (z, txt)) in [(Zona::VaciaNueva, "Nueva nota  Ctrl+N"), (Zona::VaciaAbrir, "Abrir…  Ctrl+O")].into_iter().enumerate() {
            let x = cx - bw_btn - 6.0 * e + k as f32 * (bw_btn + 12.0 * e);
            let r = R { x, y: cy, w: bw_btn, h: bh };
            pincel::rect(&mut self.lienzo, r.x, r.y, r.w, r.h, 8.0 * e, if self.sobre == Some(z) { t.superficie2 } else { t.superficie });
            let b = self.le.etiqueta(txt, (12.5 * e).round(), 400, Fam::Sans, 0.0);
            let tw = letras::ancho(&b);
            self.le.pintar(&mut self.lienzo, &b, x + (bw_btn - tw) / 2.0, cy + (bh - b.metrics().line_height) / 2.0, t.texto, todo);
            self.zonas.push((r, z));
        }
    }

    fn presentar(&mut self, hdc: HDC) {
        let (w, h) = (self.lienzo.width() as i32, self.lienzo.height() as i32);
        let datos = self.lienzo.data_mut();
        for px in datos.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..unsafe { std::mem::zeroed() }
            },
            bmiColors: [unsafe { std::mem::zeroed() }],
        };
        unsafe { SetDIBitsToDevice(hdc, 0, 0, w as u32, h as u32, 0, 0, 0, h as u32, datos.as_ptr().cast(), &bmi, DIB_RGB_COLORS) };
    }

    // ───────────── Ratón ─────────────

    fn zona_en(&self, x: f32, y: f32) -> Option<Zona> {
        self.zonas.iter().rev().find(|(r, _)| r.tiene(x, y)).map(|(_, z)| *z)
    }

    fn golpe_ventana(&self, x: f32, y: f32) -> u32 {
        let e = self.e;
        let b = (6.0 * e).round();
        let (w, h) = (self.w as f32, self.h as f32);
        if unsafe { IsZoomed(self.hwnd) } == 0 {
            let (iz, de, ar, ab) = (x < b, x >= w - b, y < b, y >= h - b);
            match (iz, de, ar, ab) {
                (true, _, true, _) => return HTTOPLEFT,
                (_, true, true, _) => return HTTOPRIGHT,
                (true, _, _, true) => return HTBOTTOMLEFT,
                (_, true, _, true) => return HTBOTTOMRIGHT,
                (true, ..) => return HTLEFT,
                (_, true, ..) => return HTRIGHT,
                (_, _, true, _) => return HTTOP,
                (.., true) => return HTBOTTOM,
                _ => {}
            }
        }
        match self.zona_en(x, y) {
            Some(Zona::Editor) | Some(Zona::BarraDesplazar) | None if y < (BARRA * e).round() => HTCAPTION,
            Some(_) => HTCLIENT,
            None => HTCLIENT,
        }
    }

    fn cursor(&self) -> windows_sys::core::PCWSTR {
        match self.sobre {
            Some(Zona::Editor) => {
                if self.resaltar && !tecla(VK_CONTROL) { IDC_IBEAM } else if self.lectura || tecla(VK_CONTROL) { IDC_ARROW } else { IDC_IBEAM }
            }
            Some(Zona::Buscar) => IDC_IBEAM,
            Some(Zona::Titulo) if self.foco == Foco::Renombrar => IDC_IBEAM,
            _ => IDC_ARROW,
        }
    }

    fn mover_raton(&mut self, x: f32, y: f32) {
        let z = self.zona_en(x, y);
        if z != self.sobre {
            self.sobre = z;
            self.ayuda = false;
            unsafe {
                KillTimer(self.hwnd, T_AYUDA);
                if z.is_some_and(|z| texto_ayuda(z, self.lectura, self.fijada, self.ver_ocultas).is_some()) {
                    SetTimer(self.hwnd, T_AYUDA, 650, None);
                }
                let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut tme);
            }
            self.repintar();
        }
        // Globo con la nota al pasar por un resaltado que la tiene.
        let globo = if self.arrastre.is_none() && z == Some(Zona::Editor) && self.foco != Foco::Nota && !self.ajustes {
            let (dx, dy) = self.a_doc(x, y);
            let (Golpe::Texto { pos, .. } | Golpe::Casilla(pos)) = self.golpe_doc(dx, dy);
            self.resaltes.iter().position(|r| !r.nota.is_empty() && r.interior.start <= pos && pos <= r.todo.end).map(|i| (i, x, y))
        } else {
            None
        };
        if globo.map(|g| g.0) != self.globo.map(|g| g.0) || (globo.is_some() && self.globo.is_some_and(|g| (g.1 - x).abs() + (g.2 - y).abs() > 24.0 * self.e)) {
            self.globo = globo;
            self.repintar();
        }
        match self.arrastre {
            Some(Arrastre::Seleccion) => {
                self.asegurar_disposicion();
                let (dx, dy) = self.a_doc(x, y);
                let (Golpe::Texto { pos, .. } | Golpe::Casilla(pos)) = self.golpe_doc(dx, dy);
                if pos != self.ed.cursor {
                    self.ed.mover(pos, true);
                    self.repintar();
                }
                let g = self.geo();
                if y < g.area.y || y > g.area.y + g.area.h {
                    unsafe { SetTimer(self.hwnd, T_ANIM, 16, None) };
                }
            }
            Some(Arrastre::Barra { desde_y, scroll0 }) => {
                let g = self.geo();
                let total = self.alto_doc + g.arriba + g.area.h * 0.35;
                let k = total / g.area.h;
                self.scroll = (scroll0 + (y - desde_y) * k).clamp(0.0, self.max_scroll());
                self.scroll_meta = self.scroll;
                self.repintar();
            }
            None => {}
        }
    }

    fn salir_raton(&mut self) {
        if self.sobre.is_some() && self.arrastre.is_none() {
            self.sobre = None;
            self.ayuda = false;
            self.repintar();
        }
    }

    fn presionar(&mut self, x: f32, y: f32) {
        let z = self.zona_en(x, y);
        if self.menu_mas && !matches!(z, Some(Zona::Mas | Zona::OpcionMas(_))) {
            self.menu_mas = false;
            self.repintar();
            return;
        }
        self.presionado = z;
        self.ayuda = false;
        let ahora = Instant::now();
        let doble = Duration::from_millis(unsafe { GetDoubleClickTime() } as u64);
        let (t0, x0, y0, n) = self.clics;
        let n = if ahora - t0 < doble && (x - x0).abs() < 5.0 * self.e && (y - y0).abs() < 5.0 * self.e { (n % 3) + 1 } else { 1 };
        self.clics = (ahora, x, y, n);
        if self.foco == Foco::Renombrar && z != Some(Zona::Titulo) {
            self.terminar_renombrar(true);
        }
        if self.foco == Foco::Nota && z != Some(Zona::ResCaja) {
            self.terminar_nota(false);
        }
        match z {
            Some(Zona::Editor) => {
                if self.foco == Foco::Buscar {
                    self.foco = Foco::Editor;
                }
                if self.foco == Foco::Nota {
                    self.terminar_nota(false);
                }
                self.barra_res = None;
                self.globo = None;
                self.asegurar_disposicion();
                let (dx, dy) = self.a_doc(x, y);
                match self.golpe_doc(dx, dy) {
                    Golpe::Casilla(p) if !self.lectura => {
                        self.ed.alternar_tarea(p);
                        self.tras_editar();
                        self.seguir_caret = false;
                    }
                    Golpe::Texto { enlace: Some(u), .. } if (self.lectura && !self.resaltar) || tecla(VK_CONTROL) => self.abrir_enlace(&u),
                    Golpe::Texto { pos, .. } | Golpe::Casilla(pos) => {
                        let pos = self.ed.ajustar(pos);
                        let extender = tecla(VK_SHIFT);
                        match n {
                            2 => {
                                let r = self.ed.palabra_en(pos);
                                self.ed.seleccionar(r);
                            }
                            3 => {
                                let r = self.ed.inicio_linea(pos)..self.ed.fin_linea(pos);
                                self.ed.seleccionar(r);
                            }
                            _ => self.ed.mover(pos, extender),
                        }
                        self.x_deseada = None;
                        self.sin_tocar = false;
                        self.congelado = Some(self.activos());
                        self.arrastre = Some(Arrastre::Seleccion);
                        self.parpadeo = true;
                        self.ultima_tecla = Instant::now();
                    }
                }
                self.repintar();
            }
            Some(Zona::BarraDesplazar) => {
                self.arrastre = Some(Arrastre::Barra { desde_y: y, scroll0: self.scroll });
            }
            Some(Zona::Titulo) if self.foco != Foco::Renombrar => {
                if n >= 2 {
                    self.empezar_renombrar();
                } else {
                    self.pendientes.push(Orden::MoverVentana);
                }
            }
            Some(Zona::Buscar) => {
                self.foco = Foco::Buscar;
                self.repintar();
            }
            Some(Zona::Item(i)) => {
                if let Some(ruta) = self.rutas_zona.get(i).cloned() {
                    if self.nota.as_ref().map(|n| n.ruta != ruta).unwrap_or(true) {
                        self.abrir_nota(&ruta);
                    }
                }
            }
            _ => self.repintar(),
        }
    }

    fn soltar(&mut self, x: f32, y: f32) {
        let z = self.zona_en(x, y);
        let presionado = self.presionado.take();
        let arrastre = self.arrastre.take();
        if arrastre.is_some() {
            unsafe { KillTimer(self.hwnd, T_ANIM) };
            if self.congelado.take().is_some() {
                self.redisponer = true;
            }
            if self.resaltar && matches!(arrastre, Some(Arrastre::Seleccion)) {
                self.tras_seleccion_resaltar();
            }
            self.repintar();
        }
        if z.is_none() || z != presionado {
            self.repintar();
            return;
        }
        match z.unwrap() {
            Zona::Lateral => {
                self.lateral = !self.lateral;
                self.redisponer = true;
            }
            Zona::Nueva | Zona::VaciaNueva => self.nueva_nota(),
            Zona::Abrir | Zona::VaciaAbrir => self.pendientes.push(Orden::Dialogo),
            // En modo resaltar, el esquema abre el panel de resaltados si estaba cerrado.
            Zona::Esquema if self.resaltar && !self.lateral => {
                self.lateral = true;
                self.redisponer = true;
            }
            Zona::Esquema => self.menu_esquema(),
            Zona::Mas => self.menu_mas(),
            Zona::OcultarItem(k) => {
                if let Some(ruta) = self.rutas_zona.get(k).cloned() {
                    let si = !self.ver_ocultas;
                    self.ocultar_nota(&ruta, si);
                }
            }
            Zona::VerOcultas => {
                self.ver_ocultas = !self.ver_ocultas;
                self.scroll_lat = 0.0;
            }
            Zona::OpcionMas(k) => {
                self.menu_mas = false;
                let id = match self.en_mas.get(k as usize) {
                    Some(Zona::Ajustes) => 1,
                    Some(Zona::Abrir) => 2,
                    Some(Zona::Separar) => 3,
                    Some(Zona::Fijar) => 4,
                    Some(Zona::Esquema) => 5,
                    Some(Zona::Resaltar) => 6,
                    Some(Zona::Lectura) => 7,
                    _ => 0,
                };
                self.elegido(Menu::Mas, id);
            }
            Zona::Resaltar => self.alternar_resaltar(),
            Zona::ResColor(k) => self.aplicar_color(k),
            Zona::ResNota => self.empezar_nota(),
            Zona::ResQuitar => self.quitar_resalte(),
            Zona::ItemRes(i) => self.ir_a_resalte(i),
            Zona::FiltroRes(k) => {
                self.filtro_color = if self.filtro_color == Some(k) { None } else { Some(k) };
                self.scroll_lat = 0.0;
            }
            Zona::Ajustes => self.abrir_ajustes(),
            Zona::Volver => self.cerrar_ajustes(),
            Zona::AjTema(k) => {
                let mut p = nota::preferencias();
                p.tema = k;
                nota::guardar_preferencias(p);
                self.revisar_tema();
            }
            Zona::AjZoom(d) => self.cambiar_zoom(d as f32 * 0.1),
            Zona::AjAncho(k) => {
                self.ancho = k;
                let mut p = nota::preferencias();
                p.ancho = k;
                nota::guardar_preferencias(p);
                self.redisponer = true;
            }
            Zona::AjLateral => {
                self.lateral = !self.lateral;
                self.redisponer = true;
            }
            Zona::AjEstilo(k) => {
                let mut p = nota::preferencias();
                p.estilo = k;
                if k == 2 && (1..=2).contains(&p.asomo) {
                    p.asomo = 0;
                }
                nota::guardar_preferencias(p);
            }
            Zona::AjAsomo(k) => {
                let mut p = nota::preferencias();
                if !(p.estilo == 2 && (1..=2).contains(&k)) {
                    p.asomo = k;
                    nota::guardar_preferencias(p);
                }
            }
            Zona::AjColor(k) => {
                self.poner_color_etiqueta(k);
                self.vistas_aj = None;
            }
            Zona::Lectura => self.alternar_lectura(),
            Zona::Fijar => {
                self.fijada = !self.fijada;
                self.pendientes.push(Orden::Fijar(self.fijada));
            }
            Zona::Separar => self.esconder(),
            Zona::Minimizar => self.pendientes.push(Orden::Minimizar),
            Zona::Maximizar => self.pendientes.push(Orden::MaxRestaurar),
            Zona::Cerrar => self.pendientes.push(Orden::Cerrar),
            _ => {}
        }
        self.repintar();
    }

    fn clic_derecho(&mut self, x: f32, y: f32) {
        let mut pt = POINT { x: x as i32, y: y as i32 };
        unsafe { ClientToScreen(self.hwnd, &mut pt) };
        match self.zona_en(x, y) {
            Some(Zona::Item(i)) => {
                let Some(ruta) = self.rutas_zona.get(i).cloned() else { return };
                let quitar = if self.ver_ocultas { "Volver a mostrar en la lista" } else { "Quitar de la lista (no se borra)" };
                let opciones = vec![(1, "Abrir".into(), true), (2, "Cambiar nombre".into(), true), (3, "Mostrar en la carpeta".into(), true), (5, quitar.into(), true), (0, String::new(), true), (4, "Mover a la papelera".into(), true)];
                self.pendientes.push(Orden::Menu { tipo: Menu::Nota(ruta), opciones, x: pt.x, y: pt.y });
            }
            Some(Zona::Editor) => {
                let hay_sel = self.ed.seleccion().is_some();
                let editable = !self.lectura;
                let opciones = vec![
                    (1, "Cortar\tCtrl+X".into(), hay_sel && editable),
                    (2, "Copiar\tCtrl+C".into(), hay_sel),
                    (3, "Pegar\tCtrl+V".into(), editable),
                    (0, String::new(), true),
                    (4, "Seleccionar todo\tCtrl+A".into(), true),
                    (0, String::new(), true),
                    (5, if self.fuente { "Ver formateado\tCtrl+/" } else { "Ver el Markdown tal cual\tCtrl+/" }.into(), true),
                ];
                self.pendientes.push(Orden::Menu { tipo: Menu::Editor, opciones, x: pt.x, y: pt.y });
            }
            _ => {}
        }
    }

    /// Después de mandar una nota a la papelera (fuera del préstamo: SHFileOperation procesa mensajes).
    fn tras_papelera(&mut self, ruta: &Path, ok: bool) {
        if !ok {
            self.pendientes.push(Orden::Aviso("No se pudo mover a la papelera.".into()));
            return;
        }
        if self.nota.as_ref().is_some_and(|n| n.ruta == ruta) {
            self.nota = None;
            self.ed = Editor::default();
            self.sucio = false;
            self.redisponer = true;
            self.version_bloques = u64::MAX;
            self.refrescar_lista();
            if let Some(sig) = self.items.first().map(|i| PathBuf::from(&i.ruta)) {
                self.abrir_nota(&sig);
            }
            self.pendientes.push(Orden::Titulo(format!("{} — Folio", self.titulo())));
        } else {
            self.refrescar_lista();
        }
        self.repintar();
    }

    fn elegido(&mut self, tipo: Menu, id: u32) {
        match tipo {
            Menu::Mas => match id {
                1 => self.abrir_ajustes(),
                2 => self.pendientes.push(Orden::Dialogo),
                3 => self.esconder(),
                4 => {
                    self.fijada = !self.fijada;
                    self.pendientes.push(Orden::Fijar(self.fijada));
                }
                5 => self.menu_esquema(),
                6 => self.alternar_resaltar(),
                7 => self.alternar_lectura(),
                _ => {}
            },
            Menu::Esquema => {
                let titulos = self.titulos();
                if let Some((_, _, pos)) = titulos.get(id as usize - 100) {
                    self.ir_a(*pos);
                }
            }
            Menu::Nota(ruta) => match id {
                1 => self.abrir_nota(&ruta),
                2 => {
                    if self.nota.as_ref().map(|n| n.ruta != ruta).unwrap_or(true) {
                        self.abrir_nota(&ruta);
                    }
                    self.empezar_renombrar();
                }
                3 => self.pendientes.push(Orden::MostrarEnCarpeta(ruta)),
                5 => {
                    let si = !self.ver_ocultas;
                    self.ocultar_nota(&ruta, si);
                }
                4 => {
                    if self.nota.as_ref().is_some_and(|n| n.ruta == ruta) {
                        self.guardar();
                    }
                    self.pendientes.push(Orden::Papelera(ruta));
                }
                _ => {}
            },
            Menu::Editor => match id {
                1 => self.cortar(),
                2 => self.copiar(),
                3 => self.pegar(),
                4 => {
                    self.ed.seleccionar(0..self.ed.texto.len());
                    self.tras_mover();
                }
                5 => self.alternar_fuente(),
                _ => {}
            },
        }
        self.repintar();
    }

    fn rueda(&mut self, d: f32, x: f32, _y: f32) {
        if tecla(VK_CONTROL) {
            self.cambiar_zoom(if d > 0.0 { 0.1 } else { -0.1 });
            return;
        }
        if self.ajustes && x >= self.geo().lat {
            let max = (self.alto_aj - self.geo().area.h).max(0.0);
            self.scroll_aj = (self.scroll_aj - d * 80.0 * self.e).clamp(0.0, max);
            self.repintar();
            return;
        }
        if self.lateral && x < self.geo().lat {
            self.scroll_lat = (self.scroll_lat - d * 3.0 * FILA * self.e * 0.5).max(0.0);
            self.repintar();
            return;
        }
        self.asegurar_disposicion();
        self.scroll_meta = (self.scroll_meta - d * 110.0 * self.e).clamp(0.0, self.max_scroll());
        unsafe { SetTimer(self.hwnd, T_ANIM, 16, None) };
    }

    fn cambiar_zoom(&mut self, delta: f32) {
        let z = if delta == 0.0 { 1.0 } else { ((self.zoom + delta) * 10.0).round() / 10.0 };
        self.zoom = z.clamp(0.7, 1.8);
        self.redisponer = true;
        self.seguir_caret = true;
        self.repintar();
    }

    fn temporizador(&mut self, id: usize) {
        match id {
            T_GUARDAR => {
                unsafe { KillTimer(self.hwnd, T_GUARDAR) };
                self.guardar();
            }
            T_PARPADEO => {
                // Deja de parpadear tras un rato quieto (el cursor queda visible): así no gasta.
                if self.ultima_tecla.elapsed() < Duration::from_secs(12) && self.activa && !self.oculta {
                    self.parpadeo = !self.parpadeo;
                    self.repintar();
                } else if !self.parpadeo {
                    self.parpadeo = true;
                    self.repintar();
                }
            }
            T_AYUDA => {
                unsafe { KillTimer(self.hwnd, T_AYUDA) };
                if self.sobre.is_some() && self.presionado.is_none() {
                    self.ayuda = true;
                    self.repintar();
                }
            }
            T_ANIM => {
                let mut sigue = false;
                if let Some(Arrastre::Seleccion) = self.arrastre {
                    let mut pt = POINT { x: 0, y: 0 };
                    unsafe {
                        GetCursorPos(&mut pt);
                        ScreenToClient(self.hwnd, &mut pt);
                    }
                    let g = self.geo();
                    let y = pt.y as f32;
                    let d = if y < g.area.y { y - g.area.y } else if y > g.area.y + g.area.h { y - g.area.y - g.area.h } else { 0.0 };
                    if d != 0.0 {
                        self.scroll_meta = (self.scroll_meta + d * 0.4).clamp(0.0, self.max_scroll());
                        self.scroll = self.scroll_meta;
                        self.mover_raton(pt.x as f32, y);
                        sigue = true;
                    }
                }
                let dif = self.scroll_meta - self.scroll;
                if dif.abs() > 0.5 {
                    self.scroll += dif * 0.35;
                    sigue = true;
                } else {
                    self.scroll = self.scroll_meta;
                }
                if !sigue {
                    unsafe { KillTimer(self.hwnd, T_ANIM) };
                }
                self.repintar();
            }
            _ => {}
        }
    }

    // ───────────── Teclado ─────────────

    fn tecla(&mut self, vk: u16) -> bool {
        let (ctrl, shift) = self.mods.unwrap_or_else(|| (tecla(VK_CONTROL) && !tecla(VK_MENU), tecla(VK_SHIFT)));
        self.ayuda = false;
        if self.foco != Foco::Editor {
            return self.tecla_entrada(vk, ctrl);
        }
        if self.ajustes {
            if vk == VK_ESCAPE || (ctrl && vk == 0xBC) {
                self.cerrar_ajustes();
                return true;
            }
            // Los atajos de ventana siguen; lo demás no toca la nota de atrás.
            if !(ctrl && matches!(vk, 0x4E | 0x4F | 0x57 | 0x4C | 0x48)) {
                return true;
            }
        }
        if ctrl && shift && vk == 0x4F {
            self.menu_esquema();
            return true;
        }
        if ctrl && vk == 0xBC {
            self.abrir_ajustes();
            return true;
        }
        // Ctrl+/ (en teclado español la barra es Mayús+7).
        if ctrl && (vk == 0xBF || vk == 0x6F || (shift && vk == 0x37)) {
            self.alternar_fuente();
            return true;
        }
        if ctrl {
            let hecho = match vk {
                0x4E => {
                    self.nueva_nota();
                    true
                }
                0x4F => {
                    self.pendientes.push(Orden::Dialogo);
                    true
                }
                0x53 => {
                    self.guardar();
                    true
                }
                0x57 => {
                    self.pendientes.push(Orden::Cerrar);
                    true
                }
                0x45 => {
                    self.alternar_lectura();
                    true
                }
                0x52 => {
                    self.alternar_resaltar();
                    true
                }
                0x48 => {
                    self.esconder();
                    true
                }
                0x4C | 0xDC => {
                    self.lateral = !self.lateral;
                    self.redisponer = true;
                    self.repintar();
                    true
                }
                0x46 => {
                    self.lateral = true;
                    self.foco = Foco::Buscar;
                    self.redisponer = true;
                    self.repintar();
                    true
                }
                0xBB | 0x6B => {
                    self.cambiar_zoom(0.1);
                    true
                }
                0xBD | 0x6D => {
                    self.cambiar_zoom(-0.1);
                    true
                }
                0x30 | 0x60 => {
                    self.cambiar_zoom(0.0);
                    true
                }
                _ => false,
            };
            if hecho {
                return true;
            }
        }
        if self.nota.is_none() {
            return false;
        }
        if vk == VK_F2 {
            self.empezar_renombrar();
            return true;
        }
        // Moverse (también en modo lectura, para seleccionar y copiar).
        self.asegurar_disposicion();
        let c = self.ed.cursor;
        let nueva = match vk {
            VK_LEFT => Some(if !shift && self.ed.seleccion().is_some() { self.ed.seleccion().unwrap().start } else if ctrl { self.ed.palabra_anterior(c) } else { self.ed.anterior(c) }),
            VK_RIGHT => Some(if !shift && self.ed.seleccion().is_some() { self.ed.seleccion().unwrap().end } else if ctrl { self.ed.palabra_siguiente(c) } else { self.ed.siguiente(c) }),
            VK_UP | VK_DOWN if !ctrl => self.vertical(vk == VK_UP, None),
            VK_UP | VK_DOWN => {
                self.scroll_meta = (self.scroll_meta + if vk == VK_UP { -1.0 } else { 1.0 } * self.m().lh).clamp(0.0, self.max_scroll());
                self.scroll = self.scroll_meta;
                self.repintar();
                return true;
            }
            VK_PRIOR | VK_NEXT => {
                let g = self.geo();
                let d = (g.area.h * 0.85) * if vk == VK_PRIOR { -1.0 } else { 1.0 };
                self.scroll_meta = (self.scroll_meta + d).clamp(0.0, self.max_scroll());
                self.scroll = self.scroll_meta;
                self.vertical(vk == VK_PRIOR, Some(d))
            }
            VK_HOME => Some(if ctrl { 0 } else { self.extremo_visual(false) }),
            VK_END => Some(if ctrl { self.ed.texto.len() } else { self.extremo_visual(true) }),
            _ => None,
        };
        if let Some(p) = nueva {
            let x = self.x_deseada;
            self.ed.mover(p, shift);
            self.tras_mover();
            if matches!(vk, VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT) {
                self.x_deseada = x;
            } else {
                self.x_deseada = None;
            }
            return true;
        }
        if ctrl {
            match vk {
                0x41 => {
                    self.ed.seleccionar(0..self.ed.texto.len());
                    self.tras_mover();
                    return true;
                }
                0x43 => {
                    self.copiar();
                    return true;
                }
                _ => {}
            }
        }
        if vk == VK_ESCAPE && self.menu_mas {
            self.menu_mas = false;
            self.repintar();
            return true;
        }
        if vk == VK_ESCAPE {
            self.barra_res = None;
            if self.ed.seleccion().is_some() {
                self.ed.ancla = None;
                self.tras_mover();
            }
            self.repintar();
            return true;
        }
        if self.resaltar && self.tecla_resaltar(vk, ctrl, shift) {
            return true;
        }
        if self.lectura {
            return false;
        }
        if ctrl {
            match vk {
                0x5A if shift => self.ed.rehacer(),
                0x5A => self.ed.deshacer(),
                0x59 => self.ed.rehacer(),
                0x58 => {
                    self.cortar();
                    return true;
                }
                0x56 => {
                    self.pegar();
                    return true;
                }
                // Negrita, cursiva y enlace son de Markdown
                0x42 | 0x49 | 0x4B if self.ed.plano => return true,
                0x42 => {
                    self.ed.envolver("**");
                    true
                }
                0x49 => {
                    self.ed.envolver("*");
                    true
                }
                0x4B => {
                    let sel = self.ed.texto_seleccionado().unwrap_or("").to_string();
                    let txt = if sel.is_empty() { "texto".to_string() } else { sel };
                    let ini = self.ed.seleccion().map(|r| r.start).unwrap_or(self.ed.cursor);
                    self.ed.escribir(&format!("[{txt}](url)"));
                    let u = ini + txt.len() + 3;
                    self.ed.seleccionar(u..u + 3);
                    true
                }
                VK_BACK => {
                    self.ed.borrar_atras(true);
                    true
                }
                VK_DELETE => {
                    self.ed.borrar_adelante(true);
                    true
                }
                _ => return false,
            };
            self.tras_editar();
            return true;
        }
        match vk {
            VK_RETURN => self.ed.intro(),
            VK_TAB => self.ed.sangrar(shift),
            VK_BACK => self.ed.borrar_atras(false),
            VK_DELETE => self.ed.borrar_adelante(false),
            _ => return false,
        }
        self.tras_editar();
        true
    }

    fn tecla_entrada(&mut self, vk: u16, ctrl: bool) -> bool {
        let es_buscar = self.foco == Foco::Buscar;
        match vk {
            VK_RETURN if self.foco == Foco::Nota => self.terminar_nota(true),
            VK_ESCAPE if self.foco == Foco::Nota => self.terminar_nota(false),
            VK_RETURN if es_buscar && self.resaltar => {
                self.bloques_al_dia();
                if let Some(&i) = self.resaltes_visibles().first() {
                    self.foco = Foco::Editor;
                    self.ir_a_resalte(i);
                }
            }
            VK_RETURN => {
                if es_buscar {
                    if let Some(&i) = self.items_visibles().first() {
                        let ruta = PathBuf::from(&self.items[i].ruta);
                        self.foco = Foco::Editor;
                        self.abrir_nota(&ruta);
                    }
                } else {
                    self.terminar_renombrar(true);
                }
            }
            VK_ESCAPE => {
                if es_buscar {
                    if self.busqueda.is_empty() {
                        self.foco = Foco::Editor;
                    }
                    self.busqueda.clear();
                } else {
                    self.terminar_renombrar(false);
                }
            }
            VK_BACK => {
                let s = if es_buscar { &mut self.busqueda } else { &mut self.entrada };
                if self.entrada_todo && !es_buscar {
                    s.clear();
                } else if ctrl {
                    let t = s.trim_end().to_string();
                    let corte = t.rfind(' ').map(|i| i + 1).unwrap_or(0);
                    s.truncate(corte);
                } else {
                    s.pop();
                }
                self.entrada_todo = false;
            }
            0x41 if ctrl => self.entrada_todo = !es_buscar,
            0x56 if ctrl => {
                if let Some(t) = portapapeles::texto(self.hwnd) {
                    let t = t.lines().next().unwrap_or("").to_string();
                    self.escribir_entrada(&t);
                }
            }
            VK_TAB => {
                self.foco = Foco::Editor;
            }
            _ => return false,
        }
        self.scroll_lat = 0.0;
        self.repintar();
        true
    }

    fn escribir_entrada(&mut self, s: &str) {
        if self.foco == Foco::Buscar {
            self.busqueda.push_str(s);
            self.scroll_lat = 0.0;
        } else {
            if self.entrada_todo {
                self.entrada.clear();
                self.entrada_todo = false;
            }
            self.entrada.push_str(s);
        }
        self.parpadeo = true;
        self.repintar();
    }

    fn caracter(&mut self, c: u16) {
        if std::mem::take(&mut self.tragar_char) && (c == 'n' as u16 || c == 'N' as u16) {
            return;
        }
        if self.ajustes && self.foco == Foco::Editor {
            return;
        }
        let ch = if (0xD800..0xDC00).contains(&c) {
            self.sustituto = Some(c);
            return;
        } else if (0xDC00..0xE000).contains(&c) {
            match self.sustituto.take() {
                Some(alto) => char::decode_utf16([alto, c]).next().and_then(Result::ok),
                None => None,
            }
        } else {
            char::from_u32(c as u32)
        };
        let Some(ch) = ch else { return };
        if (ch as u32) < 0x20 || ch == '\u{7f}' {
            return;
        }
        if self.foco != Foco::Editor {
            self.escribir_entrada(&ch.to_string());
            return;
        }
        if self.lectura || self.nota.is_none() {
            return;
        }
        let mut b = [0u8; 4];
        self.ed.escribir(ch.encode_utf8(&mut b));
        self.tras_editar();
    }

    fn vertical(&mut self, arriba: bool, salto: Option<f32>) -> Option<usize> {
        let (x, y, h) = self.caret_doc()?;
        let xd = *self.x_deseada.get_or_insert(x);
        let mut ny = match salto {
            Some(d) => y + d + h / 2.0,
            None if arriba => y - 2.0,
            None => y + h + 2.0,
        };
        let c = self.ed.cursor;
        let paso = (h / 3.0).max(2.0);
        // Entre bloques hay márgenes: si el punto cae ahí y devuelve la misma posición, seguir buscando.
        loop {
            if ny < 0.0 {
                return Some(0);
            }
            if ny >= self.alto_doc {
                return Some(self.ed.texto.len());
            }
            let pos = match self.golpe_doc(xd, ny) {
                Golpe::Texto { pos, .. } | Golpe::Casilla(pos) => pos,
            };
            if salto.is_some() || (arriba && pos < c) || (!arriba && pos > c) {
                return Some(pos);
            }
            ny += if arriba { -paso } else { paso };
        }
    }

    /// Inicio o fin de la línea que se ve (no de la línea del archivo, que puede estar partida).
    fn extremo_visual(&self, fin: bool) -> usize {
        let c = self.ed.cursor;
        let linea = if fin { self.ed.fin_linea(c) } else { self.ed.inicio_linea(c) };
        let Some(caja) = self.caja_de(c) else { return linea };
        let s = c - caja.inicio;
        for p in &caja.textos {
            let Some(d) = p.d_de_s(s) else { continue };
            if s < p.ini_s() || s > p.fin_s() {
                continue;
            }
            let cur = p.cursor_de(d);
            let runs: Vec<_> = p.buf.layout_runs().filter(|r| r.line_i == cur.line).collect();
            let n = runs.len();
            for (k, run) in runs.iter().enumerate() {
                let fin_run = run.glyphs.iter().map(|g| g.end).max().unwrap_or(0);
                if cur.index < fin_run || k + 1 == n {
                    let i = if fin {
                        if k + 1 == n {
                            p.lineas.get(cur.line + 1).map(|x| x - 1 - p.lineas[cur.line]).unwrap_or(p.fin_d() - p.lineas[cur.line])
                        } else {
                            let g = run.glyphs.last().unwrap();
                            if p.buf.lines[cur.line].text()[g.start..g.end].trim().is_empty() { g.start } else { g.end }
                        }
                    } else {
                        run.glyphs.first().map(|g| g.start).unwrap_or(0)
                    };
                    let d = p.lineas[cur.line] + i;
                    return caja.inicio + p.s_de_d(d);
                }
            }
        }
        linea
    }

    fn copiar(&mut self) {
        if let Some(t) = self.ed.texto_seleccionado() {
            portapapeles::poner_texto(self.hwnd, t);
        }
    }

    fn cortar(&mut self) {
        if self.lectura {
            return;
        }
        if let Some(r) = self.ed.seleccion() {
            portapapeles::poner_texto(self.hwnd, &self.ed.texto[r.clone()]);
            self.ed.reemplazar(r, "", false);
            self.tras_editar();
        }
    }

    fn pegar(&mut self) {
        if self.lectura || self.nota.is_none() {
            return;
        }
        if portapapeles::hay_texto() {
            if let Some(t) = portapapeles::texto(self.hwnd) {
                self.ed.escribir(&t);
                self.tras_editar();
            }
            return;
        }
        if self.ed.plano {
            return;
        }
        if let Some(png) = portapapeles::imagen_png(self.hwnd) {
            let dir = self.carpeta.join("imagenes");
            let _ = std::fs::create_dir_all(&dir);
            let base = format!("imagen-{}", marca_de_tiempo());
            let mut ruta = dir.join(format!("{base}.png"));
            let mut k = 2;
            while ruta.exists() {
                ruta = dir.join(format!("{base}-{k}.png"));
                k += 1;
            }
            match std::fs::write(&ruta, png) {
                Ok(()) => {
                    let nombre = ruta.file_name().unwrap().to_string_lossy().into_owned();
                    self.insertar_imagen(&format!("imagenes/{nombre}"));
                }
                Err(e) => self.pendientes.push(Orden::Aviso(format!("No se pudo guardar la imagen: {e}"))),
            }
        }
    }

    fn insertar_imagen(&mut self, rel: &str) {
        let c = self.ed.cursor;
        let ini = self.ed.inicio_linea(c);
        let antes = if c > ini { "\n" } else { "" };
        let rel = rel.replace(' ', "%20");
        self.ed.escribir(&format!("{antes}![]({rel})\n"));
        self.tras_editar();
    }

    fn soltar_archivos(&mut self, rutas: Vec<PathBuf>) {
        for r in rutas {
            if nota::es_md(&r) || doc::formato(&r).is_some() {
                self.abrir_nota(&r);
                return;
            }
            let ext = r.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            if matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp") && self.nota.is_some() && !self.lectura && !self.ed.plano {
                let rel = match r.strip_prefix(&self.carpeta) {
                    Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
                    Err(_) => {
                        let dir = self.carpeta.join("imagenes");
                        let _ = std::fs::create_dir_all(&dir);
                        let nombre = r.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "imagen.png".into());
                        let mut destino = dir.join(&nombre);
                        let mut k = 2;
                        while destino.exists() {
                            destino = dir.join(format!("{k}-{nombre}"));
                            k += 1;
                        }
                        if std::fs::copy(&r, &destino).is_err() {
                            continue;
                        }
                        format!("imagenes/{}", destino.file_name().unwrap().to_string_lossy())
                    }
                };
                self.insertar_imagen(&rel);
            }
        }
    }

    // ───────────── Funciones de la barra ─────────────

    fn alternar_fuente(&mut self) {
        self.fuente = !self.fuente;
        if self.fuente {
            self.lectura = false;
        }
        self.redisponer = true;
        self.seguir_caret = true;
        self.repintar();
    }

    fn alternar_lectura(&mut self) {
        if self.resaltar {
            // Del modo resaltar se pasa a lectura simple.
            self.resaltar = false;
            self.barra_res = None;
            self.busqueda.clear();
        } else {
            self.lectura = !self.lectura;
        }
        self.fuente = false;
        self.ed.ancla = None;
        self.redisponer = true;
        self.repintar();
    }

    // ───────────── Modo resaltar ─────────────

    fn alternar_resaltar(&mut self) {
        if self.nota.is_none() {
            return;
        }
        if self.foco == Foco::Nota {
            self.terminar_nota(false);
        }
        self.resaltar = !self.resaltar;
        self.lectura = self.resaltar;
        self.fuente = false;
        self.ed.ancla = None;
        self.barra_res = None;
        self.globo = None;
        self.busqueda.clear();
        self.filtro_color = None;
        self.scroll_lat = 0.0;
        if self.foco == Foco::Buscar {
            self.foco = Foco::Editor;
        }
        self.redisponer = true;
        self.repintar();
    }

    /// Al soltar el ratón: con texto elegido aparece la barrita; un clic sobre un resaltado lo elige entero.
    fn tras_seleccion_resaltar(&mut self) {
        self.bloques_al_dia();
        if let Some(sel) = self.ed.seleccion() {
            // Dentro de un resaltado (aunque llegue a sus marcas): es ese.
            let i = self.resaltes.iter().position(|r| r.todo.start <= sel.start && sel.end <= r.todo.end);
            self.barra_res = Some(BarraRes { existente: i });
        } else {
            let p = self.ed.cursor;
            match self.resaltes.iter().position(|r| r.interior.start <= p && p < r.todo.end) {
                Some(i) => {
                    let r = self.resaltes[i].interior.clone();
                    self.ed.seleccionar(r);
                    self.barra_res = Some(BarraRes { existente: Some(i) });
                }
                None => self.barra_res = None,
            }
        }
    }

    /// Teclas del modo resaltar: 1–5 color, N nota, Supr quitar, Ctrl+Z / Ctrl+Y.
    fn tecla_resaltar(&mut self, vk: u16, ctrl: bool, shift: bool) -> bool {
        match vk {
            0x31..=0x35 if !ctrl => {
                if self.barra_res.is_none() {
                    self.tras_seleccion_resaltar();
                }
                self.aplicar_color((vk - 0x31) as u8);
            }
            0x4E if !ctrl => {
                if self.barra_res.is_none() {
                    self.tras_seleccion_resaltar();
                }
                self.empezar_nota();
                self.tragar_char = self.foco == Foco::Nota;
            }
            VK_DELETE => {
                if self.barra_res.is_none() {
                    self.tras_seleccion_resaltar();
                }
                self.quitar_resalte();
            }
            0x5A | 0x59 if ctrl => {
                let hecho = if vk == 0x59 || shift { self.ed.rehacer() } else { self.ed.deshacer() };
                if hecho {
                    self.ed.ancla = None;
                    self.tras_cambio_resalte();
                }
            }
            _ => return false,
        }
        self.repintar();
        true
    }

    fn resalte_de_barra(&self) -> Option<Resalte> {
        self.barra_res?.existente.and_then(|i| self.resaltes.get(i)).cloned()
    }

    fn aplicar_color(&mut self, k: u8) {
        self.ultimo_color = k;
        self.bloques_al_dia();
        let cambio = match self.resalte_de_barra() {
            Some(r) => Some(resaltes::cambiar(&self.ed.texto, &r, k, &r.nota)),
            None => self.ed.seleccion().and_then(|sel| resaltes::resaltar(&self.ed.texto, &self.bloques, sel, k, "")),
        };
        self.aplicar_cambio(cambio);
    }

    fn quitar_resalte(&mut self) {
        self.bloques_al_dia();
        let cambio = self.resalte_de_barra().map(|r| resaltes::quitar(&self.ed.texto, &r));
        self.aplicar_cambio(cambio);
    }

    fn aplicar_cambio(&mut self, cambio: Option<(Range<usize>, String)>) {
        self.barra_res = None;
        if let Some((r, s)) = cambio {
            self.ed.reemplazar(r, &s, false);
            self.ed.ancla = None;
            self.tras_cambio_resalte();
        } else {
            self.repintar();
        }
    }

    /// Como `tras_editar`, pero sin mover la vista: el texto cambió solo en las marcas.
    fn tras_cambio_resalte(&mut self) {
        self.tras_editar();
        self.seguir_caret = false;
    }

    fn empezar_nota(&mut self) {
        if self.barra_res.is_none() {
            return;
        }
        self.entrada = self.resalte_de_barra().map(|r| r.nota).unwrap_or_default();
        self.entrada_todo = false;
        self.foco = Foco::Nota;
        self.repintar();
    }

    fn terminar_nota(&mut self, guardar: bool) {
        self.foco = Foco::Editor;
        let nota = std::mem::take(&mut self.entrada);
        if !guardar || self.barra_res.is_none() {
            self.repintar();
            return;
        }
        self.bloques_al_dia();
        let cambio = match self.resalte_de_barra() {
            Some(r) => Some(resaltes::cambiar(&self.ed.texto, &r, r.color, &nota)),
            None => self.ed.seleccion().and_then(|sel| resaltes::resaltar(&self.ed.texto, &self.bloques, sel, self.ultimo_color, &nota)),
        };
        self.aplicar_cambio(cambio);
    }

    fn ir_a_resalte(&mut self, i: usize) {
        if self.foco == Foco::Nota {
            self.terminar_nota(false);
        }
        self.bloques_al_dia();
        let Some(r) = self.resaltes.get(i).map(|r| r.interior.clone()) else { return };
        self.ir_a(r.start);
        self.ed.seleccionar(r);
        self.barra_res = Some(BarraRes { existente: Some(i) });
        self.repintar();
    }

    /// Los resaltados que deja ver el buscador y el filtro de color.
    fn resaltes_visibles(&self) -> Vec<usize> {
        let q = self.busqueda.trim().to_lowercase();
        self.resaltes
            .iter()
            .enumerate()
            .filter(|(_, r)| self.filtro_color.is_none_or(|c| c == r.color))
            .filter(|(_, r)| q.is_empty() || self.ed.texto[r.interior.clone()].to_lowercase().contains(&q) || r.nota.to_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect()
    }

    /// Dónde se ve en la ventana una posición del texto: (x, y de arriba, alto de la línea).
    fn en_pantalla(&self, g: &Geo, p: usize) -> Option<(f32, f32, f32)> {
        let c = self.caja_de(p)?;
        let (x, y, h) = c.caret(p, &self.m())?;
        Some((g.col_x + x, g.area.y + g.arriba - self.scroll + c.y + y, h))
    }

    /// La barrita sobre la selección: cinco colores, Nota y (si ya es un resaltado) Quitar. Si se está escribiendo
    /// la nota, en su lugar va la cajita de la nota.
    fn pintar_barra_res(&mut self, g: &Geo) {
        let Some(barra) = self.barra_res else { return };
        let rango = match barra.existente.and_then(|i| self.resaltes.get(i)) {
            Some(r) => r.interior.clone(),
            None => match self.ed.seleccion() {
                Some(r) => r,
                None => return,
            },
        };
        let (Some((x0, y0, _)), Some((_, y1, h1))) = (self.en_pantalla(g, rango.start), self.en_pantalla(g, rango.end)) else { return };
        let e = self.e;
        let t = self.tema.clone();
        let (w, h) = (self.w as f32, self.h as f32);
        let todo = Recorte::de(0.0, 0.0, w, h);
        let actual = self.resalte_de_barra();
        let escribiendo = self.foco == Foco::Nota;

        let alto = if escribiendo { (78.0 * e).round() } else { (40.0 * e).round() };
        let (d, paso) = ((20.0 * e).round(), (28.0 * e).round());
        let b_nota = self.le.etiqueta(if actual.as_ref().is_some_and(|r| !r.nota.is_empty()) { "Editar nota" } else { "Nota" }, (12.5 * e).round(), 500, Fam::Sans, 0.0);
        let b_quitar = self.le.etiqueta("Quitar", (12.5 * e).round(), 500, Fam::Sans, 0.0);
        let ancho_botones = 12.0 * e + 5.0 * paso + 10.0 * e + letras::ancho(&b_nota) + 34.0 * e + if actual.is_some() { letras::ancho(&b_quitar) + 24.0 * e } else { 0.0 } + 6.0 * e;
        let ancho = if escribiendo { (360.0 * e).min(g.area.w - 16.0 * e) } else { ancho_botones };
        let x = (x0 - 10.0 * e).clamp(g.area.x + 8.0 * e, (w - ancho - 8.0 * e).max(g.area.x + 8.0 * e)).round();
        let mut y = (y0 - alto - 8.0 * e).round();
        if y < g.area.y + 4.0 * e {
            y = (y1 + h1 + 8.0 * e).round();
        }
        pincel::sombra(&mut self.lienzo, x, y, ancho, alto, 10.0 * e, 6.0 * e, 14.0 * e, [0, 0, 0, if t.oscuro { 130 } else { 40 }]);
        pincel::rect(&mut self.lienzo, x, y, ancho, alto, 10.0 * e, t.superficie2);
        pincel::borde(&mut self.lienzo, x, y, ancho, alto, 10.0 * e, e.max(1.0), t.borde);

        if escribiendo {
            let b = self.le.etiqueta("Nota del resaltado", (11.5 * e).round(), 600, Fam::Sans, 0.0);
            self.le.pintar(&mut self.lienzo, &b, x + 12.0 * e, y + 8.0 * e, t.tenue, todo);
            let caja = R { x: x + 10.0 * e, y: y + 26.0 * e, w: ancho - 20.0 * e, h: (28.0 * e).round() };
            pincel::rect(&mut self.lienzo, caja.x, caja.y, caja.w, caja.h, 6.0 * e, t.fondo);
            pincel::borde(&mut self.lienzo, caja.x, caja.y, caja.w, caja.h, 6.0 * e, (1.5 * e).round(), t.acento);
            self.pintar_entrada(caja.x + 8.0 * e, caja.y, caja.w - 16.0 * e, caja.h, (13.0 * e).round(), 400);
            self.zonas.push((R { x, y, w: ancho, h: alto }, Zona::ResCaja));
            let b = self.le.etiqueta("Enter guarda · Esc cancela", (11.0 * e).round(), 400, Fam::Sans, 0.0);
            self.le.pintar(&mut self.lienzo, &b, x + 12.0 * e, caja.y + caja.h + 4.0 * e, t.tenue, todo);
            return;
        }

        // Colores.
        let cy = y + alto / 2.0;
        for k in 0..5u8 {
            let cx = x + 12.0 * e + k as f32 * paso + d / 2.0;
            let c = resaltes::COLORES[k as usize].2;
            let z = Zona::ResColor(k);
            if actual.as_ref().is_some_and(|r| r.color == k) {
                pincel::circulo(&mut self.lienzo, cx, cy, d / 2.0 + 3.0 * e, t.texto);
                pincel::circulo(&mut self.lienzo, cx, cy, d / 2.0 + 1.5 * e, t.superficie2);
            } else if self.sobre == Some(z) {
                pincel::circulo(&mut self.lienzo, cx, cy, d / 2.0 + 3.0 * e, t.borde);
                pincel::circulo(&mut self.lienzo, cx, cy, d / 2.0 + 1.5 * e, t.superficie2);
            }
            pincel::circulo(&mut self.lienzo, cx, cy, d / 2.0, [c[0], c[1], c[2], 255]);
            self.zonas.push((R { x: cx - paso / 2.0, y, w: paso, h: alto }, z));
        }
        let mut bx = x + 12.0 * e + 5.0 * paso + 4.0 * e;
        pincel::rect(&mut self.lienzo, bx, y + 9.0 * e, e.max(1.0), alto - 18.0 * e, 0.0, t.borde);
        bx += 6.0 * e;
        for (z, b, glifo) in [(Zona::ResNota, b_nota, '\u{E70F}'), (Zona::ResQuitar, b_quitar, '\u{E894}')] {
            if z == Zona::ResQuitar && actual.is_none() {
                continue;
            }
            let bw = letras::ancho(&b) + if z == Zona::ResNota { 34.0 } else { 24.0 } * e;
            let r = R { x: bx, y: y + 5.0 * e, w: bw, h: alto - 10.0 * e };
            if self.sobre == Some(z) {
                pincel::rect(&mut self.lienzo, r.x, r.y, r.w, r.h, 7.0 * e, t.superficie);
            }
            let mut tx = r.x + 10.0 * e;
            if z == Zona::ResNota {
                self.icono(glifo, R { x: r.x + 4.0 * e, y: r.y, w: 20.0 * e, h: r.h }, 12.0, t.suave);
                tx = r.x + 26.0 * e;
            }
            let color = if z == Zona::ResQuitar { t.error } else { t.texto };
            self.le.pintar(&mut self.lienzo, &b, tx, (r.y + (r.h - b.metrics().line_height) / 2.0).round(), color, todo);
            self.zonas.push((r, z));
            bx += bw + 2.0 * e;
        }
    }

    /// El globo con la nota de un resaltado, junto al ratón.
    fn pintar_globo(&mut self) {
        let Some((i, mx, my)) = self.globo else { return };
        let Some(nota) = self.resaltes.get(i).map(|r| r.nota.clone()) else { return };
        let e = self.e;
        let t = self.tema.clone();
        let (w, h) = (self.w as f32, self.h as f32);
        let tam = (12.5 * e).round();
        let lineas = self.envolver(&nota, tam, 400, 260.0 * e);
        let bufs: Vec<_> = lineas.iter().map(|l| self.le.etiqueta(l, tam, 400, Fam::Sans, 0.0)).collect();
        let lh = bufs.first().map(|b| b.metrics().line_height).unwrap_or(tam * 1.3);
        let bw = bufs.iter().map(|b| letras::ancho(b)).fold(0.0, f32::max) + 24.0 * e;
        let bh = lh * bufs.len() as f32 + 18.0 * e;
        let x = (mx + 12.0 * e).min(w - bw - 6.0 * e).max(6.0 * e);
        let mut y = my + 20.0 * e;
        if y + bh > h - 6.0 * e {
            y = my - bh - 10.0 * e;
        }
        let c = resaltes::COLORES[(self.resaltes[i].color as usize).min(4)].2;
        pincel::sombra(&mut self.lienzo, x, y, bw, bh, 8.0 * e, 4.0 * e, 10.0 * e, [0, 0, 0, if t.oscuro { 120 } else { 35 }]);
        pincel::rect(&mut self.lienzo, x, y, bw, bh, 8.0 * e, t.superficie2);
        pincel::borde(&mut self.lienzo, x, y, bw, bh, 8.0 * e, e.max(1.0), t.borde);
        pincel::rect(&mut self.lienzo, x + 6.0 * e, y + 8.0 * e, (3.0 * e).round(), bh - 16.0 * e, 1.5 * e, [c[0], c[1], c[2], 255]);
        let todo = Recorte::de(0.0, 0.0, w, h);
        for (k, b) in bufs.iter().enumerate() {
            self.le.pintar(&mut self.lienzo, b, x + 16.0 * e, y + 9.0 * e + k as f32 * lh, t.texto, todo);
        }
    }

    /// Parte un texto en líneas que quepan en `max` (respeta los saltos de la nota).
    fn envolver(&mut self, texto: &str, tam: f32, peso: u16, max: f32) -> Vec<String> {
        let mut lineas = vec![];
        for parrafo in texto.split('\n') {
            let mut actual = String::new();
            for palabra in parrafo.split(' ') {
                let prueba = if actual.is_empty() { palabra.to_string() } else { format!("{actual} {palabra}") };
                if !actual.is_empty() && letras::ancho(&self.le.etiqueta(&prueba, tam, peso, Fam::Sans, 0.0)) > max {
                    lineas.push(std::mem::replace(&mut actual, palabra.to_string()));
                } else {
                    actual = prueba;
                }
            }
            lineas.push(actual);
        }
        lineas
    }

    /// El panel de resaltados (en lugar de la lista de notas): filtro de color y una fila por resaltado.
    fn pintar_lista_resaltes(&mut self, g: &Geo, y0: f32) {
        let e = self.e;
        let t = self.tema.clone();
        let (w, h) = (self.w as f32, self.h as f32);
        let lw = g.lat;
        // Filtro por color.
        let d = (16.0 * e).round();
        let paso = (26.0 * e).round();
        let cy = y0 + d / 2.0;
        for k in 0..5u8 {
            let cx = 20.0 * e + k as f32 * paso;
            let c = resaltes::COLORES[k as usize].2;
            let z = Zona::FiltroRes(k);
            if self.filtro_color == Some(k) {
                pincel::circulo(&mut self.lienzo, cx, cy, d / 2.0 + 3.0 * e, t.texto);
                pincel::circulo(&mut self.lienzo, cx, cy, d / 2.0 + 1.5 * e, t.lateral);
            } else if self.sobre == Some(z) {
                pincel::circulo(&mut self.lienzo, cx, cy, d / 2.0 + 3.0 * e, t.borde);
                pincel::circulo(&mut self.lienzo, cx, cy, d / 2.0 + 1.5 * e, t.lateral);
            }
            pincel::circulo(&mut self.lienzo, cx, cy, d / 2.0, [c[0], c[1], c[2], 255]);
            self.zonas.push((R { x: cx - paso / 2.0, y: y0 - 4.0 * e, w: paso, h: d + 8.0 * e }, z));
        }
        let vis = self.resaltes_visibles();
        let cuenta = self.le.etiqueta(&format!("{}", vis.len()), (12.0 * e).round(), 400, Fam::Sans, 0.0);
        self.le.pintar(&mut self.lienzo, &cuenta, lw - letras::ancho(&cuenta) - 16.0 * e, (cy - cuenta.metrics().line_height / 2.0).round(), t.tenue, Recorte::de(0.0, 0.0, w, h));

        let ly0 = y0 + d + 12.0 * e;
        let fila = (60.0 * e).round();
        let max_scroll = (vis.len() as f32 * fila - (h - ly0)).max(0.0);
        self.scroll_lat = self.scroll_lat.clamp(0.0, max_scroll);
        let rec = Recorte::de(0.0, ly0, lw, h - ly0);
        if vis.is_empty() {
            let (a, b) = if self.resaltes.is_empty() { ("Todavía no hay resaltados", "Selecciona texto y elige un color.") } else { ("Nada coincide", "") };
            for (k, (txt, c)) in [(a, t.suave), (b, t.tenue)].into_iter().enumerate() {
                let bb = self.le.etiqueta(txt, (12.5 * e).round(), 400, Fam::Sans, lw - 24.0 * e);
                let bw = letras::ancho(&bb);
                self.le.pintar(&mut self.lienzo, &bb, ((lw - bw) / 2.0).round(), ly0 + 20.0 * e + k as f32 * 20.0 * e, c, rec);
            }
        }
        let elegido = self.resalte_de_barra().map(|r| r.interior.start);
        for (k, &i) in vis.iter().enumerate() {
            let y = ly0 + k as f32 * fila - self.scroll_lat;
            if y + fila < ly0 {
                continue;
            }
            if y > h {
                break;
            }
            let r = self.resaltes[i].clone();
            let caja = R { x: 8.0 * e, y, w: lw - 16.0 * e, h: fila - 4.0 * e };
            let z = Zona::ItemRes(i);
            let fondo = if elegido == Some(r.interior.start) { t.superficie2 } else if self.sobre == Some(z) { t.superficie } else { [0, 0, 0, 0] };
            if fondo[3] > 0 {
                pincel::rect(&mut self.lienzo, caja.x, caja.y, caja.w, caja.h, 8.0 * e, fondo);
            }
            let c = resaltes::COLORES[(r.color as usize).min(4)].2;
            pincel::rect(&mut self.lienzo, caja.x + 6.0 * e, caja.y + 9.0 * e, (3.0 * e).round(), caja.h - 18.0 * e, 1.5 * e, [c[0], c[1], c[2], 255]);
            let px = caja.x + 18.0 * e;
            let ancho_t = caja.w - 28.0 * e;
            let limpio: String = self.ed.texto[r.interior.clone()].replace('\n', " ").replace(['*', '`', '_', '[', ']'], "");
            let b = self.le.etiqueta(limpio.trim(), (13.0 * e).round(), 500, Fam::Sans, ancho_t);
            self.le.pintar(&mut self.lienzo, &b, px, caja.y + 9.0 * e, t.texto, rec);
            let (nota, cn) = if r.nota.is_empty() { ("Sin nota".to_string(), t.tenue) } else { (r.nota.replace('\n', " "), t.suave) };
            let bn = self.le.etiqueta(&nota, (12.0 * e).round(), 400, Fam::Sans, ancho_t);
            self.le.pintar(&mut self.lienzo, &bn, px, caja.y + 31.0 * e, cn, rec);
            let rz = R { x: caja.x, y: caja.y.max(ly0), w: caja.w, h: (caja.y + caja.h - caja.y.max(ly0)).max(0.0) };
            self.zonas.push((rz, z));
        }
    }

    fn titulos(&self) -> Vec<(u8, String, usize)> {
        self.bloques
            .iter()
            .filter_map(|b| if let Tipo::Titulo(n) = b.tipo { Some((n, doc::interior(&self.ed.texto, b).texto.replace(['*', '`', '_'], ""), b.rango.start)) } else { None })
            .collect()
    }

    fn menu_mas(&mut self) {
        self.menu_mas = !self.menu_mas;
        self.repintar();
    }

    /// (ícono, nombre, atajo, encendido) de un botón que quedó en el menú «⋯».
    fn opcion_mas(&self, z: Zona) -> (char, &'static str, &'static str, bool) {
        match z {
            Zona::Ajustes => ('\u{E713}', "Ajustes", "Ctrl+,", false),
            Zona::Abrir => ('\u{E838}', "Abrir otra nota", "Ctrl+O", false),
            Zona::Separar => ('\u{EDE1}', "Esconder en el borde", "Ctrl+H", false),
            Zona::Fijar if self.fijada => ('\u{E841}', "Dejar de fijar encima", "", true),
            Zona::Fijar => ('\u{E718}', "Fijar encima de las demás", "", false),
            Zona::Resaltar if self.resaltar => ('\u{E7E6}', "Dejar de resaltar", "Ctrl+R", true),
            Zona::Resaltar => ('\u{E7E6}', "Resaltar y anotar", "Ctrl+R", false),
            Zona::Lectura if self.lectura && !self.resaltar => ('\u{E72E}', "Volver a editar", "Ctrl+E", true),
            Zona::Lectura => ('\u{E785}', "Modo lectura", "Ctrl+E", false),
            _ => ('\u{E8FD}', "Ir a un título", "Ctrl+Mayús+O", false),
        }
    }

    /// El menú «⋯», dibujado como el resto de la app, bajo su botón.
    fn pintar_menu_mas(&mut self) {
        if !self.menu_mas || self.en_mas.is_empty() {
            return;
        }
        let Some(boton) = self.zonas.iter().find(|(_, z)| *z == Zona::Mas).map(|(r, _)| *r) else {
            self.menu_mas = false;
            return;
        };
        let e = self.e;
        let t = self.tema.clone();
        let (w, h) = (self.w as f32, self.h as f32);
        let todo = Recorte::de(0.0, 0.0, w, h);
        let tam = (13.0 * e).round();
        let opciones: Vec<_> = self.en_mas.iter().map(|&z| self.opcion_mas(z)).collect();
        let mut ancho_txt: f32 = 0.0;
        for (_, nombre, atajo, _) in &opciones {
            let a = letras::ancho(&self.le.etiqueta(nombre, tam, 400, Fam::Sans, 0.0));
            let b = if atajo.is_empty() { 0.0 } else { letras::ancho(&self.le.etiqueta(atajo, (12.0 * e).round(), 400, Fam::Sans, 0.0)) + 24.0 * e };
            ancho_txt = ancho_txt.max(a + b);
        }
        let fila = (34.0 * e).round();
        let pad = (6.0 * e).round();
        let mw = (ancho_txt + 58.0 * e).max(200.0 * e).round();
        let mh = fila * opciones.len() as f32 + 2.0 * pad;
        let x = (boton.x + boton.w - mw).clamp(6.0 * e, (w - mw - 6.0 * e).max(6.0 * e)).round();
        let y = (boton.y + boton.h + 4.0 * e).round();
        pincel::sombra(&mut self.lienzo, x, y, mw, mh, 10.0 * e, 6.0 * e, 16.0 * e, [0, 0, 0, if t.oscuro { 140 } else { 45 }]);
        pincel::rect(&mut self.lienzo, x, y, mw, mh, 10.0 * e, t.superficie2);
        pincel::borde(&mut self.lienzo, x, y, mw, mh, 10.0 * e, e.max(1.0), t.borde);
        // Fondo que tapa los clics de lo de abajo.
        self.zonas.push((R { x, y, w: mw, h: mh }, Zona::Mas));
        for (k, (glifo, nombre, atajo, encendido)) in opciones.into_iter().enumerate() {
            let r = R { x: x + pad, y: y + pad + k as f32 * fila, w: mw - 2.0 * pad, h: fila };
            let z = Zona::OpcionMas(k as u8);
            if self.sobre == Some(z) {
                pincel::rect(&mut self.lienzo, r.x, r.y, r.w, r.h, 6.0 * e, t.superficie);
            }
            let color_i = if encendido { t.acento } else { t.suave };
            self.icono(glifo, R { x: r.x + 4.0 * e, y: r.y, w: 28.0 * e, h: r.h }, 13.0, color_i);
            let b = self.le.etiqueta(nombre, tam, 400, Fam::Sans, 0.0);
            self.le.pintar(&mut self.lienzo, &b, r.x + 38.0 * e, (r.y + (r.h - b.metrics().line_height) / 2.0).round(), t.texto, todo);
            if !atajo.is_empty() {
                let ba = self.le.etiqueta(atajo, (12.0 * e).round(), 400, Fam::Sans, 0.0);
                let aw = letras::ancho(&ba);
                self.le.pintar(&mut self.lienzo, &ba, r.x + r.w - aw - 10.0 * e, (r.y + (r.h - ba.metrics().line_height) / 2.0).round(), t.tenue, todo);
            }
            self.zonas.push((r, z));
        }
    }

    fn menu_esquema(&mut self) {
        self.asegurar_disposicion();
        let titulos = self.titulos();
        let minimo = titulos.iter().map(|t| t.0).min().unwrap_or(1);
        let mut opciones: Vec<(u32, String, bool)> =
            titulos.iter().enumerate().map(|(i, (n, t, _))| (100 + i as u32, format!("{}{}", "      ".repeat((n - minimo) as usize), t), true)).collect();
        if opciones.is_empty() {
            opciones.push((1, "Esta nota no tiene títulos".into(), false));
        }
        let (x, y) = match self.zonas.iter().find(|(_, z)| *z == Zona::Esquema) {
            Some((r, _)) => (r.x, r.y + r.h),
            None => (self.w as f32 / 2.0, BARRA * self.e),
        };
        let mut pt = POINT { x: x as i32, y: y as i32 };
        unsafe { ClientToScreen(self.hwnd, &mut pt) };
        self.pendientes.push(Orden::Menu { tipo: Menu::Esquema, opciones, x: pt.x, y: pt.y });
    }

    fn abrir_ajustes(&mut self) {
        if self.ajustes {
            return self.cerrar_ajustes();
        }
        if self.foco == Foco::Renombrar {
            self.terminar_renombrar(true);
        }
        self.foco = Foco::Editor;
        self.ajustes = true;
        self.scroll_aj = 0.0;
        self.vistas_aj = None;
        self.repintar();
    }

    fn cerrar_ajustes(&mut self) {
        self.ajustes = false;
        self.vistas_aj = None;
        self.redisponer = true;
        self.repintar();
    }

    /// La pantalla de ajustes: apariencia arriba y, debajo, las etiquetas del separador con una vista previa
    /// de cada estilo dibujada de verdad.
    fn pintar_ajustes(&mut self, g: &Geo) {
        let e = self.e;
        let t = self.tema.clone();
        let (w, h) = (self.w as f32, self.h as f32);
        let prefs = nota::preferencias();
        // En una ventana ancha, dos columnas: apariencia a la izquierda y etiquetas a la derecha.
        let dos = g.area.w >= 1180.0 * e;
        let hueco_col = (56.0 * e).round();
        let col_w = if dos {
            ((g.area.w - 2.0 * 48.0 * e - hueco_col) / 2.0).min(600.0 * e).round()
        } else {
            (g.area.w - 2.0 * (if g.area.w > 640.0 * e { 48.0 } else { 24.0 }) * e).min(600.0 * e).max(200.0 * e).round()
        };
        let total = if dos { 2.0 * col_w + hueco_col } else { col_w };
        let mut x0 = (g.area.x + (g.area.w - total) / 2.0).round();
        let rec = Recorte::de(g.area.x, g.area.y, g.area.w, g.area.h);
        let mut y = g.area.y + (18.0 * e).round() - self.scroll_aj;
        let y_ini = y;

        // Pequeñas piezas de texto.
        let seccion = |s: &mut Self, x0: f32, y: &mut f32, txt: &str| {
            let b = s.le.etiqueta(txt, (11.5 * e).round(), 650, Fam::Sans, 0.0);
            s.le.pintar(&mut s.lienzo, &b, x0, *y, t.tenue, rec);
            *y += b.metrics().line_height + (10.0 * e).round();
        };
        let rotulo = |s: &mut Self, x0: f32, y: &mut f32, txt: &str, ayuda: &str| {
            let b = s.le.etiqueta(txt, (13.5 * e).round(), 600, Fam::Sans, col_w);
            s.le.pintar(&mut s.lienzo, &b, x0, *y, t.texto, rec);
            *y += b.metrics().line_height;
            if !ayuda.is_empty() {
                let b = s.le.etiqueta(ayuda, (12.0 * e).round(), 400, Fam::Sans, col_w);
                s.le.pintar(&mut s.lienzo, &b, x0, *y, t.tenue, rec);
                *y += b.metrics().line_height;
            }
            *y += (8.0 * e).round();
        };

        // ── Apariencia ──
        seccion(self, x0, &mut y, "APARIENCIA");
        rotulo(self, x0, &mut y, "Tema", "");
        let temas: Vec<(Zona, String, bool)> = ["Como Windows", "Claro", "Oscuro"].iter().enumerate().map(|(k, n)| (Zona::AjTema(k as u8), n.to_string(), true)).collect();
        y = self.segmentos(x0, y, col_w, &temas, prefs.tema.min(2) as usize, rec) + (20.0 * e).round();

        rotulo(self, x0, &mut y, "Tamaño del texto", "También con Ctrl + rueda del ratón.");
        let tz = vec![(Zona::AjZoom(-1), "−".to_string(), self.zoom > 0.71), (Zona::AjZoom(0), format!("{} %", (self.zoom * 100.0).round()), true), (Zona::AjZoom(1), "+".to_string(), self.zoom < 1.79)];
        y = self.segmentos(x0, y, (220.0 * e).min(col_w), &tz, usize::MAX, rec) + (20.0 * e).round();

        rotulo(self, x0, &mut y, "Ancho del texto", "Cómodo es lo mejor para leer; los otros aprovechan las ventanas grandes.");
        let ta: Vec<(Zona, String, bool)> = ["Cómodo", "Amplio", "Toda la ventana"].iter().enumerate().map(|(k, n)| (Zona::AjAncho(k as u8), n.to_string(), true)).collect();
        y = self.segmentos(x0, y, col_w, &ta, self.ancho.min(2) as usize, rec) + (20.0 * e).round();

        // Interruptor de la lista lateral.
        let fila = R { x: x0, y, w: col_w, h: (40.0 * e).round() };
        let sobre = self.sobre == Some(Zona::AjLateral);
        pincel::rect(&mut self.lienzo, fila.x, fila.y, fila.w, fila.h, 10.0 * e, if sobre { t.superficie2 } else { t.superficie });
        let b = self.le.etiqueta("Lista de notas a un lado", (13.0 * e).round(), 500, Fam::Sans, col_w - 80.0 * e);
        self.le.pintar(&mut self.lienzo, &b, fila.x + 14.0 * e, (fila.y + (fila.h - b.metrics().line_height) / 2.0).round(), t.texto, rec);
        let (iw, ih) = ((36.0 * e).round(), (20.0 * e).round());
        let (ix, iy) = (fila.x + fila.w - iw - 14.0 * e, (fila.y + (fila.h - ih) / 2.0).round());
        pincel::rect(&mut self.lienzo, ix, iy, iw, ih, ih / 2.0, if self.lateral { t.acento } else { t.borde });
        let cx = if self.lateral { ix + iw - ih / 2.0 } else { ix + ih / 2.0 };
        pincel::circulo(&mut self.lienzo, cx, iy + ih / 2.0, ih / 2.0 - 3.0 * e, [255, 255, 255, 255]);
        self.zonas.push((fila, Zona::AjLateral));
        y += fila.h + (30.0 * e).round();

        // ── Etiquetas ──
        let y_izq = y;
        if dos {
            x0 += col_w + hueco_col;
            y = y_ini;
        }
        seccion(self, x0, &mut y, "ETIQUETAS AL ESCONDER (CTRL + H)");
        rotulo(self, x0, &mut y, "Estilo", "Se usa la próxima vez que escondas una nota.");
        let vistas = self.vistas_ajustes(prefs.estilo.min(2));
        let hueco = (10.0 * e).round();
        let cw = ((col_w - 2.0 * hueco) / 3.0).floor();
        let ch = (96.0 * e).round();
        let nombres = ["Píldora", "Cristal", "Línea que se abre"];
        for k in 0..3usize {
            let r = R { x: x0 + k as f32 * (cw + hueco), y, w: cw, h: ch + (30.0 * e).round() };
            let elegido = prefs.estilo.min(2) as usize == k;
            let sobre = self.sobre == Some(Zona::AjEstilo(k as u8));
            pincel::rect(&mut self.lienzo, r.x, r.y, r.w, r.h, 12.0 * e, if sobre { t.superficie2 } else { t.superficie });
            // El borde derecho de la tarjeta hace de borde de la pantalla.
            let (px, py, pw, ph) = (r.x + 6.0 * e, r.y + 6.0 * e, r.w - 6.0 * e, ch - 6.0 * e);
            if let Some(img) = vistas.estilos.get(k) {
                let k_esc = (pw / img.width() as f32).min(ph / img.height() as f32).min(1.0);
                let (iw, ih) = (img.width() as f32 * k_esc, img.height() as f32 * k_esc);
                pincel::imagen(&mut self.lienzo, img, (px + pw - iw).round(), (py + (ph - ih) / 2.0).round(), iw, ih, 0.0);
            }
            let b = self.le.etiqueta(nombres[k], (12.5 * e).round(), if elegido { 600 } else { 400 }, Fam::Sans, r.w - 16.0 * e);
            let bw = letras::ancho(&b);
            self.le.pintar(&mut self.lienzo, &b, (r.x + (r.w - bw) / 2.0).round(), r.y + ch + 4.0 * e, if elegido { t.texto } else { t.suave }, rec);
            if elegido {
                pincel::borde(&mut self.lienzo, r.x, r.y, r.w, r.h, 12.0 * e, (2.0 * e).round(), t.acento);
            } else {
                pincel::borde(&mut self.lienzo, r.x, r.y, r.w, r.h, 12.0 * e, e.max(1.0), t.borde);
            }
            self.zonas.push((r, Zona::AjEstilo(k as u8)));
        }
        y += ch + (30.0 * e).round() + (24.0 * e).round();

        let linea = prefs.estilo == 2;
        rotulo(self, x0, &mut y, "Cuánto se ve sin el ratón encima", if linea { "Con la línea que se abre: la rayita, o la tarjeta siempre abierta." } else { "Al pasar el ratón sale entera." });
        // Cuatro tarjetas: el borde derecho es el de la pantalla y se ve lo que asoma en cada nivel.
        let hueco = (10.0 * e).round();
        let cw = ((col_w - 3.0 * hueco) / 4.0).floor();
        let ch = (76.0 * e).round();
        for (k, nombre) in ["Discreto", "Medio", "Amplio", "Completo"].iter().enumerate() {
            let activo = !(linea && (1..=2).contains(&k));
            let r = R { x: x0 + k as f32 * (cw + hueco), y, w: cw, h: ch + (28.0 * e).round() };
            let elegido = prefs.asomo.min(3) as usize == k;
            let sobre = activo && self.sobre == Some(Zona::AjAsomo(k as u8));
            pincel::rect(&mut self.lienzo, r.x, r.y, r.w, r.h, 12.0 * e, if sobre { t.superficie2 } else { t.superficie });
            if let Some(img) = vistas.niveles.get(k).filter(|_| activo) {
                let (pw, ph) = (r.w - 6.0 * e, ch - 8.0 * e);
                // La misma escala en las cuatro (la de la etiqueta entera), para comparar de verdad.
                let ref_ = vistas.niveles.iter().max_by_key(|p| p.width()).unwrap_or(img);
                let k_esc = (pw / ref_.width() as f32).min(ph / ref_.height() as f32).min(1.0);
                let (iw, ih) = (img.width() as f32 * k_esc, img.height() as f32 * k_esc);
                pincel::imagen(&mut self.lienzo, img, (r.x + r.w - iw).round(), (r.y + 4.0 * e + (ph - ih) / 2.0).round(), iw, ih, 0.0);
            }
            let color = if !activo { t.borde } else if elegido { t.texto } else { t.suave };
            let b = self.le.etiqueta(nombre, (12.5 * e).round(), if elegido { 600 } else { 400 }, Fam::Sans, r.w - 12.0 * e);
            let bw = letras::ancho(&b);
            self.le.pintar(&mut self.lienzo, &b, (r.x + (r.w - bw) / 2.0).round(), r.y + ch + 3.0 * e, color, rec);
            if elegido {
                pincel::borde(&mut self.lienzo, r.x, r.y, r.w, r.h, 12.0 * e, (2.0 * e).round(), t.acento);
            } else {
                pincel::borde(&mut self.lienzo, r.x, r.y, r.w, r.h, 12.0 * e, e.max(1.0), t.borde);
            }
            if activo {
                self.zonas.push((r, Zona::AjAsomo(k as u8)));
            }
        }
        y += ch + (28.0 * e).round() + (24.0 * e).round();

        if self.nota.is_some() {
            rotulo(self, x0, &mut y, "Color de la etiqueta de esta nota", "Cada nota guarda el suyo (también con clic derecho en la etiqueta).");
            let actual = self.color_etiqueta() as usize;
            let d = (30.0 * e).round();
            let paso = d + (10.0 * e).round();
            for (k, (nombre, c)) in crate::tema::COLORES_ETIQUETA.iter().enumerate() {
                let c = if k == 0 { t.acento } else { *c };
                let r = R { x: x0 + k as f32 * paso, y, w: d, h: d };
                let (cx, cy) = (r.x + d / 2.0, r.y + d / 2.0);
                if actual == k {
                    pincel::circulo(&mut self.lienzo, cx, cy, d / 2.0 + 3.0 * e, t.texto);
                    pincel::circulo(&mut self.lienzo, cx, cy, d / 2.0 + 1.0 * e, t.fondo);
                } else if self.sobre == Some(Zona::AjColor(k as u8)) {
                    pincel::circulo(&mut self.lienzo, cx, cy, d / 2.0 + 3.0 * e, t.borde);
                    pincel::circulo(&mut self.lienzo, cx, cy, d / 2.0 + 1.0 * e, t.fondo);
                }
                pincel::circulo(&mut self.lienzo, cx, cy, d / 2.0 - 1.0 * e, c);
                let _ = nombre;
                self.zonas.push((r, Zona::AjColor(k as u8)));
            }
            y += d + (28.0 * e).round();
        }

        // Pie.
        y = y.max(y_izq);
        x0 = (g.area.x + (g.area.w - total) / 2.0).round();
        let b = self.le.etiqueta(&format!("Folio {} · Esc para volver a la nota", env!("CARGO_PKG_VERSION")), (11.5 * e).round(), 400, Fam::Sans, col_w);
        self.le.pintar(&mut self.lienzo, &b, x0, y, t.tenue, rec);
        y += b.metrics().line_height + (24.0 * e).round();

        self.alto_aj = y - y_ini + (18.0 * e).round();
        let max = (self.alto_aj - g.area.h).max(0.0);
        if self.scroll_aj > max {
            self.scroll_aj = max;
        }
        let _ = (w, h);
    }

    /// Control de opciones en fila (como pestañas). `actual` = usize::MAX si ninguna va marcada.
    /// Devuelve dónde termina.
    fn segmentos(&mut self, x: f32, y: f32, ancho: f32, opciones: &[(Zona, String, bool)], actual: usize, rec: Recorte) -> f32 {
        let e = self.e;
        let t = self.tema.clone();
        let alto = (34.0 * e).round();
        let pad = (3.0 * e).round();
        pincel::rect(&mut self.lienzo, x, y, ancho, alto, 10.0 * e, t.superficie);
        let n = opciones.len().max(1) as f32;
        let cw = (ancho - 2.0 * pad) / n;
        for (k, (z, txt, activo)) in opciones.iter().enumerate() {
            let r = R { x: (x + pad + k as f32 * cw).round(), y: y + pad, w: cw.round(), h: alto - 2.0 * pad };
            let elegido = k == actual;
            if elegido {
                pincel::rect(&mut self.lienzo, r.x, r.y, r.w, r.h, 8.0 * e, t.superficie2);
                pincel::borde(&mut self.lienzo, r.x, r.y, r.w, r.h, 8.0 * e, e.max(1.0), t.borde);
            } else if *activo && self.sobre == Some(*z) {
                pincel::rect(&mut self.lienzo, r.x, r.y, r.w, r.h, 8.0 * e, con_alfa(t.superficie2, 160));
            }
            let color = if !activo { t.borde } else if elegido { t.texto } else { t.suave };
            let b = self.le.etiqueta(txt, (12.5 * e).round(), if elegido { 600 } else { 400 }, Fam::Sans, r.w - 8.0 * e);
            let bw = letras::ancho(&b);
            self.le.pintar(&mut self.lienzo, &b, (r.x + (r.w - bw) / 2.0).round(), (r.y + (r.h - b.metrics().line_height) / 2.0).round(), color, rec);
            if *activo {
                self.zonas.push((r, *z));
            }
        }
        y + alto
    }

    /// Las vistas previas de los ajustes, con el nombre y el color de esta nota: los tres estilos enteros y,
    /// del estilo elegido, lo que asoma en cada nivel. Se rehacen solo si cambia algo.
    fn vistas_ajustes(&mut self, estilo: u8) -> Vistas {
        let clave = taller::clave((self.color_etiqueta(), self.tema.oscuro, self.e.to_bits(), self.titulo(), self.palabras, estilo));
        if let Some((k, v)) = &self.vistas_aj {
            if *k == clave {
                return v.clone();
            }
        }
        let estilos = vec![self.pestana_pildora(3).imagen, self.pestana_cristal(3).imagen, self.pestana_linea(3).imagen];
        let niveles = (0..4)
            .map(|n| {
                let p = match estilo {
                    1 => self.pestana_cristal(n),
                    2 => self.pestana_linea(n),
                    _ => self.pestana_pildora(n),
                };
                // Lo que se ve escondida: el dibujo de reposo o el trozo izquierdo de la pestaña.
                p.reposo.unwrap_or_else(|| {
                    let ancho = (p.asomo.round() as u32).clamp(1, p.imagen.width().max(1));
                    let mut q = Pixmap::new(ancho, p.imagen.height()).unwrap();
                    q.draw_pixmap(0, 0, p.imagen.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), None);
                    q
                })
            })
            .collect();
        let v = Vistas { estilos, niveles };
        self.vistas_aj = Some((clave, v.clone()));
        v
    }

    fn ir_a(&mut self, pos: usize) {
        self.asegurar_disposicion();
        if let Some(c) = self.caja_de(pos) {
            self.scroll_meta = (c.y - 8.0 * self.e).clamp(0.0, self.max_scroll());
            unsafe { SetTimer(self.hwnd, T_ANIM, 16, None) };
        }
        if !self.lectura {
            self.ed.mover(pos, false);
            self.redisponer = true;
        }
    }

    fn abrir_enlace(&mut self, url: &str) {
        let url = url.trim();
        if let Some(ancla) = url.strip_prefix('#') {
            let objetivo = ancla.to_lowercase();
            if let Some((_, _, pos)) = self.titulos().into_iter().find(|(_, t, _)| slug(t) == objetivo) {
                self.ir_a(pos);
            }
            return;
        }
        if url.contains("://") || url.starts_with("mailto:") {
            self.pendientes.push(Orden::Abrir(url.to_string()));
            return;
        }
        let sin_ancla = url.split('#').next().unwrap_or(url).replace("%20", " ");
        let p = self.carpeta.join(sin_ancla.replace('/', "\\"));
        if nota::es_md(&p) && p.is_file() {
            self.abrir_nota(&p);
        } else if p.exists() {
            self.pendientes.push(Orden::Abrir(p.to_string_lossy().into_owned()));
        }
    }

    /// Modo separador: la ventana se esconde y queda una pestaña en el borde de la pantalla.
    fn esconder(&mut self) {
        if self.nota.is_none() {
            return;
        }
        self.guardar();
        self.oculta = true;
        let pestana = self.dibujar_pestana();
        self.cajas.clear();
        self.claves.clear();
        self.recursos.clear();
        self.recursos.shrink_to_fit();
        self.formulas.vaciar();
        self.le.aligerar();
        self.lienzo = Pixmap::new(1, 1).unwrap();
        self.redisponer = true;
        let color = self.color_etiqueta();
        self.pendientes.push(Orden::Esconder { pestana, color });
    }

    fn restaurar(&mut self) {
        if !self.oculta {
            return;
        }
        self.oculta = false;
        if !self.separador.is_null() {
            unsafe { DestroyWindow(self.separador) };
            self.separador = std::ptr::null_mut();
        }
        let (w, h) = (self.w, self.h);
        self.w = 0;
        self.redimensionar(w, h);
        self.pendientes.push(Orden::Restaurar);
    }

    fn color_etiqueta(&self) -> u8 {
        let k = self.nota.as_ref().map(|n| nota::color_etiqueta(&n.ruta)).unwrap_or(0);
        if (k as usize) < crate::tema::COLORES_ETIQUETA.len() { k } else { 0 }
    }

    /// Guarda el color de la etiqueta de esta nota y, si está escondida, repinta la pestaña.
    fn poner_color_etiqueta(&mut self, k: u8) {
        let Some(ruta) = self.nota.as_ref().map(|n| n.ruta.clone()) else { return };
        if k as usize >= crate::tema::COLORES_ETIQUETA.len() {
            return;
        }
        nota::guardar_color_etiqueta(&ruta, k);
        if self.oculta && !self.separador.is_null() {
            let p = self.dibujar_pestana();
            separador::cambiar_imagen(self.separador, &p, k);
        }
    }

    /// La pestaña del separador en el estilo elegido en Ajustes (se dibuja una vez; el separador solo la
    /// desliza). Los márgenes transparentes son para la sombra o el resplandor.
    fn dibujar_pestana(&mut self) -> separador::Pestana {
        let prefs = nota::preferencias();
        let nivel = prefs.asomo.min(3) as usize;
        match prefs.estilo {
            1 => self.pestana_cristal(nivel),
            2 => self.pestana_linea(nivel),
            _ => self.pestana_pildora(nivel),
        }
    }

    fn color_pestana(&self) -> Rgba {
        match self.color_etiqueta() {
            0 => self.tema.acento,
            k => crate::tema::COLORES_ETIQUETA[k as usize].1,
        }
    }

    /// «214 palabras · 15:06»
    fn subtitulo_pestana(&self) -> String {
        let fecha = self.nota.as_ref().and_then(|n| n.fecha).and_then(|f| f.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| fecha_corta(d.as_millis() as u64, &ahora_local()));
        match fecha.filter(|f| !f.is_empty()) {
            Some(f) => format!("{} palabras · {f}", self.palabras),
            None => format!("{} palabras", self.palabras),
        }
    }

    /// Nombre (negrita) y debajo el subtítulo, centrados en `cy`.
    fn textos_pestana(&mut self, p: &mut Pixmap, x: f32, cy: f32, b: &cosmic_text::Buffer, bs: &cosmic_text::Buffer) {
        let t = self.tema.clone();
        let rec = Recorte::de(0.0, 0.0, p.width() as f32, p.height() as f32);
        let (lh1, lh2) = (b.metrics().line_height, bs.metrics().line_height);
        let y1 = (cy - (lh1 + lh2) / 2.0).round();
        self.le.pintar(p, b, x, y1, t.texto, rec);
        self.le.pintar(p, bs, x, y1 + lh1, t.tenue, rec);
    }

    /// Cuánto asoma según el nivel de Ajustes: discreto, medio, amplio (a medio camino) o completo.
    fn asomo_nivel(discreto: f32, medio: f32, w: f32, nivel: usize) -> f32 {
        [discreto, medio, (medio + (w - medio) / 2.0).round(), w][nivel]
    }

    /// Píldora que flota con sombra suave y un círculo del color de la nota con su inicial en blanco; al lado,
    /// el nombre con las palabras y la fecha.
    fn pestana_pildora(&mut self, nivel: usize) -> separador::Pestana {
        let e = self.e;
        let t = self.tema.clone();
        let color = self.color_pestana();
        let (m_izq, m_arr, m_ab) = ((18.0 * e).round(), (10.0 * e).round(), (24.0 * e).round());
        let alto = (50.0 * e).round();
        let r = alto / 2.0;
        let chip = (34.0 * e).round();
        let x_chip = m_izq + (8.0 * e).round();
        let x_txt = x_chip + chip + (11.0 * e).round();

        let nombre = self.titulo();
        let b = self.le.etiqueta(&nombre, (13.0 * e).round(), 600, Fam::Sans, 220.0 * e);
        let bs = self.le.etiqueta(&self.subtitulo_pestana(), (11.0 * e).round(), 400, Fam::Sans, 220.0 * e);
        let w = (x_txt + letras::ancho(&b).max(letras::ancho(&bs)) + 22.0 * e).round();
        let h = m_arr + alto + m_ab;
        let mut p = Pixmap::new(w as u32, h as u32).unwrap();

        // Sombras: una ancha y suave y otra corta y más marcada.
        let (s1, s2, n) = if t.oscuro { (150, 95, [0, 0, 0]) } else { (46, 30, [20, 20, 30]) };
        pincel::sombra(&mut p, m_izq, m_arr, w, alto, r, 9.0 * e, 20.0 * e, [n[0], n[1], n[2], s1]);
        pincel::sombra(&mut p, m_izq, m_arr, w, alto, r, 2.0 * e, 5.0 * e, [n[0], n[1], n[2], s2]);
        // Cuerpo: apenas más claro arriba, con un filo de luz (o un borde suave en tema claro).
        let base = t.superficie2;
        let (arriba, abajo) = if t.oscuro { (mezclar(base, [255, 255, 255, 255], 0.08), base) } else { ([255, 255, 255, 255], mezclar(base, [255, 255, 255, 255], 0.4)) };
        pincel::degradado(&mut p, m_izq, m_arr, w + r, alto, r, arriba, abajo);
        let filo = if t.oscuro { [255, 255, 255, 16] } else { con_alfa(t.borde, 200) };
        pincel::borde(&mut p, m_izq, m_arr, w + r, alto, r, e.max(1.0), filo);
        // Círculo con un resplandor de su color y la inicial en blanco.
        let cy = m_arr + alto / 2.0;
        pincel::sombra(&mut p, x_chip, cy - chip / 2.0, chip, chip, chip / 2.0, 3.0 * e, 8.0 * e, [color[0], color[1], color[2], 110]);
        pincel::circulo(&mut p, x_chip + chip / 2.0, cy, chip / 2.0, color);
        let inicial: String = nombre.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "#".into());
        let bi = self.le.etiqueta(&inicial, (16.0 * e).round(), 700, Fam::Sans, 0.0);
        let rec = Recorte::de(0.0, 0.0, w, h);
        let iw = letras::ancho(&bi);
        self.le.pintar(&mut p, &bi, (x_chip + (chip - iw) / 2.0).round(), (cy - bi.metrics().line_height / 2.0).round(), [255, 255, 255, 255], rec);
        self.textos_pestana(&mut p, x_txt, cy, &b, &bs);

        let asomo = Self::asomo_nivel(x_chip + 12.0 * e, x_chip + chip + 6.0 * e, w, nivel);
        separador::Pestana { imagen: p, reposo: None, paso: (alto + 4.0 * e).round() as i32, asomo }
    }

    /// Cristal tintado: el color de la nota tiñe la pestaña en degradado y la hace brillar, con un punto de luz.
    fn pestana_cristal(&mut self, nivel: usize) -> separador::Pestana {
        let e = self.e;
        let t = self.tema.clone();
        let color = self.color_pestana();
        let (m_izq, m_arr, m_ab) = ((18.0 * e).round(), (12.0 * e).round(), (22.0 * e).round());
        let alto = (46.0 * e).round();
        let r = (14.0 * e).round();
        let x_punto = m_izq + (16.0 * e).round();
        let punto = (9.0 * e).round();
        let x_txt = x_punto + punto + (12.0 * e).round();

        let nombre = self.titulo();
        let b = self.le.etiqueta(&nombre, (13.0 * e).round(), 600, Fam::Sans, 220.0 * e);
        let bs = self.le.etiqueta(&self.subtitulo_pestana(), (11.0 * e).round(), 400, Fam::Sans, 220.0 * e);
        let w = (x_txt + letras::ancho(&b).max(letras::ancho(&bs)) + 22.0 * e).round();
        let h = m_arr + alto + m_ab;
        let mut p = Pixmap::new(w as u32, h as u32).unwrap();

        // Resplandor del color de la nota y una sombra corta para que no se pierda en fondos claros.
        pincel::sombra(&mut p, m_izq, m_arr, w, alto, r, 8.0 * e, 22.0 * e, [color[0], color[1], color[2], if t.oscuro { 70 } else { 55 }]);
        pincel::sombra(&mut p, m_izq, m_arr, w, alto, r, 1.0 * e, 3.0 * e, [0, 0, 0, if t.oscuro { 60 } else { 18 }]);
        let base = t.superficie2;
        let paradas = [(0.0, mezclar(base, color, 0.30)), (0.55, mezclar(base, color, 0.08)), (1.0, base)];
        pincel::degradado_con(&mut p, m_izq, m_arr, w + r, alto, r, &paradas, true, (m_izq, w));
        pincel::borde(&mut p, m_izq, m_arr, w + r, alto, r, e.max(1.0), con_alfa(color, 115));
        // Punto de luz con su aro.
        let cy = m_arr + alto / 2.0;
        let cx = x_punto + punto / 2.0;
        pincel::sombra(&mut p, cx - punto / 2.0, cy - punto / 2.0, punto, punto, punto / 2.0, 0.0, 10.0 * e, [color[0], color[1], color[2], 120]);
        pincel::circulo(&mut p, cx, cy, punto / 2.0 + 4.0 * e, con_alfa(color, 64));
        pincel::circulo(&mut p, cx, cy, punto / 2.0, color);
        self.textos_pestana(&mut p, x_txt, cy, &b, &bs);

        let asomo = Self::asomo_nivel(m_izq + 8.0 * e, x_punto + punto + 8.0 * e, w, nivel);
        separador::Pestana { imagen: p, reposo: None, paso: (alto + 4.0 * e).round() as i32, asomo }
    }

    /// Línea que se abre: en reposo es una rayita brillante del color de la nota; al pasar el ratón sale una
    /// tarjeta con el nombre, la primera línea de la nota y las palabras.
    fn pestana_linea(&mut self, nivel: usize) -> separador::Pestana {
        let e = self.e;
        let t = self.tema.clone();
        let color = self.color_pestana();
        let (m_izq, m_arr, m_ab) = ((18.0 * e).round(), (10.0 * e).round(), (24.0 * e).round());
        let alto = (74.0 * e).round();
        let r = (14.0 * e).round();
        let x_txt = m_izq + (16.0 * e).round();

        let nombre = self.titulo();
        let adelanto = self.nota.as_ref().map(|n| nota::resumen(&n.ruta)).unwrap_or_default();
        let b = self.le.etiqueta(&nombre, (13.0 * e).round(), 600, Fam::Sans, 230.0 * e);
        let ic = self.le.etiqueta("\u{E70B}", (13.0 * e).round(), 400, Fam::Iconos, 0.0);
        let x_nombre = x_txt + letras::ancho(&ic) + 8.0 * e;
        let ancho = (letras::ancho(&b) + x_nombre - x_txt).max(214.0 * e);
        let ba = self.le.etiqueta(&adelanto, (12.0 * e).round(), 400, Fam::Sans, ancho);
        let bs = self.le.etiqueta(&self.subtitulo_pestana(), (11.0 * e).round(), 400, Fam::Sans, ancho);
        let w = (x_txt + ancho + 20.0 * e).round();
        let h = m_arr + alto + m_ab;
        let mut p = Pixmap::new(w as u32, h as u32).unwrap();

        let (s1, s2, n) = if t.oscuro { (150, 95, [0, 0, 0]) } else { (46, 30, [20, 20, 30]) };
        pincel::sombra(&mut p, m_izq, m_arr, w, alto, r, 9.0 * e, 20.0 * e, [n[0], n[1], n[2], s1]);
        pincel::sombra(&mut p, m_izq, m_arr, w, alto, r, 2.0 * e, 5.0 * e, [n[0], n[1], n[2], s2]);
        // Tarjeta con un filo de color a la izquierda que sigue la curva.
        pincel::rect(&mut p, m_izq, m_arr, w + r, alto, r, color);
        pincel::rect(&mut p, m_izq + (3.0 * e).round(), m_arr, w + r, alto, r, t.superficie2);
        if !t.oscuro {
            pincel::borde(&mut p, m_izq + (3.0 * e).round(), m_arr, w + r, alto, r, e.max(1.0), con_alfa(t.borde, 200));
        }
        let rec = Recorte::de(0.0, 0.0, w, h);
        let (lh1, lh2, lh3) = (b.metrics().line_height, ba.metrics().line_height, bs.metrics().line_height);
        let total = lh1 + (if adelanto.is_empty() { 0.0 } else { lh2 + 2.0 * e }) + lh3;
        let mut y = (m_arr + (alto - total) / 2.0).round();
        self.le.pintar(&mut p, &ic, x_txt, y + ((lh1 - ic.metrics().line_height) / 2.0).round(), color, rec);
        self.le.pintar(&mut p, &b, x_nombre, y, t.texto, rec);
        y += lh1;
        if !adelanto.is_empty() {
            self.le.pintar(&mut p, &ba, x_txt, y + 2.0 * e, t.suave, rec);
            y += lh2 + 2.0 * e;
        }
        self.le.pintar(&mut p, &bs, x_txt, y, t.tenue, rec);

        // En reposo: la rayita con su resplandor (mismo alto de imagen, para que no salte de lugar).
        let completo = nivel == 3;
        let reposo = (!completo).then(|| {
            let (raya, alto_raya, halo) = ((6.0 * e).round(), (54.0 * e).round(), (14.0 * e).round());
            let mut q = Pixmap::new((halo + raya) as u32, h as u32).unwrap();
            let y0 = (m_arr + (alto - alto_raya) / 2.0).round();
            pincel::sombra(&mut q, halo, y0, raya * 2.0, alto_raya, raya, 0.0, 12.0 * e, [color[0], color[1], color[2], 150]);
            pincel::rect(&mut q, halo, y0, raya * 2.0, alto_raya, raya, color);
            q
        });
        let asomo = if completo { w } else { m_izq + (3.0 * e).round() };
        separador::Pestana { imagen: p, reposo, paso: ((54.0 + 14.0) * e).round() as i32, asomo }
    }
}

/// Vistas previas de la pantalla de ajustes.
#[derive(Clone)]
struct Vistas {
    estilos: Vec<Pixmap>,
    niveles: Vec<Pixmap>,
}

/// Mezcla `a` hacia `b` en proporción `k` (opaco).
fn mezclar(a: Rgba, b: Rgba, k: f32) -> Rgba {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2]), 255]
}

fn posicionar_ime(hwnd: HWND, x: i32, y: i32) {
    use windows_sys::Win32::UI::Input::Ime::{ImmGetContext, ImmReleaseContext, ImmSetCompositionWindow, CFS_POINT, COMPOSITIONFORM};
    unsafe {
        let c = ImmGetContext(hwnd);
        if c.is_null() {
            return;
        }
        let f = COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: POINT { x, y }, rcArea: std::mem::zeroed() };
        ImmSetCompositionWindow(c, &f);
        ImmReleaseContext(hwnd, c);
    }
}

fn texto_ayuda(z: Zona, lectura: bool, fijada: bool, ver_ocultas: bool) -> Option<&'static str> {
    Some(match z {
        Zona::Lateral => "Lista de notas (Ctrl+L)",
        Zona::Nueva => "Nueva nota (Ctrl+N)",
        Zona::Esquema => "Ir a un título (Ctrl+Mayús+O)",
        Zona::Ajustes => "Ajustes (Ctrl+,)",
        Zona::Mas => "Más opciones",
        Zona::OcultarItem(_) if ver_ocultas => "Volver a mostrar en la lista",
        Zona::OcultarItem(_) => "Quitar de la lista (no se borra)",
        Zona::Resaltar => "Resaltar y anotar (Ctrl+R)",
        Zona::Lectura if lectura => "Volver a editar (Ctrl+E)",
        Zona::Lectura => "Modo lectura (Ctrl+E)",
        Zona::Fijar if fijada => "Dejar de fijar encima",
        Zona::Fijar => "Fijar encima de las demás ventanas",
        Zona::Separar => "Esconder en el borde (Ctrl+H)",
        Zona::Abrir => "Abrir otra nota (Ctrl+O)",
        _ => return None,
    })
}

/// Como GitHub: minúsculas, espacios a guiones, sin signos.
fn slug(t: &str) -> String {
    t.trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { Some(c) } else if c == ' ' { Some('-') } else { None })
        .collect()
}

#[derive(Clone, Copy)]
struct Fecha {
    dia: i64,
    hora: u16,
    minuto: u16,
    dsem: u16,
    d: u16,
    m: u16,
    a: u16,
}

fn dias_civiles(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe
}

fn de_sistema(s: &windows_sys::Win32::Foundation::SYSTEMTIME) -> Fecha {
    Fecha { dia: dias_civiles(s.wYear as i64, s.wMonth as i64, s.wDay as i64), hora: s.wHour, minuto: s.wMinute, dsem: s.wDayOfWeek, d: s.wDay, m: s.wMonth, a: s.wYear }
}

fn ahora_local() -> Fecha {
    let mut s = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut s) };
    de_sistema(&s)
}

fn fecha_local(ms: u64) -> Option<Fecha> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let t = ms * 10_000 + 116_444_736_000_000_000;
    let ft = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
    let mut utc = unsafe { std::mem::zeroed() };
    let mut local = unsafe { std::mem::zeroed() };
    unsafe {
        if FileTimeToSystemTime(&ft, &mut utc) == 0 || SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) == 0 {
            return None;
        }
    }
    Some(de_sistema(&local))
}

/// «14:05», «ayer», «lunes», «12/11/26» (como Notas).
fn fecha_corta(ms: u64, hoy: &Fecha) -> String {
    let Some(f) = fecha_local(ms) else { return String::new() };
    let dias = hoy.dia - f.dia;
    const SEMANA: [&str; 7] = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];
    match dias {
        0 => format!("{}:{:02}", f.hora, f.minuto),
        1 => "ayer".into(),
        2..=6 => SEMANA[f.dsem as usize % 7].into(),
        _ => format!("{}/{}/{:02}", f.d, f.m, f.a % 100),
    }
}

fn marca_de_tiempo() -> String {
    let mut s: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut s) };
    format!("{}{:02}{:02}-{:02}{:02}{:02}", s.wYear, s.wMonth, s.wDay, s.wHour, s.wMinute, s.wSecond)
}
