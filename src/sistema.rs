//! Lo que se le pide a Windows: tema claro u oscuro, portapapeles, abrir enlaces y carpetas, diálogo para
//! abrir, avisos y soltar memoria.

use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::HWND;

pub fn ancho(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn ancho_os(s: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.encode_wide().chain(std::iter::once(0)).collect()
}

/// ¿Las apps van en modo claro? (Ajustes → Personalización → Colores.)
pub fn apps_en_claro() -> bool {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let clave = ancho(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let valor = ancho("AppsUseLightTheme");
    let mut dato: u32 = 0;
    let mut tam = 4u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, clave.as_ptr(), valor.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&mut dato as *mut u32).cast(), &mut tam) };
    r == 0 && dato == 1
}

/// Menús nativos en oscuro cuando la app está en oscuro (función sin documentar de uxtheme, la que usan
/// Explorador y Notepad).
pub fn menus_oscuros(oscuro: bool) {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    unsafe {
        let ux = LoadLibraryW(ancho("uxtheme.dll").as_ptr());
        if ux.is_null() {
            return;
        }
        // Ordinal 135: SetPreferredAppMode; 136: FlushMenuThemes.
        if let Some(f) = GetProcAddress(ux, 135usize as *const u8) {
            let f: extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            f(if oscuro { 2 } else { 3 });
        }
        if let Some(f) = GetProcAddress(ux, 136usize as *const u8) {
            let f: extern "system" fn() = std::mem::transmute(f);
            f();
        }
    }
}

pub fn abrir(objeto: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let o = ancho(objeto);
    unsafe { ShellExecuteW(std::ptr::null_mut(), ancho("open").as_ptr(), o.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
}

pub fn mostrar_en_carpeta(ruta: &Path) {
    use std::os::windows::process::CommandExt as _;
    let mut arg = std::ffi::OsString::from("/select,\"");
    arg.push(ruta.as_os_str());
    arg.push("\"");
    let explorador = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| r"C:\Windows".into()).join("explorer.exe");
    let _ = std::process::Command::new(explorador).raw_arg(arg).spawn();
}

pub fn aviso(hwnd: HWND, titulo: &str, texto: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_OK};
    unsafe { MessageBoxW(hwnd, ancho(texto).as_ptr(), ancho(titulo).as_ptr(), MB_OK | MB_ICONWARNING) };
}

/// Diálogo de Windows para elegir una nota.
pub fn elegir_nota(hwnd: HWND, carpeta: Option<&Path>) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST, OPENFILENAMEW};
    let filtro: Vec<u16> = "Notas Markdown (*.md)\0*.md;*.markdown\0Configuración (.env, .gitignore)\0.env*;*.env;.*ignore;*.gitignore\0Todos los archivos\0*.*\0\0".encode_utf16().collect();
    let mut nombre = vec![0u16; 4096];
    let inicial = carpeta.map(|c| ancho_os(c.as_os_str()));
    let titulo = ancho("Abrir nota");
    let mut o: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    o.hwndOwner = hwnd;
    o.lpstrFilter = filtro.as_ptr();
    o.lpstrFile = nombre.as_mut_ptr();
    o.nMaxFile = nombre.len() as u32;
    o.lpstrInitialDir = inicial.as_ref().map(|v| v.as_ptr()).unwrap_or(std::ptr::null());
    o.lpstrTitle = titulo.as_ptr();
    o.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST;
    if unsafe { GetOpenFileNameW(&mut o) } == 0 {
        return None;
    }
    let n = nombre.iter().position(|&c| c == 0).unwrap_or(0);
    Some(PathBuf::from(String::from_utf16_lossy(&nombre[..n])))
}

/// Devuelve a Windows la memoria que no se está usando (al esconder la ventana).
pub fn recortar_memoria() {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}

#[allow(dead_code)]
pub fn memoria_privada() -> usize {
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut c: PROCESS_MEMORY_COUNTERS_EX = unsafe { std::mem::zeroed() };
    c.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&mut c as *mut PROCESS_MEMORY_COUNTERS_EX).cast(), c.cb) };
    c.PrivateUsage
}

pub mod portapapeles {
    use super::ancho;
    use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HWND};
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};

    const CF_UNICODETEXT: u32 = 13;
    const CF_DIB: u32 = 8;

    struct Abierto;
    impl Abierto {
        fn abrir(hwnd: HWND) -> Option<Abierto> {
            for _ in 0..5 {
                if unsafe { OpenClipboard(hwnd) } != 0 {
                    return Some(Abierto);
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            None
        }
    }
    impl Drop for Abierto {
        fn drop(&mut self) {
            unsafe { CloseClipboard() };
        }
    }

    fn bytes(h: HANDLE) -> Option<Vec<u8>> {
        if h.is_null() {
            return None;
        }
        unsafe {
            let p = GlobalLock(h) as *const u8;
            if p.is_null() {
                return None;
            }
            let n = GlobalSize(h);
            let v = std::slice::from_raw_parts(p, n).to_vec();
            GlobalUnlock(h);
            Some(v)
        }
    }

    pub fn poner_texto(hwnd: HWND, s: &str) -> bool {
        let texto = s.replace('\n', "\r\n");
        let w = ancho(&texto);
        let _a = match Abierto::abrir(hwnd) {
            Some(a) => a,
            None => return false,
        };
        unsafe {
            EmptyClipboard();
            let h = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
            if h.is_null() {
                return false;
            }
            let p = GlobalLock(h) as *mut u16;
            std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
            GlobalUnlock(h);
            if SetClipboardData(CF_UNICODETEXT, h).is_null() {
                GlobalFree(h);
                return false;
            }
        }
        true
    }

    pub fn hay_texto() -> bool {
        unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) != 0 }
    }

    pub fn texto(hwnd: HWND) -> Option<String> {
        let _a = Abierto::abrir(hwnd)?;
        let b = bytes(unsafe { GetClipboardData(CF_UNICODETEXT) })?;
        let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
        Some(String::from_utf16_lossy(&w).replace("\r\n", "\n").replace('\r', "\n"))
    }

    /// Una imagen del portapapeles, como PNG.
    pub fn imagen_png(hwnd: HWND) -> Option<Vec<u8>> {
        let png = unsafe { RegisterClipboardFormatW(ancho("PNG").as_ptr()) };
        let _a = Abierto::abrir(hwnd)?;
        if png != 0 && unsafe { IsClipboardFormatAvailable(png) } != 0 {
            if let Some(b) = bytes(unsafe { GetClipboardData(png) }) {
                if b.starts_with(&[0x89, b'P', b'N', b'G']) {
                    return Some(b);
                }
            }
        }
        if unsafe { IsClipboardFormatAvailable(CF_DIB) } == 0 {
            return None;
        }
        let dib = bytes(unsafe { GetClipboardData(CF_DIB) })?;
        dib_a_png(&dib)
    }

    fn dib_a_png(d: &[u8]) -> Option<Vec<u8>> {
        let u32_ = |i: usize| d.get(i..i + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap()));
        let tam_cab = u32_(0)? as usize;
        let w = u32_(4)? as i32;
        let h = u32_(8)? as i32;
        let bits = u16::from_le_bytes(d.get(14..16)?.try_into().ok()?);
        let compresion = u32_(16)?;
        if w <= 0 || h == 0 || !(bits == 24 || bits == 32) || !(compresion == 0 || compresion == 3) {
            return None;
        }
        let colores = u32_(32).unwrap_or(0) as usize * 4;
        let inicio = tam_cab + if compresion == 3 && tam_cab == 40 { 12 } else { 0 } + colores;
        let (w, alto) = (w as usize, h.unsigned_abs() as usize);
        let paso = (w * bits as usize).div_ceil(32) * 4;
        if d.len() < inicio + paso * alto {
            return None;
        }
        let mut rgba = vec![0u8; w * alto * 4];
        let mut todo_transparente = true;
        for y in 0..alto {
            let fila = if h > 0 { alto - 1 - y } else { y };
            let o = inicio + fila * paso;
            for x in 0..w {
                let px = &d[o + x * (bits as usize / 8)..];
                let a = if bits == 32 { px[3] } else { 255 };
                if a != 0 {
                    todo_transparente = false;
                }
                rgba[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&[px[2], px[1], px[0], a]);
            }
        }
        if todo_transparente {
            for p in rgba.chunks_exact_mut(4) {
                p[3] = 255;
            }
        }
        let img = image::RgbaImage::from_raw(w as u32, alto as u32, rgba)?;
        let mut salida = std::io::Cursor::new(Vec::new());
        img.write_to(&mut salida, image::ImageFormat::Png).ok()?;
        Some(salida.into_inner())
    }
}

#[allow(dead_code)]
/// Registro para depurar: solo si la variable FOLIO_LOG apunta a un archivo.
pub fn registro(s: &str) {
    static RUTA: std::sync::OnceLock<Option<std::ffi::OsString>> = std::sync::OnceLock::new();
    if let Some(r) = RUTA.get_or_init(|| std::env::var_os("FOLIO_LOG")) {
        use std::io::Write as _;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(r) {
            let _ = writeln!(f, "{s}");
        }
    }
}
