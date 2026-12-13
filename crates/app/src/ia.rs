//! Comandos de la IA (fase 7). Todo pasa por dos pasos: `ia_preparar` devuelve el texto exacto que se
//! enviaría y `ia_enviar` lo envía solo cuando el usuario lo aprueba. Lo que propone Claude se revisa
//! en `hialo-ai` y, si son cambios, se aplican por la cola normal (con deshacer) al confirmarlos.

use crate::{bloqueante, invalidar, texto, Res};
use hialo_ai::api::Cliente;
use hialo_ai::clave::AlmacenClave;
use hialo_ai::gasto::{coste, Gasto};
use hialo_ai::tareas::{self, Envio, Salida, Tarea};
use hialo_ai::{ruta_valida, Permisos, MODELO};
use hialo_core::cola::{Cola, Trabajo};
use hialo_core::historial::Accion;
use hialo_core::operaciones;
use hialo_core::renombrado::{self, Propuesta};
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tauri::State;

/// Archivos más grandes no se resumen (el texto se recorta igualmente a `tareas::TEXTO_MAX`).
const RESUMIR_MAX_BYTES: u64 = 25 * 1024 * 1024;

pub struct EstadoIa {
    archivo: Option<PathBuf>,
    permisos: RwLock<Permisos>,
    clave: AlmacenClave,
    gasto: Gasto,
    cliente: Cliente,
    envios: Mutex<HashMap<u64, Envio>>,
    siguiente: AtomicU64,
}

impl EstadoIa {
    pub fn iniciar(datos: Option<&Path>) -> Self {
        let archivo = datos.map(|d| d.join("ia.json"));
        let permisos = archivo.as_deref().map(Permisos::cargar).unwrap_or_default();
        Self {
            archivo,
            permisos: RwLock::new(permisos),
            clave: AlmacenClave::sistema(),
            gasto: Gasto::abrir(datos.map(|d| d.join("ia-gasto.json"))),
            cliente: Cliente::new(),
            envios: Mutex::new(HashMap::new()),
            siguiente: AtomicU64::new(1),
        }
    }

    fn guardar(&self, p: &Permisos) -> Res<()> {
        if let Some(a) = &self.archivo {
            p.guardar(a).map_err(texto)?;
        }
        Ok(())
    }

    fn vista(&self) -> VistaIa {
        let p = self.permisos.read().clone();
        let (gastado, peticiones) = self.gasto.del_mes();
        VistaIa {
            activada: p.activada,
            tiene_clave: self.clave.existe(),
            carpetas: p.carpetas.iter().map(|c| c.to_string_lossy().into_owned()).collect(),
            limite_mensual_usd: p.limite_mensual_usd,
            gastado_mes_usd: gastado,
            peticiones_mes: peticiones,
            modelo: MODELO,
        }
    }
}

/// Estado visible de la IA (nunca incluye la clave).
#[derive(Serialize)]
pub struct VistaIa {
    activada: bool,
    tiene_clave: bool,
    carpetas: Vec<String>,
    limite_mensual_usd: f64,
    gastado_mes_usd: f64,
    peticiones_mes: u64,
    modelo: &'static str,
}

type Ia<'a> = State<'a, Arc<EstadoIa>>;

#[tauri::command]
pub async fn ia_estado(ia: Ia<'_>) -> Res<VistaIa> {
    let ia = ia.inner().clone();
    bloqueante(move || Ok(ia.vista())).await
}

/// Guarda la clave en el almacén del sistema. La clave no se devuelve nunca a la interfaz.
#[tauri::command]
pub async fn ia_guardar_clave(ia: Ia<'_>, clave: String) -> Res<VistaIa> {
    let ia = ia.inner().clone();
    let clave = zeroize::Zeroizing::new(clave);
    bloqueante(move || {
        ia.clave.guardar(&clave).map_err(texto)?;
        Ok(ia.vista())
    })
    .await
}

#[tauri::command]
pub async fn ia_borrar_clave(ia: Ia<'_>) -> Res<VistaIa> {
    let ia = ia.inner().clone();
    bloqueante(move || {
        ia.clave.borrar().map_err(texto)?;
        Ok(ia.vista())
    })
    .await
}

/// Comprueba la clave contra la API sin gastar (lista un modelo).
#[tauri::command]
pub async fn ia_probar_clave(ia: Ia<'_>) -> Res<()> {
    let ia = ia.inner().clone();
    bloqueante(move || {
        let clave = ia.clave.leer().map_err(texto)?;
        ia.cliente.probar(&clave).map_err(texto)
    })
    .await
}

#[tauri::command]
pub async fn ia_configurar(ia: Ia<'_>, activada: bool, limite_mensual_usd: f64) -> Res<VistaIa> {
    let ia = ia.inner().clone();
    bloqueante(move || {
        if !limite_mensual_usd.is_finite() || !(0.0..=10_000.0).contains(&limite_mensual_usd) {
            return Err("El límite debe estar entre 0 y 10 000 USD".into());
        }
        let mut p = ia.permisos.read().clone();
        p.activada = activada;
        p.limite_mensual_usd = limite_mensual_usd;
        ia.guardar(&p)?;
        *ia.permisos.write() = p;
        if !activada {
            ia.envios.lock().clear();
        }
        tracing::info!(activada, "ajustes de la IA cambiados");
        Ok(ia.vista())
    })
    .await
}

#[tauri::command]
pub async fn ia_autorizar(ia: Ia<'_>, carpeta: String) -> Res<VistaIa> {
    let ia = ia.inner().clone();
    bloqueante(move || {
        let mut p = ia.permisos.read().clone();
        p.autorizar(PathBuf::from(&carpeta)).map_err(texto)?;
        ia.guardar(&p)?;
        *ia.permisos.write() = p;
        Ok(ia.vista())
    })
    .await
}

#[tauri::command]
pub async fn ia_revocar(ia: Ia<'_>, carpeta: String) -> Res<VistaIa> {
    let ia = ia.inner().clone();
    bloqueante(move || {
        let mut p = ia.permisos.read().clone();
        p.revocar(Path::new(&carpeta));
        ia.guardar(&p)?;
        *ia.permisos.write() = p;
        ia.envios.lock().clear();
        Ok(ia.vista())
    })
    .await
}

/// Comprueba que la tarea solo toca carpetas autorizadas.
fn comprobar(p: &Permisos, t: &Tarea) -> Res<()> {
    let rutas = t.rutas();
    for r in &rutas {
        ruta_valida(r).map_err(texto)?;
    }
    p.exigir(&rutas).map_err(texto)?;
    if let Tarea::Resumir { archivo } = t {
        // El contenido solo sale si la ruta real (resolviendo enlaces) está en una carpeta autorizada.
        if !p.puede_ver_real(archivo) {
            return Err(format!("La carpeta no está autorizada para la IA: {}", archivo.display()));
        }
        let m = fs::metadata(archivo).map_err(texto)?;
        if !m.is_file() {
            return Err("Elige un archivo para resumir".into());
        }
        if m.len() > RESUMIR_MAX_BYTES {
            return Err("El archivo es demasiado grande para resumirlo".into());
        }
    }
    Ok(())
}

fn extraer_texto(ruta: &Path) -> Option<String> {
    hialo_indexer::contenido::extraer(ruta).or_else(|| operaciones::leer_texto(&ruta.to_string_lossy(), 600 * 1024).ok())
}

/// Envío preparado, con su id para enviarlo o descartarlo.
#[derive(Serialize)]
pub struct EnvioPreparado {
    id: u64,
    #[serde(flatten)]
    envio: Envio,
    /// Gasto del mes y límite, para mostrarlos junto al coste.
    gastado_mes_usd: f64,
    limite_mensual_usd: f64,
}

#[tauri::command]
pub async fn ia_preparar(ia: Ia<'_>, tarea: Tarea) -> Res<EnvioPreparado> {
    let ia = ia.inner().clone();
    bloqueante(move || {
        let p = ia.permisos.read().clone();
        comprobar(&p, &tarea)?;
        let envio = tareas::preparar(&tarea, &extraer_texto).map_err(texto)?;
        ia.gasto.comprobar(envio.coste_maximo, p.limite_mensual_usd).map_err(texto)?;
        let id = ia.siguiente.fetch_add(1, Ordering::Relaxed);
        let mut envios = ia.envios.lock();
        envios.retain(|k, _| *k + 20 > id); // Los olvidados no se acumulan.
        envios.insert(id, envio.clone());
        let (gastado, _) = ia.gasto.del_mes();
        Ok(EnvioPreparado { id, envio, gastado_mes_usd: gastado, limite_mensual_usd: p.limite_mensual_usd })
    })
    .await
}

#[tauri::command]
pub fn ia_descartar(ia: Ia<'_>, id: u64) {
    ia.envios.lock().remove(&id);
}

/// Resultado de un envío, listo para la interfaz.
#[derive(Serialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum ResultadoIa {
    Respuesta { texto: String, rutas: Vec<String>, coste: f64 },
    Plan { resumen: String, movimientos: Vec<tareas::Movimiento>, coste: f64 },
    Nombres { propuestas: Vec<Propuesta>, coste: f64 },
    Resumen { texto: String, coste: f64 },
}

/// Envía un envío preparado (solo tras la aprobación del usuario en la vista previa).
#[tauri::command]
pub async fn ia_enviar(ia: Ia<'_>, id: u64) -> Res<ResultadoIa> {
    let ia = ia.inner().clone();
    bloqueante(move || {
        let envio = ia.envios.lock().remove(&id).ok_or("Este envío ya no está disponible; vuelve a prepararlo")?;
        // Se vuelve a comprobar: el usuario pudo apagar la IA o cambiar el límite entretanto.
        let p = ia.permisos.read().clone();
        if !p.activada {
            return Err(hialo_ai::Error::Apagada.to_string());
        }
        ia.gasto.comprobar(envio.coste_maximo, p.limite_mensual_usd).map_err(texto)?;
        let clave = ia.clave.leer().map_err(texto)?;
        tracing::info!(tipo = envio.tipo, caracteres = envio.caracteres, "enviando a Claude");
        let (respuesta, cobrado) = ia.cliente.enviar(&clave, &envio.peticion);
        drop(clave);
        let gastado = cobrado.as_ref().map(|(m, u)| coste(m, *u)).unwrap_or(0.0);
        if cobrado.is_some() {
            ia.gasto.anotar(gastado);
        }
        let respuesta = respuesta.map_err(texto)?;
        Ok(match tareas::revisar(&envio, &respuesta).map_err(texto)? {
            Salida::Respuesta { texto, rutas } => ResultadoIa::Respuesta { texto, rutas, coste: gastado },
            Salida::Plan { resumen, movimientos } => ResultadoIa::Plan { resumen, movimientos, coste: gastado },
            Salida::Resumen { texto } => ResultadoIa::Resumen { texto, coste: gastado },
            Salida::Nombres { pares } => {
                let pares: Vec<(PathBuf, String)> = pares.into_iter().map(|(r, n)| (PathBuf::from(r), n)).collect();
                ResultadoIa::Nombres { propuestas: renombrado::proponer_nombres(&pares), coste: gastado }
            }
        })
    })
    .await
}

/// Un movimiento aprobado por el usuario.
#[derive(Deserialize)]
pub struct MovimientoAprobado {
    origen: String,
    destino: String,
}

/// Aplica los movimientos aprobados: crea las carpetas que falten y mueve por la cola. Todo queda en
/// el historial (Ctrl+Z deshace cada grupo de movimientos y luego las carpetas creadas).
#[tauri::command]
pub async fn ia_aplicar_plan(ia: Ia<'_>, cola: State<'_, Arc<Cola>>, movimientos: Vec<MovimientoAprobado>) -> Res<usize> {
    let (ia, cola) = (ia.inner().clone(), cola.inner().clone());
    bloqueante(move || {
        let p = ia.permisos.read().clone();
        let mut por_destino: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
        for m in &movimientos {
            let (o, d) = (PathBuf::from(&m.origen), PathBuf::from(&m.destino));
            ruta_valida(&o).map_err(texto)?;
            ruta_valida(&d).map_err(texto)?;
            // Ambos deben seguir dentro de la misma carpeta autorizada.
            let carpeta = p.carpeta_de(&o).ok_or_else(|| format!("Fuera de las carpetas autorizadas: {}", o.display()))?;
            if !d.starts_with(carpeta) || d.starts_with(&o) || o == carpeta {
                return Err(format!("Movimiento no permitido: {}", o.display()));
            }
            if !o.exists() {
                continue;
            }
            por_destino.entry(d).or_default().push(o);
        }
        let mut n = 0;
        for (destino, origenes) in por_destino {
            crear_carpetas(&cola, &destino)?;
            n += origenes.len();
            cola.encolar(Trabajo::Mover { origenes, destino });
        }
        tracing::info!(elementos = n, "plan de la IA aplicado");
        Ok(n)
    })
    .await
}

/// Crea `destino` y las carpetas intermedias que falten, registrando cada una para poder deshacer.
fn crear_carpetas(cola: &Cola, destino: &Path) -> Res<()> {
    let mut faltan: Vec<&Path> = destino.ancestors().take_while(|a| !a.exists()).collect();
    faltan.reverse();
    for c in faltan {
        fs::create_dir(c).map_err(texto)?;
        cola.registrar(Accion::CrearCarpeta { ruta: c.to_path_buf() });
        if let Some(padre) = c.parent() {
            invalidar(&[], Some(&padre.to_string_lossy()));
        }
    }
    Ok(())
}
