//! El separador: cuando la nota se esconde queda una pestaña, como un marcapáginas, asomando en el borde
//! derecho de la pantalla. Al pasar el ratón sale y muestra el nombre; con un clic vuelve la ventana.
//! Varias notas escondidas se apilan una debajo de otra.

use tiny_skia::Pixmap;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_MOUSELEAVE: u32 = 0x02A3;
const CLASE: &str = "FolioSeparador";

struct Estado {
    principal: HWND,
    dc: HDC,
    bmp: HBITMAP,
    viejo: HGDIOBJ,
    w: i32,
    h: i32,
    visible: f32,
    meta: f32,
    asomo: f32,
    x_der: i32,
    y: i32,
    dentro: bool,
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

/// Cuánto se ve la pestaña sin el ratón encima. Medio deja ver el ícono; el tope es la pestaña entera.
pub fn asomo(nivel: u8, w: f32, alto: f32) -> f32 {
    let discreto = (alto * 0.3).round().max(8.0);
    match nivel {
        0 => discreto,
        1 => alto.min(w),
        2 => (alto + (w - alto) / 2.0).round().clamp(discreto, w),
        _ => w,
    }
}

/// Crea la pestaña con la imagen ya dibujada (RGBA premultiplicado).
pub fn crear(principal: HWND, imagen: &Pixmap, alto: i32, nivel: u8) -> HWND {
    unsafe {
        let (w, h) = (imagen.width() as i32, imagen.height() as i32);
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
            if !ocupados.iter().any(|&o| (o - y).abs() < alto / 2) || y + alto > wa.bottom {
                break y;
            }
            k += 1;
        };

        // Imagen en un DIB (BGRA premultiplicado) para UpdateLayeredWindow.
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() },
            bmiColors: [std::mem::zeroed()],
        };
        let pantalla = GetDC(std::ptr::null_mut());
        let dc = CreateCompatibleDC(pantalla);
        ReleaseDC(std::ptr::null_mut(), pantalla);
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if !bits.is_null() {
            let destino = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
            for (d, s) in destino.chunks_exact_mut(4).zip(imagen.data().chunks_exact(4)) {
                d.copy_from_slice(&[s[2], s[1], s[0], s[3]]);
            }
        }
        let viejo = SelectObject(dc, bmp);
        let asomo = asomo(nivel, w as f32, alto as f32);
        let estado = Box::new(Estado { principal, dc, bmp, viejo, w, h, visible: 1.0, meta: asomo, asomo, x_der: wa.right, y, dentro: false });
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
            SelectObject(dc, viejo);
            DeleteObject(bmp);
            DeleteDC(dc);
            return hwnd;
        }
        let p = Box::into_raw(estado);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, p as isize);
        presentar(hwnd, &*p);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(hwnd, 1, 12, None);
        hwnd
    }
}

fn presentar(hwnd: HWND, s: &Estado) {
    let wv = (s.visible.round() as i32).clamp(1, s.w);
    let pos = POINT { x: s.x_der - wv, y: s.y };
    let tam = SIZE { cx: wv, cy: s.h };
    let origen = POINT { x: 0, y: 0 };
    let mezcla = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    unsafe { UpdateLayeredWindow(hwnd, std::ptr::null_mut(), &pos, &tam, s.dc, &origen, 0, &mezcla, ULW_ALPHA) };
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
                s.meta = s.w as f32;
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
                    _ => {}
                }
            }
            0
        }
        WM_DESTROY => {
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                SelectObject(s.dc, s.viejo);
                DeleteObject(s.bmp);
                DeleteDC(s.dc);
                drop(Box::from_raw(p));
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}
