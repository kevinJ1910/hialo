//! Comandos de plugins (fase 8). Los plugins viven en `datos/plugins/<id>/` como copia de lo que el
//! usuario instaló; lo que proponen se valida aquí antes de mostrarlo y solo se aplica si lo confirma.

use crate::{bloqueante, invalidar, texto, Res};
use hialo_core::cola::Cola;
use hialo_core::historial::{Accion, Papelera};
use hialo_core::renombrado::{self, Propuesta};
use hialo_platform::Nativo;
use hialo_plugins::{Elemento, Entrada, Manifiesto, Motor, Permiso, Plugin, TextoSalida, MANIFIESTO, MODULO};
use parking_lot::RwLock;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use tauri::State;

const TEXTO_MAX: u64 = 1024 * 1024;
const ELEMENTOS_MAX: usize = 5000;

pub struct EstadoPlugins {
    motor: Option<Motor>,
    dir: Option<PathBuf>,
    plugins: RwLock<Vec<Arc<Plugin>>>,
    activos: RwLock<HashSet<String>>,
}

#[derive(Serialize)]
pub struct InfoPlugin {
    #[serde(flatten)]
    manifiesto: Manifiesto,
    activo: bool,
}

#[derive(Serialize)]
pub struct ResultadoPlugin {
    mensaje: Option<String>,
    texto: Option<TextoSalida>,
    propuestas: Vec<Propuesta>,
}

impl EstadoPlugins {
    /// Carga los plugins instalados. Uno roto no impide cargar los demás.
    pub fn iniciar(dir: Option<PathBuf>) -> Self {
        let motor = match Motor::new() {
            Ok(m) => Some(m),
            Err(e) => {
                tracing::warn!(error = %e, "sin motor de plugins");
                None
            }
        };
        let mut plugins = Vec::new();
        let mut activos = HashSet::new();
        if let (Some(m), Some(d)) = (&motor, &dir) {
            if let Ok(lectura) = fs::read_dir(d) {
                for e in lectura.flatten().filter(|e| e.path().is_dir()) {
                    match m.cargar(&e.path()) {
                        Ok(p) => plugins.push(Arc::new(p)),
                        Err(error) => tracing::warn!(%error, carpeta = %e.path().display(), "plugin no cargado"),
                    }
                }
            }
            activos = fs::read_to_string(d.join("activos.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        }
        plugins.sort_by_key(|p| p.manifiesto.nombre.to_lowercase());
        Self { motor, dir, plugins: RwLock::new(plugins), activos: RwLock::new(activos) }
    }

    fn guardar_activos(&self) -> Res<()> {
        let d = self.dir.as_ref().ok_or("Sin carpeta de datos")?;
        fs::create_dir_all(d).map_err(texto)?;
        let json = serde_json::to_string(&*self.activos.read()).map_err(texto)?;
        fs::write(d.join("activos.json"), json).map_err(texto)
    }

    fn info(&self) -> Vec<InfoPlugin> {
        let activos = self.activos.read();
        self.plugins
            .read()
            .iter()
            .map(|p| InfoPlugin { manifiesto: p.manifiesto.clone(), activo: activos.contains(&p.manifiesto.id) })
            .collect()
    }

    fn motor(&self) -> Res<Motor> {
        self.motor.clone().ok_or_else(|| "Los plugins no están disponibles".to_string())
    }
}

fn ruta(r: &str) -> Res<PathBuf> {
    let p = PathBuf::from(r);
    if !p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return Err(format!("Ruta no válida: {r}"));
    }
    Ok(p)
}

#[tauri::command]
pub fn plugins(estado: State<'_, Arc<EstadoPlugins>>) -> Vec<InfoPlugin> {
    estado.info()
}

/// Lee y compila un plugin sin instalarlo, para mostrar sus permisos antes de aceptar.
#[tauri::command]
pub async fn revisar_plugin(estado: State<'_, Arc<EstadoPlugins>>, carpeta: String) -> Res<Manifiesto> {
    let motor = estado.motor()?;
    let c = ruta(&carpeta)?;
    bloqueante(move || motor.cargar(&c).map(|p| p.manifiesto).map_err(texto)).await
}

/// Copia el manifiesto y el módulo a la carpeta de plugins y lo activa.
#[tauri::command]
pub async fn instalar_plugin(estado: State<'_, Arc<EstadoPlugins>>, carpeta: String) -> Res<Vec<InfoPlugin>> {
    let e = estado.inner().clone();
    let c = ruta(&carpeta)?;
    bloqueante(move || {
        let motor = e.motor()?;
        let p = motor.cargar(&c).map_err(texto)?;
        let base = e.dir.as_ref().ok_or("Sin carpeta de datos")?;
        let destino = base.join(&p.manifiesto.id);
        if destino == c {
            return Err("El plugin ya está instalado desde esta carpeta".into());
        }
        fs::create_dir_all(&destino).map_err(texto)?;
        for f in [MANIFIESTO, MODULO] {
            let tmp = destino.join(format!(".{f}.tmp"));
            fs::copy(c.join(f), &tmp).and_then(|_| fs::rename(&tmp, destino.join(f))).map_err(texto)?;
        }
        let instalado = Arc::new(p.reubicar(&destino));
        let id = instalado.manifiesto.id.clone();
        {
            let mut v = e.plugins.write();
            v.retain(|x| x.manifiesto.id != id);
            v.push(instalado);
            v.sort_by_key(|p| p.manifiesto.nombre.to_lowercase());
        }
        e.activos.write().insert(id);
        e.guardar_activos()?;
        Ok(e.info())
    })
    .await
}

#[tauri::command]
pub fn activar_plugin(estado: State<'_, Arc<EstadoPlugins>>, id: String, activo: bool) -> Res<Vec<InfoPlugin>> {
    if activo {
        estado.activos.write().insert(id);
    } else {
        estado.activos.write().remove(&id);
    }
    estado.guardar_activos()?;
    Ok(estado.info())
}

/// Envía la copia instalada a la papelera (el original del usuario no se toca).
#[tauri::command]
pub async fn desinstalar_plugin(estado: State<'_, Arc<EstadoPlugins>>, id: String) -> Res<Vec<InfoPlugin>> {
    let e = estado.inner().clone();
    bloqueante(move || {
        let p = e.plugins.read().iter().find(|p| p.manifiesto.id == id).cloned().ok_or("Plugin no encontrado")?;
        Nativo.enviar(std::slice::from_ref(&p.carpeta)).map_err(texto)?;
        e.plugins.write().retain(|x| x.manifiesto.id != id);
        e.activos.write().remove(&id);
        e.guardar_activos()?;
        Ok(e.info())
    })
    .await
}

/// Texto UTF-8 de un archivo pequeño, o `None` si es grande o binario.
fn leer_texto(p: &Path, tamano: u64) -> Option<String> {
    if tamano > TEXTO_MAX {
        return None;
    }
    let mut b = Vec::with_capacity(tamano as usize);
    fs::File::open(p).ok()?.take(TEXTO_MAX).read_to_end(&mut b).ok()?;
    if b.iter().take(8000).any(|&x| x == 0) {
        return None;
    }
    String::from_utf8(b).ok()
}

#[tauri::command]
pub async fn ejecutar_plugin(
    estado: State<'_, Arc<EstadoPlugins>>,
    id: String,
    accion: String,
    rutas: Vec<String>,
    carpeta: String,
) -> Res<ResultadoPlugin> {
    let e = estado.inner().clone();
    if rutas.len() > ELEMENTOS_MAX {
        return Err(format!("Elige como mucho {ELEMENTOS_MAX} elementos"));
    }
    let rutas: Vec<PathBuf> = rutas.iter().map(|r| ruta(r)).collect::<Res<_>>()?;
    bloqueante(move || {
        if !e.activos.read().contains(&id) {
            return Err("El plugin está desactivado".into());
        }
        let p = e.plugins.read().iter().find(|p| p.manifiesto.id == id).cloned().ok_or("Plugin no encontrado")?;
        if !p.manifiesto.acciones.iter().any(|a| a.id == accion) {
            return Err("Acción desconocida".into());
        }
        let leer = p.manifiesto.tiene(Permiso::LeerContenido);
        let elementos: Vec<Elemento> = rutas
            .iter()
            .filter_map(|r| {
                let m = fs::metadata(r).ok()?;
                let tamano = if m.is_dir() { 0 } else { m.len() };
                Some(Elemento {
                    ruta: r.to_string_lossy().into_owned(),
                    nombre: r.file_name()?.to_string_lossy().into_owned(),
                    extension: if m.is_dir() {
                        String::new()
                    } else {
                        r.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default()
                    },
                    tamano,
                    es_dir: m.is_dir(),
                    texto: if leer && m.is_file() { leer_texto(r, tamano) } else { None },
                })
            })
            .collect();
        let motor = e.motor()?;
        let entrada = Entrada { accion, carpeta, elementos };
        let s = motor.ejecutar(&p, &entrada).map_err(texto)?;

        // Solo puede renombrar si lo declaró, y solo lo que recibió.
        let mut propuestas = Vec::new();
        if !s.renombrar.is_empty() {
            if !p.manifiesto.tiene(Permiso::Renombrar) {
                return Err("El plugin intentó renombrar sin tener ese permiso".into());
            }
            let recibidas: HashMap<&str, &PathBuf> = rutas.iter().map(|r| (r.to_str().unwrap_or_default(), r)).collect();
            let mut pares = Vec::new();
            for c in &s.renombrar {
                let r = recibidas
                    .get(c.ruta.as_str())
                    .ok_or_else(|| format!("El plugin propuso renombrar «{}», que no le fue enviado", c.ruta))?;
                pares.push(((*r).clone(), c.nuevo.clone()));
            }
            propuestas = renombrado::proponer_nombres(&pares);
        }
        let corta = |t: String, n: usize| if t.chars().count() > n { t.chars().take(n).collect() } else { t };
        Ok(ResultadoPlugin {
            mensaje: s.mensaje.map(|m| corta(m, 300)),
            texto: s.texto.map(|t| TextoSalida { titulo: corta(t.titulo, 120), contenido: t.contenido }),
            propuestas,
        })
    })
    .await
}

/// Aplica nombres revisados por el usuario, en dos fases y con deshacer.
#[tauri::command]
pub async fn aplicar_nombres(cola: State<'_, Arc<Cola>>, pares: Vec<(String, String)>) -> Res<usize> {
    let cola = cola.inner().clone();
    let pares: Vec<(PathBuf, String)> = pares.into_iter().map(|(r, n)| Ok((ruta(&r)?, n))).collect::<Res<_>>()?;
    bloqueante(move || {
        let propuestas = renombrado::proponer_nombres(&pares);
        let pasos = renombrado::aplicar(&propuestas).map_err(texto)?;
        let n = pasos.len() / 2;
        let rutas: Vec<String> = pares.iter().map(|(r, _)| r.to_string_lossy().into_owned()).collect();
        invalidar(&rutas, None);
        cola.registrar(Accion::RenombrarVarios { pares: pasos });
        Ok(n)
    })
    .await
}
