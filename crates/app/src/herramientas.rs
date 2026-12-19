//! Herramientas para desarrolladores: Git, limpieza de proyectos, «Abrir en mi editor» y la
//! terminal integrada.
//!
//! Ningún comando pasa por un intérprete con texto sin sanear: el editor se lanza con sus
//! argumentos por separado y, para que la terminal siga la carpeta, la ruta se cita según las reglas
//! de cada intérprete (o no se envía si no se puede citar con seguridad).

use crate::{bloqueante, texto, Estado, Res};
use hialo_core::cola::{Cola, Trabajo};
use hialo_core::config::Herramientas;
use hialo_core::control::Control;
use hialo_core::{git, proyectos};
use parking_lot::Mutex;
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use tauri::ipc::{Channel, Response};
use tauri::{AppHandle, Emitter, State};

fn ruta_absoluta(r: &str) -> Res<PathBuf> {
    let p = PathBuf::from(r);
    if !p.is_absolute() || p.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err(format!("Ruta no válida: {r}"));
    }
    Ok(p)
}

fn config(estado: &Estado) -> Herramientas {
    estado.config.lock().map(|c| c.herramientas.clone()).unwrap_or_default()
}

// ------------------------------------------------------------------------------------------- Git

#[tauri::command]
pub async fn estado_git(carpeta: String) -> Res<Option<git::EstadoGit>> {
    let c = ruta_absoluta(&carpeta)?;
    bloqueante(move || git::estado(&c).map_err(texto)).await
}

#[tauri::command]
pub async fn diff_git(ruta: String) -> Res<git::Diferencias> {
    let r = ruta_absoluta(&ruta)?;
    bloqueante(move || git::diferencias(&r).map_err(texto)).await
}

// ------------------------------------------------------------------------- limpieza de proyectos

#[derive(Default)]
pub struct EstadoProyectos {
    control: Mutex<Option<Arc<Control>>>,
}

#[derive(Serialize, Clone)]
pub struct AvanceProyectos {
    carpetas: u64,
    proyectos: u64,
}

#[tauri::command]
pub async fn proyecto_en(carpeta: String) -> Res<Option<proyectos::Proyecto>> {
    let c = ruta_absoluta(&carpeta)?;
    bloqueante(move || Ok(proyectos::detectar(&c))).await
}

#[tauri::command]
pub async fn buscar_proyectos(
    estado: State<'_, EstadoProyectos>,
    raiz: String,
    avance: Channel<AvanceProyectos>,
) -> Res<Vec<proyectos::Proyecto>> {
    let r = ruta_absoluta(&raiz)?;
    if !r.is_dir() {
        return Err(format!("No es una carpeta: {raiz}"));
    }
    let control = Arc::new(Control::new());
    if let Some(anterior) = estado.control.lock().replace(control.clone()) {
        anterior.cancelar();
    }
    bloqueante(move || {
        let progreso = Arc::new(proyectos::Progreso::default());
        let fin = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (p, f) = (progreso.clone(), fin.clone());
        let informe = std::thread::spawn(move || {
            while !f.load(Ordering::Relaxed) {
                let _ = avance
                    .send(AvanceProyectos { carpetas: p.carpetas.load(Ordering::Relaxed), proyectos: p.proyectos.load(Ordering::Relaxed) });
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        });
        let r = proyectos::buscar(&r, &control, &progreso);
        fin.store(true, Ordering::Relaxed);
        let _ = informe.join();
        r.map_err(texto)
    })
    .await
}

#[tauri::command]
pub fn cancelar_proyectos(estado: State<'_, EstadoProyectos>) {
    if let Some(c) = estado.control.lock().take() {
        c.cancelar();
    }
}

/// Envía a la papelera las carpetas elegidas, comprobando antes una por una que siguen siendo
/// regenerables. Devuelve el id de la tarea (se puede deshacer).
#[tauri::command]
pub async fn limpiar_proyectos(cola: State<'_, Arc<Cola>>, rutas: Vec<String>) -> Res<u64> {
    let cola = cola.inner().clone();
    bloqueante(move || {
        let mut validas = Vec::new();
        for r in &rutas {
            let p = ruta_absoluta(r)?;
            if !proyectos::es_limpiable(&p) {
                return Err(format!("«{r}» ya no parece una carpeta regenerable; no se limpió nada."));
            }
            validas.push(p);
        }
        if validas.is_empty() {
            return Err("No hay nada que limpiar".into());
        }
        crate::invalidar(&rutas, None);
        Ok(cola.encolar(Trabajo::Eliminar { rutas: validas }))
    })
    .await
}

// ------------------------------------------------------------------------------- abrir en editor

/// Un editor conocido: programa (como se guarda en la configuración y se busca en el PATH), nombre
/// visible y dónde suele instalarse en Windows (carpeta base y ruta del ejecutable dentro de ella).
struct Conocido {
    programa: &'static str,
    nombre: &'static str,
    instalado: &'static [(Base, &'static str)],
}

#[derive(Clone, Copy)]
enum Base {
    /// `%LOCALAPPDATA%\Programs`, donde instalan los instaladores «para el usuario».
    Programas,
    /// `%ProgramFiles%`.
    ArchivosPrograma,
}

/// Editores conocidos, en orden de preferencia.
const EDITORES: &[Conocido] = &[
    Conocido {
        programa: "code",
        nombre: "Visual Studio Code",
        instalado: &[(Base::Programas, r"Microsoft VS Code\Code.exe"), (Base::ArchivosPrograma, r"Microsoft VS Code\Code.exe")],
    },
    Conocido {
        programa: "antigravity-ide",
        nombre: "Antigravity IDE",
        instalado: &[(Base::Programas, r"Antigravity IDE\Antigravity IDE.exe")],
    },
    Conocido { programa: "antigravity", nombre: "Antigravity", instalado: &[(Base::Programas, r"Antigravity\Antigravity.exe")] },
    Conocido { programa: "cursor", nombre: "Cursor", instalado: &[(Base::Programas, r"cursor\Cursor.exe")] },
    Conocido { programa: "windsurf", nombre: "Windsurf", instalado: &[(Base::Programas, r"Windsurf\Windsurf.exe")] },
    Conocido { programa: "trae", nombre: "Trae", instalado: &[(Base::Programas, r"Trae\Trae.exe")] },
    Conocido {
        programa: "code-insiders",
        nombre: "VS Code Insiders",
        instalado: &[
            (Base::Programas, r"Microsoft VS Code Insiders\Code - Insiders.exe"),
            (Base::ArchivosPrograma, r"Microsoft VS Code Insiders\Code - Insiders.exe"),
        ],
    },
    Conocido {
        programa: "codium",
        nombre: "VSCodium",
        instalado: &[(Base::Programas, r"VSCodium\VSCodium.exe"), (Base::ArchivosPrograma, r"VSCodium\VSCodium.exe")],
    },
    Conocido { programa: "zed", nombre: "Zed", instalado: &[(Base::Programas, r"Zed\Zed.exe")] },
    Conocido {
        programa: "subl",
        nombre: "Sublime Text",
        instalado: &[
            (Base::ArchivosPrograma, r"Sublime Text\sublime_text.exe"),
            (Base::ArchivosPrograma, r"Sublime Text 3\sublime_text.exe"),
        ],
    },
    Conocido { programa: "notepad++", nombre: "Notepad++", instalado: &[(Base::ArchivosPrograma, r"Notepad++\notepad++.exe")] },
    Conocido { programa: "idea64", nombre: "IntelliJ IDEA", instalado: &[] },
    Conocido { programa: "idea", nombre: "IntelliJ IDEA", instalado: &[] },
    Conocido { programa: "gedit", nombre: "gedit", instalado: &[] },
    Conocido { programa: "kate", nombre: "Kate", instalado: &[] },
    Conocido { programa: "notepad", nombre: "Bloc de notas", instalado: &[] },
];

fn base(b: Base) -> Option<PathBuf> {
    match b {
        Base::Programas => std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Programs")),
        Base::ArchivosPrograma => std::env::var_os("ProgramFiles").map(PathBuf::from),
    }
}

/// Dónde está `programa`: primero su ejecutable en las carpetas de instalación conocidas (así se
/// encuentra aunque el instalador no lo haya añadido al PATH, y se lanza el `.exe` y no un script
/// `.cmd`), y si no, en el PATH.
fn localizar(programa: &str) -> Option<PathBuf> {
    let conocido = EDITORES.iter().find(|e| e.programa.eq_ignore_ascii_case(programa));
    if cfg!(windows) {
        if let Some(c) = conocido {
            let instalado = c.instalado.iter().filter_map(|(b, r)| Some(base(*b)?.join(r))).find(|p| p.is_file());
            if instalado.is_some() {
                return instalado;
            }
        }
    }
    buscar_programa(programa)
}

/// Busca un programa por nombre en el PATH. En Windows prueba las extensiones de PATHEXT (`code` es
/// en realidad `code.cmd`) y nunca el nombre sin extensión: junto a `code.cmd` hay un script de bash
/// llamado `code` que Windows no puede ejecutar. Una ruta completa se acepta si existe.
fn buscar_programa(nombre: &str) -> Option<PathBuf> {
    let p = Path::new(nombre);
    if p.is_absolute() {
        return p.is_file().then(|| p.to_path_buf());
    }
    if p.components().count() != 1 {
        return None;
    }
    let extensiones: Vec<String> = if cfg!(windows) {
        let pe = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        let mut v: Vec<String> = pe.split(';').filter(|e| !e.is_empty()).map(str::to_lowercase).collect();
        // «notepad.exe» escrito con su extensión también vale.
        if p.extension().is_some_and(|e| v.iter().any(|x| x.trim_start_matches('.').eq_ignore_ascii_case(&e.to_string_lossy()))) {
            v.insert(0, String::new());
        }
        v
    } else {
        vec![String::new()]
    };
    let path = std::env::var_os("PATH")?;
    buscar_en(std::env::split_paths(&path), nombre, &extensiones)
}

fn buscar_en(dirs: impl IntoIterator<Item = PathBuf>, nombre: &str, extensiones: &[String]) -> Option<PathBuf> {
    dirs.into_iter().find_map(|dir| extensiones.iter().map(|ext| dir.join(format!("{nombre}{ext}"))).find(|c| c.is_file()))
}

#[derive(Serialize)]
pub struct Editor {
    programa: String,
    nombre: String,
    ruta: String,
}

#[tauri::command]
pub async fn editores() -> Res<Vec<Editor>> {
    bloqueante(|| {
        let mut vistos = std::collections::HashSet::new();
        Ok(EDITORES
            .iter()
            .filter(|e| !(cfg!(windows) && matches!(e.programa, "gedit" | "kate")))
            .filter_map(|e| {
                let ruta = localizar(e.programa)?;
                // IntelliJ aparece una vez aunque estén idea e idea64.
                vistos.insert(e.nombre).then(|| Editor {
                    programa: e.programa.to_string(),
                    nombre: e.nombre.to_string(),
                    ruta: ruta.display().to_string(),
                })
            })
            .collect())
    })
    .await
}

/// Argumentos finales: `{ruta}` se sustituye dentro de cada argumento; si no aparece, la ruta va al
/// final. Nunca se unen en una sola cadena.
fn argumentos(plantilla: &[String], ruta: &Path) -> Vec<OsString> {
    let r = ruta.to_string_lossy();
    let mut puesta = false;
    let mut v: Vec<OsString> = plantilla
        .iter()
        .map(|a| {
            if a == "{ruta}" {
                puesta = true;
                ruta.as_os_str().to_os_string()
            } else if a.contains("{ruta}") {
                puesta = true;
                OsString::from(a.replace("{ruta}", &r))
            } else {
                OsString::from(a)
            }
        })
        .collect();
    if !puesta {
        v.push(ruta.as_os_str().to_os_string());
    }
    v
}

#[tauri::command]
pub async fn abrir_en_editor(estado: State<'_, Estado>, rutas: Vec<String>) -> Res<String> {
    let h = config(&estado);
    bloqueante(move || {
        let programa = if h.editor.trim().is_empty() {
            EDITORES
                .iter()
                .find_map(|e| localizar(e.programa))
                .ok_or("No se encontró ningún editor. Elige uno en Ajustes › Herramientas.")?
        } else {
            localizar(h.editor.trim())
                .ok_or_else(|| format!("No se encontró el editor «{}». Elige otro en Ajustes › Herramientas.", h.editor.trim()))?
        };
        for r in &rutas {
            let p = ruta_absoluta(r)?;
            if !p.exists() {
                return Err(format!("No existe: {r}"));
            }
            let mut c = std::process::Command::new(&programa);
            c.args(argumentos(&h.argumentos, &p))
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            if let Some(d) = if p.is_dir() { Some(p.as_path()) } else { p.parent() } {
                c.current_dir(d);
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                // Sin ventana de consola para los lanzadores .cmd (como el de VS Code).
                c.creation_flags(0x0800_0000);
            }
            c.spawn().map_err(|e| format!("No se pudo abrir el editor: {e}"))?;
        }
        Ok(nombre_visible(&programa))
    })
    .await
}

/// Nombre para el aviso «Abierto en …»: el del editor conocido si se reconoce el ejecutable.
fn nombre_visible(programa: &Path) -> String {
    let tallo = programa.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let archivo = programa.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    EDITORES
        .iter()
        .find(|e| {
            e.programa.eq_ignore_ascii_case(&tallo)
                || e.instalado.iter().any(|(_, r)| r.rsplit('\\').next().is_some_and(|f| f.eq_ignore_ascii_case(&archivo)))
        })
        .map(|e| e.nombre.to_string())
        .unwrap_or(tallo)
}

// ---------------------------------------------------------------------------- terminal integrada

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Interprete {
    PowerShell,
    Cmd,
    Posix,
    Fish,
    Otro,
}

impl Interprete {
    fn de(programa: &Path) -> Self {
        let n = programa.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        match n.as_str() {
            "pwsh" | "powershell" => Interprete::PowerShell,
            "cmd" => Interprete::Cmd,
            "bash" | "sh" | "zsh" | "dash" | "ksh" | "ash" => Interprete::Posix,
            "fish" => Interprete::Fish,
            _ => Interprete::Otro,
        }
    }
}

/// Orden para cambiar de carpeta, con la ruta citada para `i`. `None` si la ruta no se puede citar
/// con seguridad en ese intérprete (entonces la terminal no la sigue).
fn orden_cd(i: Interprete, ruta: &str) -> Option<String> {
    if ruta.chars().any(char::is_control) {
        return None;
    }
    Some(match i {
        // Las comillas simples de PowerShell no expanden nada; solo hay que doblar las comillas,
        // incluidas las tipográficas, que PowerShell también trata como comillas simples.
        Interprete::PowerShell => {
            let mut s = String::new();
            for c in ruta.chars() {
                if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
                    s.push(c);
                }
                s.push(c);
            }
            // Escape limpia lo que hubiera a medio escribir.
            format!("\u{1b}Set-Location -LiteralPath '{s}'\r")
        }
        // En cmd las comillas dobles no impiden expandir %VAR% ni !VAR!: esas rutas no se siguen.
        Interprete::Cmd => {
            if ruta.contains(['%', '!', '"', '^']) {
                return None;
            }
            format!("\u{1b}cd /d \"{ruta}\"\r")
        }
        Interprete::Posix => format!("\u{15}cd -- '{}'\r", ruta.replace('\'', "'\\''")),
        Interprete::Fish => format!("\u{15}cd '{}'\r", ruta.replace('\\', "\\\\").replace('\'', "\\'")),
        Interprete::Otro => return None,
    })
}

fn interprete_predeterminado(h: &Herramientas) -> Res<PathBuf> {
    if !h.terminal.trim().is_empty() {
        return buscar_programa(h.terminal.trim()).ok_or_else(|| format!("No se encontró el intérprete «{}»", h.terminal.trim()));
    }
    if cfg!(windows) {
        for p in ["pwsh", "powershell", "cmd"] {
            if let Some(r) = buscar_programa(p) {
                return Ok(r);
            }
        }
        Err("No se encontró PowerShell ni cmd".into())
    } else {
        let s = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
        buscar_programa(&s).or_else(|| buscar_programa("/bin/sh")).ok_or_else(|| "No se encontró un intérprete".into())
    }
}

struct Sesion {
    maestro: Box<dyn MasterPty + Send>,
    escritor: Box<dyn Write + Send>,
    hijo: Box<dyn Child + Send + Sync>,
    interprete: Interprete,
}

#[derive(Default)]
pub struct EstadoTerminal {
    sesiones: Mutex<HashMap<u32, Sesion>>,
    siguiente: AtomicU32,
}

#[derive(Serialize)]
pub struct Terminal {
    id: u32,
    interprete: String,
    /// Compilación de Windows, para que xterm.js redibuje igual que ConPTY (ver Terminal.tsx).
    windows: Option<u32>,
}

fn tamano(columnas: u16, filas: u16) -> PtySize {
    PtySize { rows: filas.clamp(2, 500), cols: columnas.clamp(10, 1000), pixel_width: 0, pixel_height: 0 }
}

/// Abre una terminal en `carpeta`. La salida llega en bruto por `salida`; al terminar el intérprete
/// se emite `terminal-fin` con el id.
#[tauri::command]
pub fn abrir_terminal(
    app: AppHandle,
    estado: State<'_, Estado>,
    terminales: State<'_, EstadoTerminal>,
    carpeta: String,
    columnas: u16,
    filas: u16,
    salida: Channel<Response>,
) -> Res<Terminal> {
    let dir = ruta_absoluta(&carpeta)?;
    let programa = interprete_predeterminado(&config(&estado))?;
    let par = native_pty_system().openpty(tamano(columnas, filas)).map_err(texto)?;
    let mut cmd = CommandBuilder::new(&programa);
    if dir.is_dir() {
        cmd.cwd(&dir);
    }
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    cmd.env("TERM_PROGRAM", "Hialo");
    if Interprete::de(&programa) == Interprete::PowerShell {
        cmd.arg("-NoLogo");
    }
    let hijo = par.slave.spawn_command(cmd).map_err(|e| format!("No se pudo iniciar la terminal: {e}"))?;
    drop(par.slave);
    let mut lector = par.master.try_clone_reader().map_err(texto)?;
    let escritor = par.master.take_writer().map_err(texto)?;
    let id = terminales.siguiente.fetch_add(1, Ordering::Relaxed) + 1;
    std::thread::Builder::new()
        .name(format!("terminal-{id}"))
        .spawn(move || {
            let mut buf = vec![0u8; 16 * 1024];
            loop {
                match lector.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if salida.send(Response::new(buf[..n].to_vec())).is_err() {
                            break;
                        }
                    }
                }
            }
            let _ = app.emit("terminal-fin", id);
        })
        .map_err(texto)?;
    let interprete = Interprete::de(&programa);
    tracing::info!(id, programa = %programa.display(), "terminal abierta");
    terminales.sesiones.lock().insert(id, Sesion { maestro: par.master, escritor, hijo, interprete });
    Ok(Terminal {
        id,
        interprete: programa.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        windows: hialo_platform::compilacion_windows(),
    })
}

#[tauri::command]
pub fn escribir_terminal(terminales: State<'_, EstadoTerminal>, id: u32, datos: String) -> Res<()> {
    let mut s = terminales.sesiones.lock();
    let t = s.get_mut(&id).ok_or("La terminal ya no existe")?;
    t.escritor.write_all(datos.as_bytes()).and_then(|_| t.escritor.flush()).map_err(texto)
}

#[tauri::command]
pub fn redimensionar_terminal(terminales: State<'_, EstadoTerminal>, id: u32, columnas: u16, filas: u16) -> Res<()> {
    let s = terminales.sesiones.lock();
    let t = s.get(&id).ok_or("La terminal ya no existe")?;
    t.maestro.resize(tamano(columnas, filas)).map_err(texto)
}

#[tauri::command]
pub fn cerrar_terminal(terminales: State<'_, EstadoTerminal>, id: u32) {
    if let Some(mut t) = terminales.sesiones.lock().remove(&id) {
        let _ = t.hijo.kill();
    }
}

/// Resultado de pedir a la terminal que siga una carpeta.
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Seguir {
    Hecho,
    /// Hay un programa en marcha: escribir en él podría tener efectos inesperados.
    Ocupada,
    /// La ruta no se puede citar con seguridad en este intérprete.
    NoCitable,
}

#[tauri::command]
pub async fn terminal_ir(terminales: State<'_, EstadoTerminal>, id: u32, carpeta: String) -> Res<Seguir> {
    let dir = ruta_absoluta(&carpeta)?;
    if !dir.is_dir() {
        return Err(format!("No es una carpeta: {carpeta}"));
    }
    let (pid, interprete) = {
        let s = terminales.sesiones.lock();
        let t = s.get(&id).ok_or("La terminal ya no existe")?;
        (t.hijo.process_id(), t.interprete)
    };
    let Some(orden) = orden_cd(interprete, &carpeta) else { return Ok(Seguir::NoCitable) };
    let ocupada = match pid {
        Some(p) => bloqueante(move || Ok(hialo_platform::procesos_hijos(p) > 0)).await?,
        None => true,
    };
    if ocupada {
        return Ok(Seguir::Ocupada);
    }
    let mut s = terminales.sesiones.lock();
    let t = s.get_mut(&id).ok_or("La terminal ya no existe")?;
    t.escritor.write_all(orden.as_bytes()).and_then(|_| t.escritor.flush()).map_err(texto)?;
    Ok(Seguir::Hecho)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn citas_por_interprete() {
        assert_eq!(orden_cd(Interprete::Posix, "/tmp/it's").unwrap(), "\u{15}cd -- '/tmp/it'\\''s'\r");
        assert_eq!(orden_cd(Interprete::PowerShell, r"C:\a'b’c").unwrap(), "\u{1b}Set-Location -LiteralPath 'C:\\a''b’’c'\r");
        assert_eq!(orden_cd(Interprete::Cmd, r"C:\Mis cosas & más").unwrap(), "\u{1b}cd /d \"C:\\Mis cosas & más\"\r");
        assert_eq!(orden_cd(Interprete::Cmd, r"C:\%PATH%"), None);
        assert_eq!(orden_cd(Interprete::Fish, r"/a\b'c").unwrap(), "\u{15}cd '/a\\\\b\\'c'\r");
        assert_eq!(orden_cd(Interprete::Posix, "/tmp/a\nrm -rf ~"), None);
        assert_eq!(orden_cd(Interprete::Otro, "/tmp"), None);
    }

    #[test]
    fn no_elige_el_script_sin_extension() {
        let d = tempfile::tempdir().unwrap();
        // Como en la carpeta bin de VS Code: un script de bash «code» y el lanzador «code.cmd».
        std::fs::write(d.path().join("code"), "#!/usr/bin/env sh").unwrap();
        std::fs::write(d.path().join("code.cmd"), "@echo off").unwrap();
        let ext = [".exe".to_string(), ".cmd".to_string()];
        assert_eq!(buscar_en([d.path().to_path_buf()], "code", &ext), Some(d.path().join("code.cmd")));
        assert_eq!(buscar_en([d.path().to_path_buf()], "zed", &ext), None);
    }

    #[test]
    #[cfg(windows)]
    fn nombre_del_editor_por_su_ejecutable() {
        assert_eq!(nombre_visible(Path::new(r"C:\x\Antigravity IDE\Antigravity IDE.exe")), "Antigravity IDE");
        assert_eq!(nombre_visible(Path::new(r"C:\x\bin\code.cmd")), "Visual Studio Code");
        assert_eq!(nombre_visible(Path::new(r"C:\x\raro.exe")), "raro");
    }

    #[test]
    fn argumentos_del_editor() {
        let p = Path::new("/x/mi archivo.txt");
        let a = argumentos(&["--goto".into(), "{ruta}:1".into()], p);
        assert_eq!(a, vec![OsString::from("--goto"), OsString::from("/x/mi archivo.txt:1")]);
        let b = argumentos(&["-n".into()], p);
        assert_eq!(b, vec![OsString::from("-n"), OsString::from("/x/mi archivo.txt")]);
    }

    #[test]
    fn rutas_relativas_o_con_puntos_se_rechazan() {
        assert!(ruta_absoluta("relativa").is_err());
        assert!(ruta_absoluta("/a/../b").is_err());
        assert!(ruta_absoluta("/a/b").is_ok() || cfg!(windows));
    }
}
