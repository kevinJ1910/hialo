//! Aplicación de escritorio: une las crates del núcleo con la interfaz mediante Tauri.
//!
//! Esta es la única crate que conoce Tauri. Los comandos solo traducen: validan la entrada, llaman a
//! `hialo-core`, `hialo-indexer` o `hialo-platform` y devuelven el resultado a la interfaz.

mod actualizaciones;
mod herramientas;
mod ia;
mod miniaturas;
mod office;
mod organizar;
mod plugins;
mod previa;
mod registro;
mod seguridad;
mod shell;

use hialo_core::cola::{Cola, EstadoTarea, Trabajo};
use hialo_core::config::{Config, Rutas};
use hialo_core::historial::{Accion, Resumen};
use hialo_core::listado::{self, Consulta, Listado};
use hialo_core::{modelo, operaciones, tamanos, uso};
use hialo_indexer::busqueda;
use hialo_indexer::servicio::{EstadoIndice, Servicio};
use hialo_indexer::vigilancia::Vigilante;
use hialo_platform::{Acceso, Nativo, Sistema, Unidad};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

/// Estado compartido por todos los comandos.
pub(crate) struct Estado {
    rutas: Option<Rutas>,
    pub(crate) config: Mutex<Config>,
}

pub(crate) type Res<T> = Result<T, String>;

/// Ejecuta trabajo de disco fuera del hilo principal para no congelar la ventana.
pub(crate) async fn bloqueante<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

pub(crate) fn texto(e: impl ToString) -> String {
    e.to_string()
}

/// Carpetas cuyo contenido o tamaño cambia al operar con `rutas` (y su destino).
pub(crate) fn invalidar(rutas: &[String], destino: Option<&str>) {
    let mut dirs: Vec<PathBuf> = rutas.iter().filter_map(|r| Path::new(r).parent().map(Path::to_path_buf)).collect();
    dirs.extend(rutas.iter().map(PathBuf::from));
    if let Some(d) = destino {
        dirs.push(PathBuf::from(d));
    }
    for d in &dirs {
        tamanos::invalidar(d);
    }
    listado::invalidar(&dirs);
}

#[tauri::command]
/// Lista una carpeta o resultados de búsqueda. En carpetas grandes envía antes un adelanto por
/// `adelanto` para que la interfaz pinte en milisegundos.
#[tracing::instrument(level = "debug", skip_all)]
async fn consultar(consulta: Consulta, adelanto: tauri::ipc::Channel<Listado>) -> Res<Listado> {
    bloqueante(move || {
        let inicio = std::time::Instant::now();
        let r = listado::consultar_progresivo(&consulta, &mut |l| {
            tracing::debug!(ms = inicio.elapsed().as_millis() as u64, n = l.entradas.len(), "adelanto");
            let _ = adelanto.send(l);
        });
        if let Ok(l) = &r {
            tracing::debug!(ms = inicio.elapsed().as_millis() as u64, n = l.entradas.len(), "listado");
        }
        r.map_err(texto)
    })
    .await
}

#[tauri::command]
async fn previa(ruta: String) -> Res<previa::Previa> {
    bloqueante(move || previa::generar(Path::new(&ruta))).await
}

/// Último análisis de uso de disco: se explora sin volver a leer el disco.
#[derive(Default)]
struct EstadoUso {
    arbol: Mutex<Option<(PathBuf, uso::Nodo)>>,
    cancelar: Mutex<Arc<AtomicBool>>,
}

#[derive(Serialize, Clone)]
struct AvanceUso {
    bytes: u64,
    archivos: u64,
}

/// Profundidad y fracción mínima de la vista que se manda a la interfaz.
const USO_PROFUNDIDAD: u32 = 2;
const USO_MINIMO: f64 = 0.0005;

#[tauri::command]
/// Analiza `ruta` en segundo plano informando del avance por `avance`; cancela un análisis anterior.
async fn analizar_uso(estado: State<'_, EstadoUso>, ruta: String, avance: tauri::ipc::Channel<AvanceUso>) -> Res<Option<uso::Vista>> {
    let cancelar = Arc::new(AtomicBool::new(false));
    if let Ok(mut c) = estado.cancelar.lock() {
        c.store(true, Ordering::Relaxed);
        *c = cancelar.clone();
    }
    let raiz = PathBuf::from(&ruta);
    if !raiz.is_dir() {
        return Err(format!("No es una carpeta: {ruta}"));
    }
    let r = raiz.clone();
    let nodo = tauri::async_runtime::spawn_blocking(move || {
        let progreso = Arc::new(uso::Progreso::default());
        let fin = Arc::new(AtomicBool::new(false));
        let (p, f) = (progreso.clone(), fin.clone());
        // Informa del avance cuatro veces por segundo mientras dura el recorrido.
        let informe = std::thread::spawn(move || {
            while !f.load(Ordering::Relaxed) {
                let _ = avance.send(AvanceUso { bytes: p.bytes.load(Ordering::Relaxed), archivos: p.archivos.load(Ordering::Relaxed) });
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        });
        let inicio = std::time::Instant::now();
        let n = uso::analizar(&r, &cancelar, &progreso);
        fin.store(true, Ordering::Relaxed);
        let _ = informe.join();
        tracing::debug!(ms = inicio.elapsed().as_millis() as u64, archivos = progreso.archivos.load(Ordering::Relaxed), "uso de disco");
        n
    })
    .await
    .map_err(texto)?;
    let Some(nodo) = nodo else { return Ok(None) };
    let vista = nodo.vista(&raiz, USO_PROFUNDIDAD, USO_MINIMO);
    if let Ok(mut a) = estado.arbol.lock() {
        *a = Some((raiz, nodo));
    }
    Ok(Some(vista))
}

#[tauri::command]
/// Parte del último análisis a partir de `ruta` (para entrar en una carpeta del mapa).
fn vista_uso(estado: State<'_, EstadoUso>, ruta: String) -> Res<uso::Vista> {
    let a = estado.arbol.lock().map_err(texto)?;
    let (raiz, nodo) = a.as_ref().ok_or("No hay ningún análisis")?;
    let ruta = PathBuf::from(ruta);
    let n = nodo.buscar(raiz, &ruta).ok_or("La carpeta no está en el análisis")?;
    Ok(n.vista(&ruta, USO_PROFUNDIDAD, USO_MINIMO))
}

#[tauri::command]
/// Descuenta del análisis elementos enviados a la papelera desde el mapa.
fn quitar_de_uso(estado: State<'_, EstadoUso>, rutas: Vec<String>) {
    if let Ok(mut a) = estado.arbol.lock() {
        if let Some((raiz, nodo)) = a.as_mut() {
            for r in &rutas {
                nodo.quitar(raiz, Path::new(r));
            }
        }
    }
}

#[tauri::command]
fn cancelar_uso(estado: State<'_, EstadoUso>) {
    if let Ok(c) = estado.cancelar.lock() {
        c.store(true, Ordering::Relaxed);
    }
}

#[derive(Serialize, Clone)]
struct TamanoCarpeta {
    canal: String,
    ruta: String,
    tamano: u64,
}

#[tauri::command]
fn calcular_tamanos(ventana: tauri::WebviewWindow, canal: String, rutas: Vec<String>) {
    let (app, etiqueta, c) = (ventana.app_handle().clone(), ventana.label().to_string(), canal.clone());
    tamanos::solicitar(canal, rutas, move |ruta, tamano| {
        let _ = app.emit_to(&etiqueta, "tamano-carpeta", TamanoCarpeta { canal: c.clone(), ruta, tamano });
    });
}

#[tauri::command]
fn cancelar_tamanos(canal: String) {
    tamanos::cancelar(&canal);
}

#[derive(Serialize, Clone)]
struct ProgresoBusqueda {
    canal: String,
    encontrados: usize,
    fin: bool,
}

/// Busca por nombre bajo `ruta`. Si la carpeta está indexada la respuesta es instantánea (búsqueda
/// difusa en el índice); si no, se recorre el disco en segundo plano.
#[tauri::command]
fn buscar(
    ventana: tauri::WebviewWindow,
    indice: State<'_, Option<Arc<Servicio>>>,
    canal: String,
    ruta: String,
    texto: String,
    contenido: Option<bool>,
) {
    let (app, etiqueta, c) = (ventana.app_handle().clone(), ventana.label().to_string(), canal.clone());
    if contenido.unwrap_or(false) {
        let Some(s) = indice.inner().clone() else {
            let _ = app.emit_to(&etiqueta, "busqueda", ProgresoBusqueda { canal, encontrados: 0, fin: true });
            return;
        };
        // Leer metadatos de cada resultado toca el disco: fuera del hilo de la interfaz.
        tauri::async_runtime::spawn_blocking(move || {
            let entradas: Vec<modelo::Entrada> = s
                .buscar_contenido(&texto, 500, Some(Path::new(&ruta)))
                .into_iter()
                .filter_map(|c| {
                    let mut e = modelo::entrada_desde(Path::new(&c.ruta))?;
                    e.fragmento = Some(modelo::Fragmento::desde_bytes(c.fragmento, &c.resaltado));
                    Some(e)
                })
                .collect();
            let encontrados = entradas.len();
            listado::guardar_busqueda(&canal, entradas);
            let _ = app.emit_to(&etiqueta, "busqueda", ProgresoBusqueda { canal, encontrados, fin: true });
        });
        return;
    }
    if let Some(s) = indice.inner().as_ref().filter(|s| s.cubre(Path::new(&ruta)) && s.estado().elementos > 0) {
        let inicio = std::time::Instant::now();
        let entradas: Vec<modelo::Entrada> = s.buscar(&texto, 10_000, Some(Path::new(&ruta))).into_iter().map(|h| h.a_entrada()).collect();
        tracing::debug!(ms = inicio.elapsed().as_millis() as u64, n = entradas.len(), "búsqueda en el índice");
        let encontrados = entradas.len();
        listado::guardar_busqueda(&canal, entradas);
        let _ = app.emit_to(&etiqueta, "busqueda", ProgresoBusqueda { canal, encontrados, fin: true });
        return;
    }
    busqueda::iniciar(canal, ruta, texto, move |encontrados, fin| {
        let _ = app.emit_to(&etiqueta, "busqueda", ProgresoBusqueda { canal: c.clone(), encontrados, fin });
    });
}

#[tauri::command]
fn cancelar_busqueda(canal: String) {
    busqueda::cancelar(&canal);
}

#[tauri::command]
async fn unidades() -> Vec<Unidad> {
    tauri::async_runtime::spawn_blocking(|| Nativo.unidades()).await.unwrap_or_default()
}

#[tauri::command]
fn accesos_rapidos() -> Vec<Acceso> {
    Nativo.accesos_rapidos()
}

#[tauri::command]
fn info(ruta: String) -> Option<modelo::Entrada> {
    modelo::entrada_desde(Path::new(&ruta))
}

#[tauri::command]
fn carpeta_padre(ruta: String) -> Option<String> {
    Path::new(&ruta).parent().map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
fn abrir(ruta: String) -> Res<()> {
    Nativo.abrir(Path::new(&ruta)).map_err(texto)
}

fn rutas(v: Vec<String>) -> Vec<PathBuf> {
    v.into_iter().map(PathBuf::from).collect()
}

/// Copia en segundo plano; devuelve el id de la tarea. El final llega con el evento `tarea`.
#[tauri::command]
fn copiar(cola: State<'_, Arc<Cola>>, origenes: Vec<String>, destino: String) -> u64 {
    cola.encolar(Trabajo::Copiar { origenes: rutas(origenes), destino: destino.into() })
}

#[tauri::command]
fn mover(cola: State<'_, Arc<Cola>>, origenes: Vec<String>, destino: String) -> u64 {
    cola.encolar(Trabajo::Mover { origenes: rutas(origenes), destino: destino.into() })
}

/// Envía a la papelera en segundo plano (nunca borra de forma definitiva).
#[tauri::command]
fn eliminar(cola: State<'_, Arc<Cola>>, rutas: Vec<String>) -> u64 {
    cola.encolar(Trabajo::Eliminar { rutas: self::rutas(rutas) })
}

/// Comprime `rutas` en un `.zip` nuevo junto a ellas. Devuelve el id de la tarea y la ruta del zip.
#[tauri::command]
fn comprimir(cola: State<'_, Arc<Cola>>, rutas: Vec<String>) -> Res<(u64, String)> {
    let origenes = self::rutas(rutas);
    let destino = hialo_core::comprimir::destino_zip(&origenes).map_err(texto)?;
    let texto_destino = destino.to_string_lossy().into_owned();
    Ok((cola.encolar(Trabajo::Comprimir { origenes, destino }), texto_destino))
}

/// Extrae cada `.zip` de `rutas` en una carpeta nueva junto a él. Devuelve los ids de las tareas.
#[tauri::command]
fn extraer(cola: State<'_, Arc<Cola>>, rutas: Vec<String>) -> Res<Vec<u64>> {
    self::rutas(rutas)
        .into_iter()
        .map(|zip| {
            if !hialo_core::comprimir::es_zip(&zip) {
                return Err(format!("«{}» no es un archivo .zip", zip.display()));
            }
            let destino = hialo_core::comprimir::destino_extraccion(&zip).map_err(texto)?;
            Ok(cola.encolar(Trabajo::Extraer { zip, destino }))
        })
        .collect()
}

#[tauri::command]
async fn renombrar(cola: State<'_, Arc<Cola>>, ruta: String, nuevo: String) -> Res<String> {
    let cola = cola.inner().clone();
    bloqueante(move || {
        let r = operaciones::renombrar(&ruta, &nuevo).map_err(texto);
        if let Ok(n) = &r {
            cola.registrar(Accion::Renombrar { de: ruta.clone().into(), a: n.into() });
        }
        invalidar(&[ruta], None);
        r
    })
    .await
}

#[tauri::command]
async fn crear_carpeta(cola: State<'_, Arc<Cola>>, dir: String, nombre: String) -> Res<String> {
    let cola = cola.inner().clone();
    bloqueante(move || {
        let r = operaciones::crear_carpeta(&dir, &nombre).map_err(texto);
        if let Ok(n) = &r {
            cola.registrar(Accion::CrearCarpeta { ruta: n.into() });
        }
        invalidar(&[], Some(&dir));
        r
    })
    .await
}

/// Resultado de deshacer o rehacer, para avisar y refrescar las carpetas afectadas.
#[derive(Serialize)]
struct Deshecho {
    descripcion: String,
    carpetas: Vec<String>,
}

fn tras_historial(a: Accion) -> Deshecho {
    let afectadas: Vec<String> = a.rutas().iter().map(|r| r.to_string_lossy().into_owned()).collect();
    invalidar(&afectadas, None);
    let carpetas = afectadas.iter().filter_map(|r| Path::new(r).parent().map(|p| p.to_string_lossy().into_owned())).collect();
    Deshecho { descripcion: a.describir(), carpetas }
}

#[tauri::command]
async fn deshacer(cola: State<'_, Arc<Cola>>) -> Res<Deshecho> {
    let cola = cola.inner().clone();
    bloqueante(move || cola.deshacer().map(tras_historial).map_err(texto)).await
}

#[tauri::command]
async fn rehacer(cola: State<'_, Arc<Cola>>) -> Res<Deshecho> {
    let cola = cola.inner().clone();
    bloqueante(move || cola.rehacer().map(tras_historial).map_err(texto)).await
}

/// El panel `canal` muestra `ruta` (o ya nada): vigilarla para refrescar si cambia fuera de Hialo.
#[tauri::command]
fn vigilar(vigilante: State<'_, Option<Vigilante>>, canal: String, ruta: Option<String>) {
    if let Some(v) = vigilante.inner() {
        v.mostrar(&canal, ruta.as_deref().map(Path::new));
    }
}

#[tauri::command]
fn buscar_indice(indice: State<'_, Option<Arc<Servicio>>>, texto: String, limite: usize) -> Vec<hialo_indexer::indice::Hallazgo> {
    indice.inner().as_ref().map(|s| s.buscar(&texto, limite.min(200), None)).unwrap_or_default()
}

#[tauri::command]
fn estado_indice(indice: State<'_, Option<Arc<Servicio>>>) -> Option<EstadoIndice> {
    indice.inner().as_ref().map(|s| s.estado())
}

#[tauri::command]
fn historial(cola: State<'_, Arc<Cola>>) -> Resumen {
    cola.resumen()
}

#[tauri::command]
fn tareas(cola: State<'_, Arc<Cola>>) -> Vec<EstadoTarea> {
    cola.tareas()
}

#[tauri::command]
fn pausar_tarea(cola: State<'_, Arc<Cola>>, id: u64) {
    cola.pausar(id);
}

#[tauri::command]
fn reanudar_tarea(cola: State<'_, Arc<Cola>>, id: u64) {
    cola.reanudar(id);
}

#[tauri::command]
fn cancelar_tarea(cola: State<'_, Arc<Cola>>, id: u64) {
    cola.cancelar(id);
}

#[tauri::command]
fn limpiar_tareas(cola: State<'_, Arc<Cola>>) {
    cola.limpiar();
}

/// Evento `tarea`: estado de una operación en segundo plano y, al terminar, las carpetas que cambiaron.
#[derive(Serialize, Clone)]
struct EventoTarea {
    #[serde(flatten)]
    estado: EstadoTarea,
    carpetas: Vec<String>,
}

#[tauri::command]
async fn leer_texto(ruta: String) -> Res<String> {
    bloqueante(move || operaciones::leer_texto(&ruta, 64 * 1024).map_err(texto)).await
}

#[tauri::command]
fn leer_config(estado: State<'_, Estado>) -> Config {
    estado.config.lock().map(|c| c.clone()).unwrap_or_default()
}

#[tauri::command]
fn guardar_config(estado: State<'_, Estado>, config: Config) -> Res<()> {
    if let Some(r) = &estado.rutas {
        config.guardar(&r.archivo_config()).map_err(texto)?;
    }
    if let Ok(mut c) = estado.config.lock() {
        *c = config;
    }
    Ok(())
}

/// Abre una ventana nueva de Hialo en la ruta indicada (p. ej. al sacar una pestaña).
#[tauri::command]
fn nueva_ventana(app: AppHandle, ruta: String) -> Res<()> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let etiqueta = format!("hialo-{}", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let ruta_url: String = percent_encoding::utf8_percent_encode(&ruta, percent_encoding::NON_ALPHANUMERIC).to_string();
    WebviewWindowBuilder::new(&app, etiqueta, WebviewUrl::App(format!("index.html?ruta={ruta_url}").into()))
        .title("Hialo")
        .inner_size(1100.0, 700.0)
        .min_inner_size(640.0, 420.0)
        .decorations(false)
        .shadow(true)
        .background_color(tauri::window::Color(22, 23, 29, 255))
        .build()
        .map(|_| ())
        .map_err(texto)
}

/// Punto de entrada: carga la configuración, inicia el registro y abre la ventana principal.
pub fn run() {
    let inicio = std::time::Instant::now();
    let rutas = Rutas::sistema();
    let config = rutas.as_ref().map(|r| Config::cargar(&r.archivo_config())).unwrap_or_default();
    registro::iniciar(rutas.as_ref().map(|r| r.datos.join("registros")), &config.registro.nivel);
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "iniciando Hialo");

    let resultado = tauri::Builder::default()
        .manage(Estado { rutas, config: Mutex::new(config) })
        .manage(EstadoUso::default())
        .manage(herramientas::EstadoProyectos::default())
        .manage(herramientas::EstadoTerminal::default())
        .manage(seguridad::EstadoBovedas::default())
        .setup(move |app| {
            let paso = |nombre: &str| tracing::debug!(ms = inicio.elapsed().as_millis() as u64, "arranque: {nombre}");
            paso("inicio de setup");
            if let Ok(dir) = app.path().app_cache_dir() {
                miniaturas::configurar(dir.join("miniaturas"));
            }
            let manejador = app.handle().clone();
            let cola = Cola::new(
                Arc::new(Nativo),
                Arc::new(move |estado: &EstadoTarea, afectadas: &[PathBuf]| {
                    let mut carpetas = Vec::new();
                    if !afectadas.is_empty() {
                        let textos: Vec<String> = afectadas.iter().map(|r| r.to_string_lossy().into_owned()).collect();
                        invalidar(&textos, None);
                        carpetas = afectadas
                            .iter()
                            .flat_map(|r| [Some(r.as_path()), r.parent()])
                            .flatten()
                            .map(|p| p.to_string_lossy().into_owned())
                            .collect();
                    }
                    let _ = manejador.emit("tarea", EventoTarea { estado: estado.clone(), carpetas });
                }),
            );
            // Etiquetas y colecciones: siguen a los archivos que Hialo mueve o renombra.
            let estado = app.state::<Estado>();
            let org =
                estado.rutas.as_ref().and_then(|r| match hialo_core::organizacion::Organizacion::abrir(&r.datos.join("organizacion.db")) {
                    Ok(o) => Some(Arc::new(o)),
                    Err(e) => {
                        tracing::warn!(error = %e, "sin base de datos de organización");
                        None
                    }
                });
            if let Some(o) = org.clone() {
                cola.al_mover(Arc::new(move |pares: &[(PathBuf, PathBuf)]| {
                    if let Err(e) = o.mover(pares) {
                        tracing::warn!(error = %e, "no se pudieron actualizar las etiquetas");
                    }
                }));
            }
            paso("cola y organización");
            app.manage(organizar::EstadoOrg::new(org.clone()));
            organizar::vigilar_automaticas(app.handle(), &app.state::<organizar::EstadoOrg>());
            app.manage(cola);
            // Historial de versiones de las carpetas marcadas.
            let versiones = estado.rutas.as_ref().and_then(|r| match hialo_core::versiones::Versiones::abrir(&r.datos.join("versiones")) {
                Ok(v) => Some(Arc::new(v)),
                Err(e) => {
                    tracing::warn!(error = %e, "sin historial de versiones");
                    None
                }
            });
            paso("versiones abiertas");
            app.manage(seguridad::EstadoVersiones::new(versiones));
            seguridad::iniciar_versiones(&app.state::<seguridad::EstadoVersiones>());
            seguridad::iniciar_bovedas(app.handle());
            paso("versiones y bóvedas");
            // IA con Claude (fase 7): apagada hasta que el usuario la active.
            app.manage(Arc::new(ia::EstadoIa::iniciar(estado.rutas.as_ref().map(|r| r.datos.as_path()))));
            // Plugins WASM instalados (fase 8).
            app.manage(Arc::new(plugins::EstadoPlugins::iniciar(estado.rutas.as_ref().map(|r| r.datos.join("plugins")))));
            paso("IA y plugins");
            let manejador = app.handle().clone();
            let vigilante = Vigilante::new(Arc::new(move |carpetas: Vec<PathBuf>| {
                let textos: Vec<String> = carpetas.iter().map(|r| r.to_string_lossy().into_owned()).collect();
                invalidar(&textos, None);
                let _ = manejador.emit("disco", textos);
            }));
            if let Err(e) = &vigilante {
                tracing::warn!(error = %e, "sin vigilancia de cambios en disco");
            }
            app.manage(vigilante.ok());

            // Índice de búsqueda instantánea (desactivable en config.toml).
            let estado = app.state::<Estado>();
            let config = estado.config.lock().map(|c| c.indice.clone()).unwrap_or_default();
            let servicio = match (&estado.rutas, config.activado) {
                (Some(r), true) => {
                    let raices = if config.raices.is_empty() { app.path().home_dir().into_iter().collect() } else { config.raices };
                    let manejador = app.handle().clone();
                    Some(Servicio::iniciar(
                        r.datos.join("indice.db"),
                        config.contenido.then(|| r.datos.join("contenido")),
                        raices,
                        config.excluir,
                        Arc::new(move |e: EstadoIndice| {
                            let _ = manejador.emit("indice", e);
                        }),
                    ))
                }
                _ => None,
            };
            // Archivos etiquetados que otro programa movió mientras Hialo estaba cerrado.
            if let (Some(o), Some(s)) = (org, servicio.clone()) {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(20));
                    organizar::reconciliar(&o, &s);
                });
            }
            app.manage(servicio);
            paso("índice");
            tracing::info!(ms = inicio.elapsed().as_millis() as u64, "arranque listo (setup)");
            Ok(())
        })
        .register_asynchronous_uri_scheme_protocol("miniatura", |_ctx, peticion, respuesta| {
            let ruta = percent_encoding::percent_decode_str(peticion.uri().path().trim_start_matches('/')).decode_utf8_lossy().into_owned();
            // Las miniaturas se generan en el pool de rayon, sin tocar el hilo de la interfaz.
            rayon::spawn(move || {
                let r = match miniaturas::obtener(Path::new(&ruta)) {
                    Ok((bytes, mime)) => tauri::http::Response::builder()
                        .header("Content-Type", mime)
                        .header("Cache-Control", "max-age=31536000")
                        .header("Access-Control-Allow-Origin", "*")
                        .body(bytes),
                    Err(e) => tauri::http::Response::builder().status(404).body(e.into_bytes()),
                };
                match r {
                    Ok(r) => respuesta.respond(r),
                    Err(e) => {
                        tracing::warn!(error = %e, "respuesta de miniatura no válida");
                        respuesta.respond(tauri::http::Response::new(Vec::new()));
                    }
                }
            });
        })
        .invoke_handler(tauri::generate_handler![
            consultar,
            calcular_tamanos,
            cancelar_tamanos,
            buscar,
            cancelar_busqueda,
            unidades,
            accesos_rapidos,
            info,
            carpeta_padre,
            abrir,
            copiar,
            mover,
            renombrar,
            crear_carpeta,
            eliminar,
            comprimir,
            extraer,
            leer_texto,
            previa,
            analizar_uso,
            vista_uso,
            quitar_de_uso,
            cancelar_uso,
            organizar::marcas,
            organizar::crear_marca,
            organizar::editar_marca,
            organizar::borrar_marca,
            organizar::marcar,
            organizar::rutas_marca,
            organizar::marcas_en,
            organizar::marcas_de,
            organizar::espacios,
            organizar::guardar_espacio,
            organizar::borrar_espacio,
            organizar::reglas,
            organizar::guardar_regla,
            organizar::borrar_regla,
            organizar::simular_regla,
            organizar::aplicar_regla,
            organizar::buscar_duplicados,
            organizar::cancelar_duplicados,
            organizar::eliminar_duplicados,
            organizar::proponer_renombrado,
            organizar::aplicar_renombrado,
            herramientas::estado_git,
            herramientas::diff_git,
            herramientas::proyecto_en,
            herramientas::buscar_proyectos,
            herramientas::cancelar_proyectos,
            herramientas::limpiar_proyectos,
            herramientas::editores,
            herramientas::abrir_en_editor,
            shell::propiedades,
            shell::accion_shell,
            shell::fondo_escritorio,
            shell::crear_acceso_directo,
            shell::opciones_windows,
            shell::ejecutar_opcion_windows,
            herramientas::abrir_terminal,
            herramientas::escribir_terminal,
            herramientas::redimensionar_terminal,
            herramientas::cerrar_terminal,
            herramientas::terminal_ir,
            seguridad::carpetas_versionadas,
            seguridad::activar_versiones,
            seguridad::desactivar_versiones,
            seguridad::versiones_de,
            seguridad::versiones_eliminadas,
            seguridad::texto_version,
            seguridad::restaurar_version,
            seguridad::es_boveda,
            seguridad::boveda_abierta,
            seguridad::crear_boveda,
            seguridad::abrir_boveda,
            seguridad::cerrar_boveda,
            seguridad::contenido_boveda,
            seguridad::agregar_a_boveda,
            seguridad::extraer_de_boveda,
            seguridad::quitar_de_boveda,
            seguridad::recuperar_en_boveda,
            seguridad::vaciar_papelera_boveda,
            seguridad::cambiar_contrasena_boveda,
            seguridad::sincronizaciones,
            seguridad::guardar_sincronizacion,
            seguridad::borrar_sincronizacion,
            seguridad::planificar_sincronizacion,
            seguridad::ejecutar_sincronizacion,
            plugins::plugins,
            plugins::revisar_plugin,
            plugins::instalar_plugin,
            plugins::activar_plugin,
            plugins::desinstalar_plugin,
            plugins::ejecutar_plugin,
            plugins::aplicar_nombres,
            ia::ia_estado,
            ia::ia_guardar_clave,
            ia::ia_borrar_clave,
            ia::ia_probar_clave,
            ia::ia_configurar,
            ia::ia_autorizar,
            ia::ia_revocar,
            ia::ia_preparar,
            ia::ia_descartar,
            ia::ia_enviar,
            ia::ia_aplicar_plan,
            actualizaciones::buscar_actualizacion,
            actualizaciones::instalar_actualizacion,
            nueva_ventana,
            leer_config,
            guardar_config,
            deshacer,
            rehacer,
            historial,
            tareas,
            pausar_tarea,
            reanudar_tarea,
            cancelar_tarea,
            limpiar_tareas,
            vigilar,
            estado_indice,
            buscar_indice
        ])
        .run(tauri::generate_context!());
    if let Err(e) = resultado {
        tracing::error!(error = %e, "Hialo se cerró por un error");
        std::process::exit(1);
    }
}
