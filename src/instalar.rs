//! `--instalar`: se copia a %LOCALAPPDATA%\Programs\Folio (sin pedir administrador), se registra para abrir .md,
//! pone un acceso en el menú Inicio y abre la página de Windows para elegirlo como app predeterminada (Windows no
//! deja que un programa se ponga solo como predeterminado).

use std::path::{Path, PathBuf};
use std::process::Command;

const CLASES: &str = r"HKCU\Software\Classes";
/// Se llama así desde cuando la app era «Apunte». No se cambia: Windows guarda con este nombre la elección de
/// app predeterminada del usuario, y cambiarlo la borraría (volvería a preguntar con qué abrir los .md).
const PROGID: &str = "Apunte.md";
const CAPACIDADES: &str = r"Software\Folio\Capabilities";

fn sistema32(programa: &str) -> PathBuf {
    std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows")).join("System32").join(programa)
}

fn oculto(programa: &str, args: &[&str]) -> bool {
    use std::os::windows::process::CommandExt as _;
    Command::new(sistema32(programa)).args(args).creation_flags(0x0800_0000).status().is_ok_and(|s| s.success())
}

fn reg(clave: &str, valor: Option<&str>, dato: &str) -> bool {
    let mut a = vec!["add", clave];
    match valor {
        Some(v) => a.extend(["/v", v]),
        None => a.push("/ve"),
    }
    a.extend(["/t", "REG_SZ", "/d", dato, "/f"]);
    oculto("reg.exe", &a)
}

pub fn carpeta() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default().join("Programs").join("Folio")
}

fn menu_inicio() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join(r"Microsoft\Windows\Start Menu\Programs\Folio.lnk")
}

/// Lo que dejó la versión que se llamaba «Apunte» (menos el ProgID, que se reusa).
fn quitar_nombre_viejo() {
    oculto("reg.exe", &["delete", &format!(r"{CLASES}\Applications\Apunte.exe"), "/f"]);
    oculto("reg.exe", &["delete", r"HKCU\Software\Apunte", "/f"]);
    oculto("reg.exe", &["delete", r"HKCU\Software\RegisteredApplications", "/v", "Apunte", "/f"]);
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
    let _ = std::fs::remove_file(base.join(r"Microsoft\Windows\Start Menu\Programs\Apunte.lnk"));
    let viejo = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default().join("Programs").join("Apunte");
    // Si una ventana vieja sigue abierta, el .exe no se deja borrar: queda para la próxima instalación.
    let _ = std::fs::remove_dir_all(viejo);
}

pub fn instalar() {
    let dir = carpeta();
    let destino = dir.join("Folio.exe");
    let actual = std::env::current_exe().unwrap_or_default();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    if actual != destino {
        // Si hay una ventana abierta con la versión vieja, Windows no deja sobrescribirla pero sí renombrarla.
        if destino.exists() {
            let viejo = dir.join("Folio.old");
            let _ = std::fs::remove_file(&viejo);
            let _ = std::fs::rename(&destino, &viejo);
        }
        if std::fs::copy(&actual, &destino).is_err() {
            return;
        }
    }
    quitar_nombre_viejo();
    registrar(&destino);
    acceso(&destino);
    // La página de Ajustes de Folio para elegirlo como predeterminado de .md.
    let _ = Command::new(sistema32("cmd.exe")).args(["/c", "start", "", "ms-settings:defaultapps?registeredAppUser=Folio"]).status();
}

fn registrar(exe: &Path) {
    let exe = exe.to_string_lossy();
    let abrir = format!("\"{exe}\" \"%1\"");
    let icono = format!("\"{exe}\",0");
    reg(&format!(r"{CLASES}\{PROGID}"), None, "Nota Markdown");
    reg(&format!(r"{CLASES}\{PROGID}"), Some("FriendlyTypeName"), "Nota Markdown");
    reg(&format!(r"{CLASES}\{PROGID}\DefaultIcon"), None, &icono);
    reg(&format!(r"{CLASES}\{PROGID}\shell\open\command"), None, &abrir);
    reg(&format!(r"{CLASES}\Applications\Folio.exe"), Some("FriendlyAppName"), "Folio");
    reg(&format!(r"{CLASES}\Applications\Folio.exe\shell\open\command"), None, &abrir);
    for ext in [".md", ".markdown"] {
        reg(&format!(r"{CLASES}\{ext}\OpenWithProgids"), Some(PROGID), "");
        reg(&format!(r"{CLASES}\Applications\Folio.exe\SupportedTypes"), Some(ext), "");
        reg(&format!(r"HKCU\{CAPACIDADES}\FileAssociations"), Some(ext), PROGID);
    }
    reg(&format!(r"HKCU\{CAPACIDADES}"), Some("ApplicationName"), "Folio");
    reg(&format!(r"HKCU\{CAPACIDADES}"), Some("ApplicationDescription"), "Lee y edita notas Markdown");
    reg(r"HKCU\Software\RegisteredApplications", Some("Folio"), CAPACIDADES);
    avisar_explorador();
}

fn acceso(exe: &Path) {
    // El acceso directo con el objeto COM de Windows Script Host (rutas propias, sin datos del usuario).
    let lnk = menu_inicio().to_string_lossy().replace('\'', "''");
    let exe = exe.to_string_lossy().replace('\'', "''");
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{lnk}');$s.TargetPath='{exe}';$s.Description='Lee y edita notas Markdown';$s.Save()"
    );
    oculto(r"WindowsPowerShell\v1.0\powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", &script]);
}

pub fn desinstalar() {
    for clave in [
        format!(r"{CLASES}\{PROGID}"),
        format!(r"{CLASES}\Applications\Folio.exe"),
        r"HKCU\Software\Folio".to_string(),
    ] {
        oculto("reg.exe", &["delete", &clave, "/f"]);
    }
    for ext in [".md", ".markdown"] {
        oculto("reg.exe", &["delete", &format!(r"{CLASES}\{ext}\OpenWithProgids"), "/v", PROGID, "/f"]);
    }
    oculto("reg.exe", &["delete", r"HKCU\Software\RegisteredApplications", "/v", "Folio", "/f"]);
    let _ = std::fs::remove_file(menu_inicio());
    quitar_nombre_viejo();
    avisar_explorador();
}

fn avisar_explorador() {
    use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null()) };
}
