//! Fase 6: historial de versiones, bóveda cifrada y sincronización con un disco externo.
//!
//! Las contraseñas llegan de la interfaz, se envuelven en `Zeroizing` en cuanto entran y nunca se
//! registran. Las bóvedas abiertas se cierran solas tras 10 minutos sin uso.

use crate::{bloqueante, invalidar, texto, Res};
use hialo_core::boveda::{self, Boveda, Elemento};
use hialo_core::cola::{Cola, Trabajo};
use hialo_core::control::Control;
use hialo_core::operaciones;
use hialo_core::organizacion::Organizacion;
use hialo_core::sincronizacion::{self, Perfil, Plan, Resumen};
use hialo_core::versiones::{self, CarpetaVersionada, Version, Versiones};
use notify::{RecursiveMode, Watcher};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State};
use zeroize::Zeroizing;

fn ruta(r: &str) -> Res<PathBuf> {
    let p = PathBuf::from(r);
    if !p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return Err(format!("Ruta no válida: {r}"));
    }
    Ok(p)
}

// ------------------------------------------------------------------------------------- versiones

pub struct EstadoVersiones {
    pub alm: Option<Arc<Versiones>>,
    vigilante: Mutex<Option<notify::RecommendedWatcher>>,
    pendientes: Arc<Mutex<HashMap<PathBuf, Instant>>>,
}

impl EstadoVersiones {
    pub fn new(alm: Option<Arc<Versiones>>) -> Self {
        Self { alm, vigilante: Mutex::new(None), pendientes: Arc::default() }
    }
}

fn alm(e: &EstadoVersiones) -> Res<Arc<Versiones>> {
    e.alm.clone().ok_or_else(|| "El historial de versiones no está disponible".to_string())
}

/// Vigila las carpetas versionadas y guarda cada archivo 2 s después de su último cambio (así no
/// se guarda a medio escribir). También poda las versiones antiguas cada 6 horas.
pub fn iniciar_versiones(estado: &EstadoVersiones) {
    let Some(a) = estado.alm.clone() else { return };
    reconfigurar(estado);
    let pendientes = estado.pendientes.clone();
    std::thread::spawn(move || {
        let mut ultima_poda = Instant::now() - Duration::from_secs(6 * 3600 - 60);
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let listas: Vec<PathBuf> = {
                let mut p = pendientes.lock();
                let l: Vec<PathBuf> = p.iter().filter(|(_, t)| t.elapsed() >= Duration::from_secs(2)).map(|(r, _)| r.clone()).collect();
                for r in &l {
                    p.remove(r);
                }
                l
            };
            for r in listas {
                if let Err(e) = a.guardar(&r) {
                    tracing::debug!(error = %e, "no se pudo guardar una versión");
                }
            }
            if ultima_poda.elapsed() >= Duration::from_secs(6 * 3600) {
                ultima_poda = Instant::now();
                match a.podar() {
                    Ok(n) if n > 0 => tracing::info!(versiones = n, "versiones antiguas borradas"),
                    Err(e) => tracing::warn!(error = %e, "no se pudieron podar las versiones"),
                    _ => {}
                }
            }
        }
    });
}

fn reconfigurar(estado: &EstadoVersiones) {
    let Some(a) = estado.alm.clone() else { return };
    let carpetas = a.carpetas().unwrap_or_default();
    let mut actual = estado.vigilante.lock();
    *actual = None;
    if carpetas.is_empty() {
        return;
    }
    let pendientes = estado.pendientes.clone();
    let vigilante = notify::recommended_watcher(move |ev: notify::Result<notify::Event>| {
        let Ok(ev) = ev else { return };
        if matches!(ev.kind, notify::EventKind::Create(_) | notify::EventKind::Modify(_)) {
            let mut p = pendientes.lock();
            for r in ev.paths {
                if !versiones::excluido(&r) {
                    p.insert(r, Instant::now());
                }
            }
        }
    });
    let Ok(mut v) = vigilante else { return };
    for c in &carpetas {
        if let Err(e) = v.watch(Path::new(&c.ruta), RecursiveMode::Recursive) {
            tracing::warn!(error = %e, carpeta = %c.ruta, "no se puede vigilar la carpeta versionada");
        }
    }
    *actual = Some(v);
}

#[derive(Serialize, Clone)]
pub struct AvanceVersiones {
    archivos: u64,
    guardados: u64,
}

#[tauri::command]
pub fn carpetas_versionadas(estado: State<'_, EstadoVersiones>) -> Res<Vec<CarpetaVersionada>> {
    alm(&estado)?.carpetas().map_err(texto)
}

#[tauri::command]
pub async fn activar_versiones(app: AppHandle, carpeta: String, dias: u32, max_mb: u64, avance: Channel<AvanceVersiones>) -> Res<()> {
    let c = ruta(&carpeta)?;
    let a = alm(&app.state::<EstadoVersiones>())?;
    bloqueante(move || {
        a.activar(&c, dias, max_mb.saturating_mul(1024 * 1024)).map_err(texto)?;
        let progreso = Arc::new(versiones::Progreso::default());
        let fin = Arc::new(AtomicBool::new(false));
        let (p, f) = (progreso.clone(), fin.clone());
        let informe = std::thread::spawn(move || {
            while !f.load(Ordering::Relaxed) {
                let _ = avance
                    .send(AvanceVersiones { archivos: p.archivos.load(Ordering::Relaxed), guardados: p.guardados.load(Ordering::Relaxed) });
                std::thread::sleep(Duration::from_millis(250));
            }
        });
        let r = a.instantanea(&c, &Control::new(), &progreso);
        fin.store(true, Ordering::Relaxed);
        let _ = informe.join();
        r.map_err(texto)
    })
    .await?;
    reconfigurar(&app.state::<EstadoVersiones>());
    Ok(())
}

#[tauri::command]
pub async fn desactivar_versiones(app: AppHandle, carpeta: String, borrar: bool) -> Res<()> {
    let a = alm(&app.state::<EstadoVersiones>())?;
    bloqueante(move || a.desactivar(Path::new(&carpeta), borrar).map_err(texto)).await?;
    reconfigurar(&app.state::<EstadoVersiones>());
    Ok(())
}

#[tauri::command]
pub async fn versiones_de(estado: State<'_, EstadoVersiones>, ruta: String) -> Res<Vec<Version>> {
    let a = alm(&estado)?;
    bloqueante(move || a.versiones_de(Path::new(&ruta)).map_err(texto)).await
}

#[tauri::command]
pub async fn versiones_eliminadas(estado: State<'_, EstadoVersiones>, carpeta: String) -> Res<Vec<Version>> {
    let a = alm(&estado)?;
    bloqueante(move || a.eliminados(Path::new(&carpeta)).map_err(texto)).await
}

#[derive(Serialize)]
pub struct TextoVersion {
    texto: String,
    binario: bool,
    truncado: bool,
}

const MAX_TEXTO: usize = 512 * 1024;

#[tauri::command]
pub async fn texto_version(estado: State<'_, EstadoVersiones>, id: i64) -> Res<TextoVersion> {
    let a = alm(&estado)?;
    bloqueante(move || {
        let b = a.leer(id, MAX_TEXTO + 1).map_err(texto)?;
        let truncado = b.len() > MAX_TEXTO;
        let b = &b[..b.len().min(MAX_TEXTO)];
        let binario = b.iter().take(8000).any(|&x| x == 0);
        Ok(TextoVersion { texto: if binario { String::new() } else { String::from_utf8_lossy(b).into_owned() }, binario, truncado })
    })
    .await
}

#[tauri::command]
pub async fn restaurar_version(estado: State<'_, EstadoVersiones>, id: i64, como_copia: bool) -> Res<String> {
    let a = alm(&estado)?;
    bloqueante(move || {
        let r = a.restaurar(id, como_copia).map_err(texto)?;
        let t = r.display().to_string();
        invalidar(std::slice::from_ref(&t), None);
        Ok(t)
    })
    .await
}

// ---------------------------------------------------------------------------------------- bóveda

#[derive(Default)]
pub struct EstadoBovedas {
    abiertas: Mutex<HashMap<String, (Boveda, Instant)>>,
}

const INACTIVIDAD: Duration = Duration::from_secs(10 * 60);

/// Cierra las bóvedas que llevan 10 minutos sin usarse (la clave se borra de la memoria).
pub fn iniciar_bovedas(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(30));
        let cerradas: Vec<String> = {
            let e = app.state::<EstadoBovedas>();
            let mut a = e.abiertas.lock();
            let viejas: Vec<String> = a.iter().filter(|(_, (_, t))| t.elapsed() >= INACTIVIDAD).map(|(k, _)| k.clone()).collect();
            for k in &viejas {
                a.remove(k);
            }
            viejas
        };
        for c in cerradas {
            tracing::info!("bóveda cerrada por inactividad");
            let _ = app.emit("boveda-cerrada", c);
        }
    });
}

fn con_boveda<T>(estado: &EstadoBovedas, dir: &str, f: impl FnOnce(&mut Boveda) -> Res<T>) -> Res<T> {
    let mut a = estado.abiertas.lock();
    let (b, t) = a.get_mut(dir).ok_or("La bóveda está cerrada. Ábrela con su contraseña.")?;
    *t = Instant::now();
    f(b)
}

#[derive(Serialize)]
pub struct Contenido {
    elementos: Vec<Elemento>,
    papelera: Vec<Elemento>,
}

fn contenido(b: &Boveda) -> Contenido {
    Contenido { elementos: b.elementos(), papelera: b.papelera() }
}

#[tauri::command]
pub fn es_boveda(ruta: String) -> bool {
    boveda::es_boveda(Path::new(&ruta))
}

#[tauri::command]
pub fn boveda_abierta(estado: State<'_, EstadoBovedas>, ruta: String) -> bool {
    estado.abiertas.lock().contains_key(&ruta)
}

#[tauri::command]
pub async fn crear_boveda(app: AppHandle, carpeta: String, nombre: String, contrasena: String) -> Res<String> {
    let contrasena = Zeroizing::new(contrasena);
    let padre = ruta(&carpeta)?;
    operaciones::validar_nombre(&nombre).map_err(texto)?;
    let dir = padre.join(format!("{nombre}.{}", boveda::EXTENSION));
    let b = bloqueante(move || Boveda::crear(&dir, &contrasena).map_err(texto)).await?;
    let clave = b.dir().display().to_string();
    invalidar(std::slice::from_ref(&clave), None);
    app.state::<EstadoBovedas>().abiertas.lock().insert(clave.clone(), (b, Instant::now()));
    Ok(clave)
}

#[tauri::command]
pub async fn abrir_boveda(app: AppHandle, ruta: String, contrasena: String) -> Res<Contenido> {
    let contrasena = Zeroizing::new(contrasena);
    let dir = self::ruta(&ruta)?;
    let b = bloqueante(move || Boveda::abrir(&dir, &contrasena).map_err(texto)).await?;
    let c = contenido(&b);
    app.state::<EstadoBovedas>().abiertas.lock().insert(ruta, (b, Instant::now()));
    Ok(c)
}

#[tauri::command]
pub fn cerrar_boveda(estado: State<'_, EstadoBovedas>, ruta: String) {
    estado.abiertas.lock().remove(&ruta);
}

#[tauri::command]
pub fn contenido_boveda(estado: State<'_, EstadoBovedas>, ruta: String) -> Res<Contenido> {
    con_boveda(&estado, &ruta, |b| Ok(contenido(b)))
}

#[derive(Serialize, Clone)]
pub struct AvanceBoveda {
    hechos: u64,
    total: u64,
    actual: String,
}

/// Archivos a agregar: (ruta en disco, ruta dentro de la bóveda). Las carpetas se recorren.
fn a_agregar(rutas: &[PathBuf]) -> Vec<(PathBuf, String)> {
    let mut v = Vec::new();
    for r in rutas {
        let base = r.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if r.is_dir() {
            let mut pila = vec![(r.clone(), base)];
            while let Some((d, rel)) = pila.pop() {
                for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                    let Ok(ft) = e.file_type() else { continue };
                    let n = format!("{rel}/{}", e.file_name().to_string_lossy());
                    if ft.is_dir() {
                        pila.push((e.path(), n));
                    } else if ft.is_file() {
                        v.push((e.path(), n));
                    }
                }
            }
        } else if r.is_file() {
            v.push((r.clone(), base));
        }
    }
    v
}

/// Cifra archivos y carpetas dentro de la bóveda. Con `quitar_originales`, cuando todo se cifró y
/// verificó, los originales van a la papelera del sistema por la cola (se puede deshacer).
#[tauri::command]
pub async fn agregar_a_boveda(
    app: AppHandle,
    ruta: String,
    rutas: Vec<String>,
    quitar_originales: bool,
    avance: Channel<AvanceBoveda>,
) -> Res<Contenido> {
    let origenes: Vec<PathBuf> = rutas.iter().map(|r| self::ruta(r)).collect::<Res<_>>()?;
    let dir = self::ruta(&ruta)?;
    if origenes.iter().any(|o| dir.starts_with(o) || o.starts_with(&dir)) {
        return Err("No se puede meter la bóveda dentro de sí misma".into());
    }
    let a2 = app.clone();
    let c = bloqueante(move || {
        let archivos = a_agregar(&origenes);
        let total = archivos.len() as u64;
        let estado = a2.state::<EstadoBovedas>();
        for (i, (f, interna)) in archivos.iter().enumerate() {
            let _ = avance.send(AvanceBoveda { hechos: i as u64, total, actual: interna.clone() });
            con_boveda(&estado, &ruta, |b| b.agregar(f, interna, &Control::new()).map(|_| ()).map_err(texto))?;
        }
        let _ = avance.send(AvanceBoveda { hechos: total, total, actual: String::new() });
        if quitar_originales && !origenes.is_empty() {
            // El historial guardaría copias sin cifrar de lo que el usuario quiere proteger.
            if let Some(v) = a2.state::<EstadoVersiones>().alm.clone() {
                if let Err(e) = v.olvidar(&origenes) {
                    tracing::warn!("no se pudo borrar del historial lo cifrado: {e}");
                }
            }
            a2.state::<Arc<Cola>>().encolar(Trabajo::Eliminar { rutas: origenes });
        }
        con_boveda(&estado, &ruta, |b| Ok(contenido(b)))
    })
    .await?;
    Ok(c)
}

#[tauri::command]
pub async fn extraer_de_boveda(app: AppHandle, ruta: String, ids: Vec<String>, destino: String) -> Res<Vec<String>> {
    let d = self::ruta(&destino)?;
    bloqueante(move || {
        let estado = app.state::<EstadoBovedas>();
        let mut hechos = Vec::new();
        for id in &ids {
            let p = con_boveda(&estado, &ruta, |b| b.extraer(id, &d, &Control::new()).map_err(texto))?;
            hechos.push(p.display().to_string());
        }
        invalidar(&[destino], None);
        Ok(hechos)
    })
    .await
}

#[tauri::command]
pub fn quitar_de_boveda(estado: State<'_, EstadoBovedas>, ruta: String, ids: Vec<String>) -> Res<Contenido> {
    con_boveda(&estado, &ruta, |b| {
        b.quitar(&ids).map_err(texto)?;
        Ok(contenido(b))
    })
}

#[tauri::command]
pub fn recuperar_en_boveda(estado: State<'_, EstadoBovedas>, ruta: String, ids: Vec<String>) -> Res<Contenido> {
    con_boveda(&estado, &ruta, |b| {
        b.recuperar(&ids).map_err(texto)?;
        Ok(contenido(b))
    })
}

#[tauri::command]
pub fn vaciar_papelera_boveda(estado: State<'_, EstadoBovedas>, ruta: String) -> Res<Contenido> {
    con_boveda(&estado, &ruta, |b| {
        b.vaciar_papelera().map_err(texto)?;
        Ok(contenido(b))
    })
}

#[tauri::command]
pub async fn cambiar_contrasena_boveda(app: AppHandle, ruta: String, actual: String, nueva: String) -> Res<()> {
    let (actual, nueva) = (Zeroizing::new(actual), Zeroizing::new(nueva));
    bloqueante(move || con_boveda(&app.state::<EstadoBovedas>(), &ruta, |b| b.cambiar_contrasena(&actual, &nueva).map_err(texto))).await
}

// ------------------------------------------------------------------------------- sincronización

fn org(app: &AppHandle) -> Res<Arc<Organizacion>> {
    app.state::<crate::organizar::EstadoOrg>().bd.clone().ok_or_else(|| "La base de datos local no está disponible".to_string())
}

#[tauri::command]
pub fn sincronizaciones(app: AppHandle) -> Res<Vec<Perfil>> {
    Ok(org(&app)?.sincronizaciones().map_err(texto)?.iter().filter_map(|t| serde_json::from_str(t).ok()).collect())
}

#[tauri::command]
pub fn guardar_sincronizacion(app: AppHandle, perfil: Perfil) -> Res<()> {
    sincronizacion::validar(&perfil).map_err(texto)?;
    let t = serde_json::to_string(&perfil).map_err(texto)?;
    org(&app)?.guardar_sincronizacion(&perfil.id, &t).map_err(texto)
}

#[tauri::command]
pub fn borrar_sincronizacion(app: AppHandle, id: String) -> Res<()> {
    org(&app)?.borrar_sincronizacion(&id).map_err(texto)
}

#[tauri::command]
pub async fn planificar_sincronizacion(perfil: Perfil) -> Res<Plan> {
    bloqueante(move || sincronizacion::planificar(&perfil, &Control::new()).map_err(texto)).await
}

#[tauri::command]
pub async fn ejecutar_sincronizacion(perfil: Perfil, elegidas: Vec<String>, avance: Channel<AvanceBoveda>) -> Res<Resumen> {
    bloqueante(move || {
        let elegidas: HashSet<String> = elegidas.into_iter().collect();
        let ultimo = Mutex::new(Instant::now() - Duration::from_secs(1));
        let r = sincronizacion::ejecutar(&perfil, &elegidas, &Control::new(), &|hechos, total, actual| {
            let mut u = ultimo.lock();
            if u.elapsed() >= Duration::from_millis(150) || hechos == total {
                *u = Instant::now();
                let _ = avance.send(AvanceBoveda { hechos, total, actual: actual.to_string() });
            }
        })
        .map_err(texto)?;
        // Respaldos de más de 30 días: se borran para no llenar el disco externo.
        if let Err(e) = sincronizacion::podar_respaldos(Path::new(&perfil.destino), 30) {
            tracing::warn!(error = %e, "no se pudieron podar los respaldos de sincronización");
        }
        invalidar(std::slice::from_ref(&perfil.destino), None);
        Ok(r)
    })
    .await
}
