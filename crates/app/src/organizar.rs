//! Comandos de organización (fase 4): etiquetas y colecciones, espacios de trabajo, reglas,
//! duplicados y renombrado masivo. La lógica está en `hialo-core`; aquí solo se traduce.

use crate::{bloqueante, invalidar, texto, Res};
use hialo_core::cola::{Cola, Trabajo};
use hialo_core::control::Control;
use hialo_core::historial::Accion;
use hialo_core::organizacion::{Clase, Marca, Organizacion};
use hialo_core::reglas::{self, AccionRegla, Paso, Regla};
use hialo_core::{duplicados, renombrado};
use hialo_indexer::servicio::Servicio;
use notify::{RecursiveMode, Watcher};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

/// Estado de la organización. `bd` es `None` si no se pudo abrir la base (se informa al usarla).
pub struct EstadoOrg {
    pub bd: Option<Arc<Organizacion>>,
    duplicados: Mutex<Option<Arc<Control>>>,
    automaticas: Mutex<Option<notify::RecommendedWatcher>>,
}

impl EstadoOrg {
    pub fn new(bd: Option<Arc<Organizacion>>) -> Self {
        Self { bd, duplicados: Mutex::new(None), automaticas: Mutex::new(None) }
    }
}

fn bd(e: &EstadoOrg) -> Res<Arc<Organizacion>> {
    e.bd.clone().ok_or_else(|| "La base de datos de organización no está disponible".to_string())
}

fn rutas(v: &[String]) -> Vec<PathBuf> {
    v.iter().map(PathBuf::from).collect()
}

// ---------------------------------------------------------------------- marcas

#[tauri::command]
pub async fn marcas(estado: State<'_, EstadoOrg>) -> Res<Vec<Marca>> {
    let o = bd(&estado)?;
    bloqueante(move || o.marcas().map_err(texto)).await
}

#[tauri::command]
pub fn crear_marca(estado: State<'_, EstadoOrg>, nombre: String, color: String, clase: Clase) -> Res<i64> {
    bd(&estado)?.crear_marca(&nombre, &color, clase).map_err(texto)
}

#[tauri::command]
pub fn editar_marca(estado: State<'_, EstadoOrg>, id: i64, nombre: String, color: String) -> Res<()> {
    bd(&estado)?.editar_marca(id, &nombre, &color).map_err(texto)
}

#[tauri::command]
pub fn borrar_marca(estado: State<'_, EstadoOrg>, id: i64) -> Res<()> {
    bd(&estado)?.borrar_marca(id).map_err(texto)
}

#[tauri::command]
pub async fn marcar(estado: State<'_, EstadoOrg>, rutas: Vec<String>, marca: i64, poner: bool) -> Res<()> {
    let o = bd(&estado)?;
    bloqueante(move || o.marcar(&self::rutas(&rutas), marca, poner).map_err(texto)).await
}

#[tauri::command]
pub async fn rutas_marca(estado: State<'_, EstadoOrg>, marca: i64) -> Res<Vec<String>> {
    let o = bd(&estado)?;
    bloqueante(move || o.rutas_de(marca).map_err(texto)).await
}

#[tauri::command]
pub async fn marcas_en(estado: State<'_, EstadoOrg>, carpeta: String) -> Res<HashMap<String, Vec<i64>>> {
    let o = bd(&estado)?;
    bloqueante(move || o.marcas_en(Path::new(&carpeta)).map_err(texto)).await
}

#[tauri::command]
pub async fn marcas_de(estado: State<'_, EstadoOrg>, rutas: Vec<String>) -> Res<HashMap<String, Vec<i64>>> {
    let o = bd(&estado)?;
    bloqueante(move || o.marcas_de(&rutas).map_err(texto)).await
}

/// Al arrancar: vuelve a encontrar los archivos marcados que otro programa movió, buscando por nombre
/// en el índice y comprobando el identificador estable.
pub fn reconciliar(o: &Organizacion, servicio: &Servicio) {
    let Ok(perdidos) = o.perdidos() else { return };
    let mut n = 0;
    for (ruta, id) in perdidos {
        let (Some(id), Some(nombre)) = (id, Path::new(&ruta).file_name().map(|x| x.to_string_lossy().into_owned())) else { continue };
        let candidatas: Vec<PathBuf> =
            servicio.buscar(&nombre, 200, None).into_iter().filter(|h| h.nombre == nombre).map(|h| PathBuf::from(h.ruta)).collect();
        if let Ok(Some(_)) = o.reubicar(&ruta, &id, &candidatas) {
            n += 1;
        }
    }
    if n > 0 {
        tracing::info!(reubicados = n, "etiquetas de archivos movidos por otros programas");
    }
}

// ------------------------------------------------------------------- espacios

#[derive(Serialize)]
pub struct Espacio {
    nombre: String,
    datos: String,
    actualizado: u64,
}

#[tauri::command]
pub fn espacios(estado: State<'_, EstadoOrg>) -> Res<Vec<Espacio>> {
    let v = bd(&estado)?.espacios().map_err(texto)?;
    Ok(v.into_iter().map(|(nombre, datos, actualizado)| Espacio { nombre, datos, actualizado }).collect())
}

#[tauri::command]
pub fn guardar_espacio(estado: State<'_, EstadoOrg>, nombre: String, datos: String) -> Res<()> {
    // Los datos son la disposición de la ventana en JSON; se comprueba que lo sean y que no sean enormes.
    if datos.len() > 512 * 1024 || serde_json::from_str::<serde_json::Value>(&datos).is_err() {
        return Err("Datos de espacio no válidos".into());
    }
    bd(&estado)?.guardar_espacio(&nombre, &datos).map_err(texto)
}

#[tauri::command]
pub fn borrar_espacio(estado: State<'_, EstadoOrg>, nombre: String) -> Res<()> {
    bd(&estado)?.borrar_espacio(&nombre).map_err(texto)
}

// --------------------------------------------------------------------- reglas

fn leer_reglas(o: &Organizacion) -> Vec<Regla> {
    o.reglas().unwrap_or_default().iter().filter_map(|d| serde_json::from_str(d).ok()).collect()
}

#[tauri::command]
pub fn reglas(estado: State<'_, EstadoOrg>) -> Res<Vec<Regla>> {
    Ok(leer_reglas(&*bd(&estado)?))
}

#[tauri::command]
pub fn guardar_regla(app: AppHandle, estado: State<'_, EstadoOrg>, regla: Regla) -> Res<()> {
    reglas::validar(&regla).map_err(texto)?;
    let o = bd(&estado)?;
    o.guardar_regla(&regla.id, &serde_json::to_string(&regla).map_err(texto)?).map_err(texto)?;
    vigilar_automaticas(&app, &estado);
    Ok(())
}

#[tauri::command]
pub fn borrar_regla(app: AppHandle, estado: State<'_, EstadoOrg>, id: String) -> Res<()> {
    bd(&estado)?.borrar_regla(&id).map_err(texto)?;
    vigilar_automaticas(&app, &estado);
    Ok(())
}

#[tauri::command]
pub async fn simular_regla(regla: Regla) -> Res<Vec<Paso>> {
    bloqueante(move || reglas::simular(&regla).map_err(texto)).await
}

/// Aplica la regla solo a `elegidas` (lo que el usuario confirmó en la simulación). Se vuelve a simular
/// aquí: si algo cambió desde la vista previa, solo se hace lo que sigue cumpliendo la regla.
/// Devuelve el id de la tarea (0 si fue solo etiquetar).
#[tauri::command]
pub async fn aplicar_regla(cola: State<'_, Arc<Cola>>, estado: State<'_, EstadoOrg>, regla: Regla, elegidas: Vec<String>) -> Res<u64> {
    let (cola, o) = (cola.inner().clone(), estado.bd.clone());
    bloqueante(move || ejecutar_regla(&cola, o.as_deref(), &regla, Some(&elegidas))).await
}

fn ejecutar_regla(cola: &Arc<Cola>, o: Option<&Organizacion>, regla: &Regla, elegidas: Option<&[String]>) -> Res<u64> {
    let elegidas: Option<HashSet<&String>> = elegidas.map(|v| v.iter().collect());
    let pasos: Vec<PathBuf> = reglas::simular(regla)
        .map_err(texto)?
        .into_iter()
        .filter(|p| p.omitido.is_none() && elegidas.as_ref().is_none_or(|e| e.contains(&p.ruta)))
        .map(|p| PathBuf::from(p.ruta))
        .collect();
    if pasos.is_empty() {
        return Ok(0);
    }
    tracing::info!(regla = %regla.nombre, elementos = pasos.len(), "aplicando regla");
    Ok(match &regla.accion {
        AccionRegla::Mover { destino } => cola.encolar(Trabajo::Mover { origenes: pasos, destino: destino.into() }),
        AccionRegla::Copiar { destino } => cola.encolar(Trabajo::Copiar { origenes: pasos, destino: destino.into() }),
        AccionRegla::Papelera => cola.encolar(Trabajo::Eliminar { rutas: pasos }),
        AccionRegla::Etiquetar { marca } => {
            o.ok_or("La base de datos de organización no está disponible")?.marcar(&pasos, *marca, true).map_err(texto)?;
            0
        }
    })
}

#[derive(Serialize, Clone)]
struct ReglaAplicada {
    nombre: String,
    tarea: u64,
}

/// Vigila las carpetas de las reglas automáticas. Al llegar archivos nuevos espera a que dejen de
/// cambiar (3 s) y aplica la regla, igual que si el usuario la confirmara.
pub fn vigilar_automaticas(app: &AppHandle, estado: &EstadoOrg) {
    let Some(o) = estado.bd.clone() else { return };
    let automaticas: Vec<Regla> = leer_reglas(&o).into_iter().filter(|r| r.automatica && reglas::validar(r).is_ok()).collect();
    let Ok(mut actual) = estado.automaticas.lock() else { return };
    *actual = None;
    if automaticas.is_empty() {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel::<PathBuf>();
    let vigilante = notify::recommended_watcher(move |ev: notify::Result<notify::Event>| {
        if let Ok(ev) = ev {
            if matches!(ev.kind, notify::EventKind::Create(_) | notify::EventKind::Modify(_)) {
                for p in ev.paths {
                    let _ = tx.send(p);
                }
            }
        }
    });
    let Ok(mut vigilante) = vigilante else { return };
    for r in &automaticas {
        if let Err(e) = vigilante.watch(Path::new(&r.carpeta), RecursiveMode::NonRecursive) {
            tracing::warn!(error = %e, carpeta = %r.carpeta, "no se puede vigilar la carpeta de la regla");
        }
    }
    *actual = Some(vigilante);
    let app = app.clone();
    std::thread::spawn(move || {
        // Termina cuando se sustituye el vigilante (se cierra el canal).
        while let Ok(primera) = rx.recv() {
            let mut carpetas: HashSet<PathBuf> = primera.parent().map(Path::to_path_buf).into_iter().collect();
            while let Ok(p) = rx.recv_timeout(Duration::from_secs(3)) {
                carpetas.extend(p.parent().map(Path::to_path_buf));
            }
            let cola = app.state::<Arc<Cola>>().inner().clone();
            for r in automaticas.iter().filter(|r| carpetas.contains(Path::new(&r.carpeta))) {
                match ejecutar_regla(&cola, Some(&o), r, None) {
                    Ok(tarea) => {
                        let _ = app.emit("regla", ReglaAplicada { nombre: r.nombre.clone(), tarea });
                    }
                    Err(e) => tracing::warn!(regla = %r.nombre, error = %e, "regla automática"),
                }
            }
        }
    });
}

// ----------------------------------------------------------------- duplicados

#[derive(Serialize, Clone)]
pub struct AvanceDuplicados {
    fase: u64,
    hechos: u64,
    total: u64,
}

#[tauri::command]
pub async fn buscar_duplicados(
    estado: State<'_, EstadoOrg>,
    raices: Vec<String>,
    min_tamano: u64,
    avance: tauri::ipc::Channel<AvanceDuplicados>,
) -> Res<Option<Vec<duplicados::Grupo>>> {
    let mut raices_ok = Vec::new();
    for r in &raices {
        raices_ok.push(reglas::ruta_segura(r).map_err(texto)?);
    }
    let control = Arc::new(Control::new());
    if let Ok(mut d) = estado.duplicados.lock() {
        if let Some(anterior) = d.replace(control.clone()) {
            anterior.cancelar();
        }
    }
    bloqueante(move || {
        let progreso = Arc::new(duplicados::Progreso::default());
        let fin = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (p, f) = (progreso.clone(), fin.clone());
        let informe = std::thread::spawn(move || {
            while !f.load(Ordering::Relaxed) {
                let _ = avance.send(AvanceDuplicados {
                    fase: p.fase.load(Ordering::Relaxed),
                    hechos: p.hechos.load(Ordering::Relaxed),
                    total: p.total.load(Ordering::Relaxed),
                });
                std::thread::sleep(Duration::from_millis(250));
            }
        });
        let r = duplicados::buscar(&raices_ok, min_tamano, &control, &progreso);
        fin.store(true, Ordering::Relaxed);
        let _ = informe.join();
        match r {
            Ok(g) => Ok(Some(g)),
            Err(hialo_core::Error::Cancelado) => Ok(None),
            Err(e) => Err(texto(e)),
        }
    })
    .await
}

#[tauri::command]
pub fn cancelar_duplicados(estado: State<'_, EstadoOrg>) {
    if let Ok(d) = estado.duplicados.lock() {
        if let Some(c) = d.as_ref() {
            c.cancelar();
        }
    }
}

/// Envía a la papelera las copias elegidas tras comprobar que siguen siendo idénticas a la que se conserva.
#[tauri::command]
pub async fn eliminar_duplicados(cola: State<'_, Arc<Cola>>, conservar: String, borrar: Vec<String>) -> Res<u64> {
    let cola = cola.inner().clone();
    bloqueante(move || {
        let borrar = rutas(&borrar);
        duplicados::verificar(Path::new(&conservar), &borrar).map_err(texto)?;
        Ok(cola.encolar(Trabajo::Eliminar { rutas: borrar }))
    })
    .await
}

// ----------------------------------------------------------------- renombrado

#[tauri::command]
pub async fn proponer_renombrado(rutas: Vec<String>, patron: renombrado::Patron) -> Res<Vec<renombrado::Propuesta>> {
    bloqueante(move || renombrado::proponer(&self::rutas(&rutas), &patron).map_err(texto)).await
}

/// Vuelve a calcular los nombres (no se fía de lo que envía la interfaz) y renombra. Se deshace con Ctrl+Z.
#[tauri::command]
pub async fn aplicar_renombrado(cola: State<'_, Arc<Cola>>, rutas: Vec<String>, patron: renombrado::Patron) -> Res<usize> {
    let cola = cola.inner().clone();
    bloqueante(move || {
        let propuestas = renombrado::proponer(&self::rutas(&rutas), &patron).map_err(texto)?;
        let pasos = renombrado::aplicar(&propuestas).map_err(texto)?;
        let n = pasos.len() / 2;
        invalidar(&rutas, None);
        cola.registrar(Accion::RenombrarVarios { pares: pasos });
        Ok(n)
    })
    .await
}
