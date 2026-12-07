//! El separador: cuando la nota se esconde queda una pestaña asomando en el borde derecho de la pantalla.
//! Al pasar el ratón sale entera; con un clic vuelve la ventana. Varias notas escondidas se apilan.
//! Algunos estilos tienen además un dibujo «en reposo» (una rayita) que se cambia por la pestaña al
//! pasar el ratón.

use tiny_skia::Pixmap;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_MOUSELEAVE: u32 = 0x02A3;
const CLASE: &str = "FolioSeparador";

/// Lo que dibuja la nota para su pestaña.
pub struct Pestana {
    /// La pestaña entera (RGBA premultiplicado).
    pub imagen: Pixmap,
    /// Dibujo sin el ratón encima, si el estilo lo tiene (mismo alto que `imagen`).
    pub reposo: Option<Pixmap>,
    /// Alto que ocupa al apilarse (la imagen es más alta por la sombra).
    pub paso: i32,
    /// Cuánto se ve de `imagen` sin el ratón encima (o desde dónde sale, si hay reposo).
    pub asomo: f32,
}

/// Una imagen ya pasada a un DIB (BGRA premultiplicado) para UpdateLayeredWindow.
struct Lamina {
    dc: HDC,
    bmp: HBITMAP,
    viejo: HGDIOBJ,
    w: i32,
    h: i32,
}

impl Lamina {
    fn nueva(imagen: &Pixmap) -> Option<Lamina> {
        let (w, h) = (imagen.width() as i32, imagen.height() as i32);
        unsafe {
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() },
                bmiColors: [std::mem::zeroed()],
            };
            let pantalla = GetDC(std::ptr::null_mut());
            let dc = CreateCompatibleDC(pantalla);
            ReleaseDC(std::ptr::null_mut(), pantalla);
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if bits.is_null() {
                if !bmp.is_null() {
                    DeleteObject(bmp);
                }
                DeleteDC(dc);
                return None;
            }
            let destino = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
            for (d, s) in destino.chunks_exact_mut(4).zip(imagen.data().chunks_exact(4)) {
                d.copy_from_slice(&[s[2], s[1], s[0], s[3]]);
            }
            let viejo = SelectObject(dc, bmp);
            Some(Lamina { dc, bmp, viejo, w, h })
        }
    }
}

impl Drop for Lamina {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.viejo);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

struct Estado {
    principal: HWND,
    lamina: Lamina,
    reposo: Option<Lamina>,
    visible: f32,
    meta: f32,
    asomo: f32,
    x_der: i32,
    y: i32,
    dentro: bool,
    color: u8,
}

pub fn registrar(instancia: windows_sys::Win32::Foundation::HINSTANCE) {
    let clase = crate::sistema::ancho(CLASE);
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(procedimiento),
        hInstance: instancia,
        hCursor: unsafe { LoadCursorW(std::ptr::null_mut(), IDC_HAND) },
        lpszClassName: clase.as_ptr(),
        ..unsafe { std::mem::zeroed() }
    };
    unsafe { RegisterClassExW(&wc) };
}

/// Cambia el dibujo de una pestaña ya puesta (p. ej. al elegir otro color).
pub fn cambiar_imagen(hwnd: HWND, p: &Pestana, color: u8) {
    let e = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut Estado;
    if e.is_null() {
        return;
    }
    let s = unsafe { &mut *e };
    let Some(lamina) = Lamina::nueva(&p.imagen) else { return };
    s.lamina = lamina;
    s.reposo = p.reposo.as_ref().and_then(Lamina::nueva);
    s.asomo = p.asomo.clamp(3.0, s.lamina.w as f32);
    if !s.dentro {
        s.visible = s.asomo;
        s.meta = s.asomo;
    }
    s.color = color;
    presentar(hwnd, s);
}

/// Crea la pestaña en el primer hueco libre del borde derecho.
pub fn crear(principal: HWND, p: &Pestana, color: u8) -> HWND {
    let Some(lamina) = Lamina::nueva(&p.imagen) else { return std::ptr::null_mut() };
    let reposo = p.reposo.as_ref().and_then(Lamina::nueva);
    let (w, h) = (lamina.w, lamina.h);
    let alto = p.paso.max(1);
    unsafe {
        // Monitor de la ventana y hueco libre entre las otras pestañas.
        let mon = MonitorFromWindow(principal, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let wa = mi.rcWork;
        let hueco = alto / 5;
        let base = wa.top + ((wa.bottom - wa.top) as f32 * 0.22) as i32;
        let clase = crate::sistema::ancho(CLASE);
        let mut ocupados = vec![];
        let mut previa: HWND = std::ptr::null_mut();
        loop {
            previa = FindWindowExW(std::ptr::null_mut(), previa, clase.as_ptr(), std::ptr::null());
            if previa.is_null() {
                break;
            }
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(previa, &mut r);
            ocupados.push(r.top);
        }
        let mut k = 0;
        let y = loop {
            let y = base + k * (alto + hueco);
            if !ocupados.iter().any(|&o| (o - y).abs() < alto / 2) || y + h > wa.bottom {
                break y;
            }
            k += 1;
        };

        let asomo = p.asomo.clamp(3.0, w as f32);
        let estado = Box::new(Estado { principal, lamina, reposo, visible: asomo, meta: asomo, asomo, x_der: wa.right, y, dentro: false, color });
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            clase.as_ptr(),
            crate::sistema::ancho("Folio").as_ptr(),
            WS_POPUP,
            wa.right - 1,
            y,
            1,
            h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()),
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return hwnd; // `estado` se suelta aquí y con él los DIB.
        }
        let ptr = Box::into_raw(estado);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        presentar(hwnd, &*ptr);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        hwnd
    }
}

fn presentar(hwnd: HWND, s: &Estado) {
    // En reposo (y quieta) se ve el dibujo de reposo entero; si no, la pestaña deslizándose.
    let (l, wv) = match &s.reposo {
        Some(r) if !s.dentro && s.visible <= s.asomo + 0.8 => (r, r.w),
        _ => (&s.lamina, (s.visible.round() as i32).clamp(1, s.lamina.w)),
    };
    let pos = POINT { x: s.x_der - wv, y: s.y };
    let tam = SIZE { cx: wv, cy: l.h };
    let origen = POINT { x: 0, y: 0 };
    let mezcla = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    unsafe { UpdateLayeredWindow(hwnd, std::ptr::null_mut(), &pos, &tam, l.dc, &origen, 0, &mezcla, ULW_ALPHA) };
}

unsafe extern "system" fn procedimiento(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let p = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut Estado;
    if p.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
    }
    let s = unsafe { &mut *p };
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_MOUSEMOVE => {
            if !s.dentro {
                s.dentro = true;
                let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                unsafe {
                    TrackMouseEvent(&mut tme);
                    SetTimer(hwnd, 1, 12, None);
                }
                s.meta = s.lamina.w as f32;
            }
            0
        }
        WM_MOUSELEAVE => {
            s.dentro = false;
            s.meta = s.asomo;
            unsafe { SetTimer(hwnd, 1, 12, None) };
            0
        }
        WM_TIMER => {
            let d = s.meta - s.visible;
            if d.abs() < 0.8 {
                s.visible = s.meta;
                unsafe { KillTimer(hwnd, 1) };
            } else {
                s.visible += d * 0.3;
            }
            presentar(hwnd, s);
            0
        }
        WM_LBUTTONUP => {
            unsafe { PostMessageW(s.principal, crate::ventana::WM_RESTAURAR, 0, 0) };
            0
        }
        WM_RBUTTONUP => {
            unsafe {
                let m = CreatePopupMenu();
                AppendMenuW(m, MF_STRING, 1, crate::sistema::ancho("Mostrar la nota").as_ptr());
                AppendMenuW(m, MF_STRING, 2, crate::sistema::ancho("Cerrar la nota").as_ptr());
                AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
                let colores = CreatePopupMenu();
                for (k, (nombre, _)) in crate::tema::COLORES_ETIQUETA.iter().enumerate() {
                    let marca = if k as u8 == s.color { MF_CHECKED } else { MF_UNCHECKED };
                    AppendMenuW(colores, MF_STRING | marca, 10 + k, crate::sistema::ancho(nombre).as_ptr());
                }
                AppendMenuW(m, MF_POPUP, colores as usize, crate::sistema::ancho("Color de la etiqueta").as_ptr());
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                SetForegroundWindow(hwnd);
                let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTALIGN, pt.x, pt.y, 0, hwnd, std::ptr::null());
                DestroyMenu(m);
                match id {
                    1 => {
                        PostMessageW(s.principal, crate::ventana::WM_RESTAURAR, 0, 0);
                    }
                    2 => {
                        PostMessageW(s.principal, WM_CLOSE, 0, 0);
                    }
                    10..=17 => {
                        PostMessageW(s.principal, crate::ventana::WM_COLOR_ETIQUETA, (id - 10) as usize, 0);
                    }
                    _ => {}
                }
            }
            0
        }
        WM_DESTROY => {
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(p));
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}
