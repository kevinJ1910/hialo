//! Funciones del menú contextual del Explorador de Windows: Propiedades, «Abrir con», fondo de
//! escritorio, ejecutar como administrador, imprimir, crear acceso directo y el resto de opciones
//! que el sistema y los programas instalados añaden a ese menú (D-044).
//!
//! Hialo no tiene código `unsafe`, así que no llama a las interfaces COM del shell directamente: lo
//! hace un PowerShell oculto con `Shell.Application`, el mismo objeto que usan los scripts de Windows.
//! La ruta y la opción elegida van en variables de entorno, nunca dentro del script, de modo que un
//! nombre de archivo no puede inyectar órdenes. Algunas opciones abren ventanas que viven dentro de
//! ese proceso (Propiedades, por ejemplo), así que el script espera a que se cierren antes de salir.

#[cfg(windows)]
use crate::bloqueante;
use crate::Res;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;

/// Imágenes que Windows acepta como fondo de escritorio.
const EXT_FONDO: &[&str] = &["jpg", "jpeg", "png", "bmp", "gif", "tif", "tiff", "jfif", "heic", "webp"];

/// Opciones del menú de Windows que Hialo ya ofrece por su cuenta o que no tienen sentido aquí.
const REPETIDAS: &[&str] = &[
    "abrir",
    "open",
    "cortar",
    "cut",
    "copiar",
    "copy",
    "pegar",
    "paste",
    "eliminar",
    "delete",
    "cambiar nombre",
    "rename",
    "propiedades",
    "properties",
    "crear acceso directo",
    "create shortcut",
    "abrir con",
    "open with",
    "copiar como ruta de acceso",
    "copy as path",
    "establecer como fondo de escritorio",
    "set as desktop background",
    "abrir en una ventana nueva",
    "open in new window",
];

/// Preparación común: el elemento de la ruta en `$it` y `Esperar`, que no sale mientras el proceso
/// tenga una ventana abierta (como mucho una hora).
#[cfg(windows)]
const PREAMBULO: &str = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$r = $env:HIALO_RUTA
$sh = New-Object -ComObject Shell.Application
$padre = [IO.Path]::GetDirectoryName($r)
$hoja = [IO.Path]::GetFileName($r)
if ($padre) { $it = $sh.Namespace($padre).ParseName($hoja) }
else { $it = $sh.Namespace(17).ParseName($r) }
if (-not $it) { throw 'No se encontró el elemento' }
function Esperar {
  # Las ventanas como Propiedades tienen propietario y no cuentan como «ventana principal» del
  # proceso: se buscan todas las visibles del proceso.
  Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class HialoVentanas { public delegate bool Cb(IntPtr h, IntPtr l); [DllImport("user32.dll")] static extern bool EnumWindows(Cb cb, IntPtr l); [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid); [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h); public static bool Alguna(uint pid) { bool hay = false; EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) { hay = true; return false; } return true; }, IntPtr.Zero); return hay; } }'
  Start-Sleep -Milliseconds 1500
  $n = 0
  while ([HialoVentanas]::Alguna([uint32]$PID) -and $n -lt 7200) { Start-Sleep -Milliseconds 500; $n++ }
}
"#;

#[cfg(windows)]
fn powershell(script: &str, ruta: &Path, opcion: &str) -> Command {
    use std::os::windows::process::CommandExt;
    /// Sin ventana de consola.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut c = Command::new("powershell.exe");
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command"])
        .arg(format!("{PREAMBULO}\n{script}"))
        .env("HIALO_RUTA", ruta)
        .env("HIALO_OPCION", opcion)
        .creation_flags(CREATE_NO_WINDOW);
    c
}

/// Ejecuta el script y devuelve lo que escribe, o el mensaje de error de PowerShell.
#[cfg(windows)]
fn ejecutar(script: &str, ruta: &Path, opcion: &str) -> Result<String, String> {
    let out = powershell(script, ruta, opcion).output().map_err(|e| format!("No se pudo iniciar PowerShell: {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    // De la traza de PowerShell basta la primera línea.
    let linea = err.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("Windows no pudo completar la acción");
    Err(linea.trim_start_matches("Exception calling").to_string())
}

/// Lanza el script sin esperarlo (para las opciones que abren ventanas) y anota si falla.
#[cfg(windows)]
fn lanzar(script: &'static str, ruta: PathBuf, opcion: String) -> Result<(), String> {
    let mut hijo = powershell(script, &ruta, &opcion)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("No se pudo iniciar PowerShell: {e}"))?;
    std::thread::Builder::new()
        .name("shell".into())
        .spawn(move || {
            if let Ok(s) = hijo.wait() {
                if !s.success() {
                    tracing::warn!(ruta = %ruta.display(), opcion, "la opción del shell falló");
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(not(windows))]
fn no_disponible<T>() -> Result<T, String> {
    Err("Solo disponible en Windows".into())
}

fn ruta_valida(r: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(r);
    if !p.is_absolute() || p.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err(format!("Ruta no válida: {r}"));
    }
    if !p.exists() {
        return Err(format!("«{r}» ya no existe"));
    }
    Ok(p)
}

/// Quita el `&` que marca la tecla de acceso («&Abrir» → «Abrir»); `&&` es un `&` literal.
pub fn sin_acelerador(nombre: &str) -> String {
    nombre.replace("&&", "\u{1}").replace('&', "").replace('\u{1}', "&").trim().to_string()
}

/// Si una opción del menú de Windows ya la tiene Hialo por su cuenta.
fn repetida(nombre: &str) -> bool {
    let n = sin_acelerador(nombre).to_lowercase();
    REPETIDAS.contains(&n.as_str())
}

pub fn es_imagen_de_fondo(ruta: &Path) -> bool {
    ruta.extension().and_then(|e| e.to_str()).is_some_and(|e| EXT_FONDO.contains(&e.to_ascii_lowercase().as_str()))
}

/// Ventana de Propiedades de Windows.
#[tauri::command]
pub fn propiedades(ruta: String) -> Res<()> {
    let p = ruta_valida(&ruta)?;
    #[cfg(windows)]
    return lanzar("$it.InvokeVerb('properties'); Esperar", p, String::new());
    #[cfg(not(windows))]
    {
        let _ = p;
        no_disponible()
    }
}

/// Acción estándar de Windows sobre un archivo: `openas` («Abrir con»), `runas` (como
/// administrador), `print` o `edit`.
#[tauri::command]
pub fn accion_shell(ruta: String, accion: String) -> Res<()> {
    let p = ruta_valida(&ruta)?;
    if !matches!(accion.as_str(), "openas" | "runas" | "print" | "edit") {
        return Err(format!("Acción desconocida: {accion}"));
    }
    #[cfg(windows)]
    return lanzar("$it.InvokeVerb($env:HIALO_OPCION); Esperar", p, accion);
    #[cfg(not(windows))]
    {
        let _ = p;
        no_disponible()
    }
}

/// Pone la imagen como fondo de escritorio (con el ajuste que ya tenga Windows: rellenar, centrar…).
#[tauri::command]
pub async fn fondo_escritorio(ruta: String) -> Res<()> {
    let p = ruta_valida(&ruta)?;
    if !es_imagen_de_fondo(&p) {
        return Err("Windows solo acepta imágenes JPG, PNG, BMP, GIF, TIFF, HEIC o WebP como fondo".into());
    }
    #[cfg(windows)]
    return bloqueante(move || {
        ejecutar(
            r#"
Add-Type -TypeDefinition 'using System.Runtime.InteropServices; public static class HialoFondo { [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] public static extern bool SystemParametersInfo(int accion, int param, string valor, int opciones); }'
# SPI_SETDESKWALLPAPER, guardando el cambio y avisando a las demás ventanas.
if (-not [HialoFondo]::SystemParametersInfo(20, 0, $r, 3)) { throw 'Windows no aceptó la imagen como fondo' }
"#,
            &p,
            "",
        )
        .map(|_| ())
    })
    .await;
    #[cfg(not(windows))]
    {
        let _ = p;
        no_disponible()
    }
}

/// Crea «<nombre> - Acceso directo.lnk» junto al elemento y devuelve su ruta.
#[tauri::command]
pub async fn crear_acceso_directo(ruta: String) -> Res<String> {
    let p = ruta_valida(&ruta)?;
    if p.parent().is_none() {
        return Err("No se puede crear un acceso directo de una unidad aquí".into());
    }
    #[cfg(windows)]
    return bloqueante(move || {
        let lnk = ejecutar(
            r#"
$base = [IO.Path]::Combine($padre, $hoja + ' - Acceso directo')
$lnk = "$base.lnk"; $i = 2
while (Test-Path -LiteralPath $lnk) { $lnk = "$base ($i).lnk"; $i++ }
$s = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk)
$s.TargetPath = $r
$s.WorkingDirectory = $padre
$s.Save()
$lnk
"#,
            &p,
            "",
        )?;
        crate::invalidar(std::slice::from_ref(&lnk), None);
        Ok(lnk)
    })
    .await;
    #[cfg(not(windows))]
    {
        let _ = p;
        no_disponible()
    }
}

/// Opción del menú de Windows: `nombre` es el que hay que pedir y `texto` el que se muestra.
#[derive(serde::Serialize)]
pub struct OpcionWindows {
    nombre: String,
    texto: String,
}

/// Las opciones del menú contextual de Windows para la ruta, sin las que Hialo ya tiene.
#[tauri::command]
pub async fn opciones_windows(ruta: String) -> Res<Vec<OpcionWindows>> {
    let p = ruta_valida(&ruta)?;
    #[cfg(windows)]
    return bloqueante(move || {
        let salida = ejecutar("foreach ($v in $it.Verbs()) { if ($v.Name) { $v.Name } }", &p, "")?;
        let mut vistas = std::collections::HashSet::new();
        Ok(salida
            .lines()
            .map(str::trim)
            .filter(|n| !n.is_empty() && !repetida(n))
            .filter(|n| vistas.insert(sin_acelerador(n).to_lowercase()))
            .map(|n| OpcionWindows { nombre: n.to_string(), texto: sin_acelerador(n) })
            .collect())
    })
    .await;
    #[cfg(not(windows))]
    {
        let _ = p;
        no_disponible()
    }
}

/// Ejecuta una de las opciones que devolvió [`opciones_windows`].
#[tauri::command]
pub fn ejecutar_opcion_windows(ruta: String, nombre: String) -> Res<()> {
    let p = ruta_valida(&ruta)?;
    #[cfg(windows)]
    return lanzar(
        r#"
$v = $it.Verbs() | Where-Object { $_.Name -eq $env:HIALO_OPCION } | Select-Object -First 1
if (-not $v) { throw 'Esa opción ya no está disponible' }
$v.DoIt(); Esperar
"#,
        p,
        nombre,
    );
    #[cfg(not(windows))]
    {
        let _ = (p, nombre);
        no_disponible()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quita_la_tecla_de_acceso() {
        assert_eq!(sin_acelerador("&Abrir"), "Abrir");
        assert_eq!(sin_acelerador("Enviar &a"), "Enviar a");
        assert_eq!(sin_acelerador("Copiar && pegar"), "Copiar & pegar");
    }

    #[test]
    fn omite_lo_que_hialo_ya_tiene() {
        assert!(repetida("&Abrir"));
        assert!(repetida("Propie&dades"));
        assert!(repetida("A&brir con"));
        assert!(!repetida("Abrir &con Code Insiders"));
        assert!(!repetida("Compartir"));
    }

    #[test]
    fn solo_imagenes_como_fondo() {
        assert!(es_imagen_de_fondo(Path::new("C:\\fotos\\Playa.JPG")));
        assert!(es_imagen_de_fondo(Path::new("C:\\fotos\\a.webp")));
        assert!(!es_imagen_de_fondo(Path::new("C:\\docs\\a.pdf")));
        assert!(!es_imagen_de_fondo(Path::new("C:\\docs\\sin-extension")));
    }
}
