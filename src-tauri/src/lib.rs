mod fs_ops;

use fs_ops::{Acceso, Entrada, Unidad};
#[cfg(windows)]
use tauri::Manager;

type Res<T> = Result<T, String>;

fn e<T>(r: std::io::Result<T>) -> Res<T> {
    r.map_err(|x| x.to_string())
}

#[tauri::command]
fn listar_dir(ruta: String) -> Res<Vec<Entrada>> {
    e(fs_ops::listar(&ruta))
}

#[tauri::command]
fn buscar(ruta: String, consulta: String) -> Vec<Entrada> {
    fs_ops::buscar(&ruta, &consulta, 500)
}

#[tauri::command]
fn unidades() -> Vec<Unidad> {
    fs_ops::unidades()
}

#[tauri::command]
fn accesos_rapidos() -> Vec<Acceso> {
    fs_ops::accesos_rapidos()
}

#[tauri::command]
fn carpeta_padre(ruta: String) -> Option<String> {
    std::path::Path::new(&ruta).parent().map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
fn abrir(ruta: String) -> Res<()> {
    open::that(ruta).map_err(|x| x.to_string())
}

#[tauri::command]
fn copiar(origenes: Vec<String>, destino: String) -> Res<()> {
    e(fs_ops::copiar(&origenes, &destino))
}

#[tauri::command]
fn mover(origenes: Vec<String>, destino: String) -> Res<()> {
    e(fs_ops::mover(&origenes, &destino))
}

#[tauri::command]
fn renombrar(ruta: String, nuevo: String) -> Res<String> {
    e(fs_ops::renombrar(&ruta, &nuevo))
}

#[tauri::command]
fn crear_carpeta(dir: String, nombre: String) -> Res<String> {
    e(fs_ops::crear_carpeta(&dir, &nombre))
}

#[tauri::command]
fn leer_texto(ruta: String) -> Res<String> {
    e(fs_ops::leer_texto(&ruta, 64 * 1024))
}

#[tauri::command]
fn eliminar(rutas: Vec<String>) -> Res<()> {
    fs_ops::a_papelera(&rutas)
}

/// Aplica el material translúcido de la ventana. Solo tiene efecto en Windows 10/11.
#[tauri::command]
#[allow(unused_variables)]
fn aplicar_efecto(ventana: tauri::WebviewWindow, efecto: String) -> Res<bool> {
    #[cfg(windows)]
    {
        use window_vibrancy::*;
        let _ = clear_mica(&ventana);
        let _ = clear_acrylic(&ventana);
        let _ = clear_tabbed(&ventana);
        let r = match efecto.as_str() {
            "mica" => apply_mica(&ventana, Some(true)),
            "tabbed" => apply_tabbed(&ventana, Some(true)),
            "acrylic" => apply_acrylic(&ventana, Some((18, 18, 24, 90))),
            _ => Ok(()),
        };
        return r.map(|_| true).map_err(|x| x.to_string());
    }
    #[cfg(not(windows))]
    Ok(false)
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            #[cfg(windows)]
            if let Some(w) = app.get_webview_window("main") {
                let _ = window_vibrancy::apply_mica(&w, Some(true));
            }
            let _ = app;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            listar_dir, buscar, unidades, accesos_rapidos, carpeta_padre, abrir,
            copiar, mover, renombrar, crear_carpeta, eliminar, leer_texto, aplicar_efecto
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar la aplicación");
}
