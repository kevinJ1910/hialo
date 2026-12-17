//! Listado de carpetas con caché, filtros y orden hechos en Rust.

use crate::modelo::{cmp_natural, entrada_con_meta, Entrada, Tipo};
use crate::tamanos;
use crate::Resultado;
use parking_lot::Mutex;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

#[derive(Deserialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Orden {
    #[default]
    Nombre,
    Modificado,
    Tamano,
    Tipo,
    /// Orden de llegada (relevancia de la búsqueda difusa).
    Relevancia,
}

#[derive(Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Filtro {
    /// Vacío = todos los tipos.
    pub tipos: Vec<Tipo>,
    pub tam_min: Option<u64>,
    pub tam_max: Option<u64>,
    /// Rango de fecha de modificación en ms desde epoch.
    pub desde: Option<u64>,
    pub hasta: Option<u64>,
    /// Filtra por nombre (contiene, sin distinguir mayúsculas).
    pub texto: String,
    /// Extensiones admitidas, en minúsculas y sin punto. Vacío = todas.
    pub extensiones: Vec<String>,
    /// La carpeta que contiene el elemento incluye este texto (útil en resultados de búsqueda).
    pub carpeta: String,
}

impl Filtro {
    fn activo(&self) -> bool {
        !self.tipos.is_empty()
            || self.tam_min.is_some()
            || self.tam_max.is_some()
            || self.desde.is_some()
            || self.hasta.is_some()
            || !self.texto.is_empty()
    }

    pub fn acepta(&self, e: &Entrada, texto_min: &str) -> bool {
        if !self.tipos.is_empty() && !self.tipos.contains(&e.tipo) {
            return false;
        }
        if self.tam_min.is_some() || self.tam_max.is_some() {
            // Una carpeta sin tamaño calculado no puede evaluarse todavía: se oculta.
            let Some(t) = e.tamano else { return false };
            if self.tam_min.is_some_and(|m| t < m) || self.tam_max.is_some_and(|m| t > m) {
                return false;
            }
        }
        if self.desde.is_some_and(|d| e.modificado < d) || self.hasta.is_some_and(|h| e.modificado > h) {
            return false;
        }
        if !self.extensiones.is_empty() && !self.extensiones.iter().any(|x| x.trim_start_matches('.').eq_ignore_ascii_case(&e.extension)) {
            return false;
        }
        if !self.carpeta.is_empty() {
            let padre = std::path::Path::new(&e.ruta).parent().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !padre.contains(&self.carpeta.to_lowercase()) {
                return false;
            }
        }
        texto_min.is_empty() || e.clave.contains(texto_min)
    }
}

#[derive(Deserialize, Debug)]
#[serde(tag = "tipo", rename_all = "lowercase")]
pub enum Origen {
    Carpeta {
        ruta: String,
    },
    Busqueda {
        canal: String,
    },
    /// Lista fija de rutas (colecciones y etiquetas). Las que ya no existen se omiten.
    Rutas {
        rutas: Vec<String>,
    },
}

#[derive(Deserialize, Debug)]
pub struct Consulta {
    pub origen: Origen,
    #[serde(default)]
    pub orden: Orden,
    #[serde(default = "verdadero")]
    pub asc: bool,
    #[serde(default)]
    pub ocultos: bool,
    #[serde(default)]
    pub filtro: Filtro,
    /// Volver a leer el disco en lugar de usar la caché.
    #[serde(default)]
    pub forzar: bool,
}

fn verdadero() -> bool {
    true
}

#[derive(Serialize, Debug)]
pub struct Listado {
    pub entradas: Vec<Entrada>,
    /// Elementos en el origen antes de aplicar filtros (sin contar ocultos si no se muestran).
    pub total: usize,
    /// `true` si es un adelanto de una carpeta grande que se sigue leyendo.
    pub parcial: bool,
}

/// Elementos del primer adelanto de una carpeta grande. Basta para llenar la pantalla.
pub const LOTE_INICIAL: usize = 2_000;

const MAX_CACHE: usize = 48;
static CACHE: LazyLock<Mutex<HashMap<PathBuf, Arc<Vec<Entrada>>>>> = LazyLock::new(Default::default);
static BUSQUEDAS: LazyLock<Mutex<HashMap<String, Arc<Vec<Entrada>>>>> = LazyLock::new(Default::default);

pub fn leer_dir(ruta: &str) -> Resultado<Vec<Entrada>> {
    let lectura: Vec<_> = fs::read_dir(ruta)?.filter_map(|e| e.ok()).collect();
    Ok(entradas_de(&lectura))
}

/// Convierte entradas de directorio en [`Entrada`]. En Windows `DirEntry::metadata` no hace una
/// llamada extra al sistema; en Linux sí, por eso se hace en paralelo.
fn entradas_de(lectura: &[fs::DirEntry]) -> Vec<Entrada> {
    let una = |d: &fs::DirEntry| {
        let p = d.path();
        let meta = match d.metadata() {
            Ok(m) if m.file_type().is_symlink() => fs::metadata(&p).unwrap_or(m),
            Ok(m) => m,
            Err(_) => return None,
        };
        Some(entrada_con_meta(&p, &meta))
    };
    // En una carpeta normal repartir el trabajo cuesta más que hacerlo: así una carpeta pequeña
    // nunca espera a que haya hilos libres en el pool de rayon.
    if lectura.len() < EN_PARALELO {
        lectura.iter().filter_map(una).collect()
    } else {
        lectura.par_iter().filter_map(una).collect()
    }
}

/// A partir de cuántas entradas se convierten en paralelo.
const EN_PARALELO: usize = 1024;

fn base_carpeta(ruta: &str, forzar: bool) -> Resultado<Arc<Vec<Entrada>>> {
    let clave = PathBuf::from(ruta);
    if !forzar {
        if let Some(v) = CACHE.lock().get(&clave) {
            return Ok(v.clone());
        }
    }
    let v = Arc::new(leer_dir(ruta)?);
    guardar_en_cache(clave, v.clone());
    Ok(v)
}

pub fn guardar_busqueda(canal: &str, v: Vec<Entrada>) {
    BUSQUEDAS.lock().insert(canal.to_string(), Arc::new(v));
}

pub fn olvidar_busqueda(canal: &str) {
    BUSQUEDAS.lock().remove(canal);
}

/// Quita de la caché las carpetas afectadas por una operación.
pub fn invalidar(rutas: &[PathBuf]) {
    let mut c = CACHE.lock();
    for r in rutas {
        c.remove(r);
    }
}

pub fn ordenar(v: &mut [Entrada], orden: Orden, asc: bool) {
    if orden == Orden::Relevancia {
        return;
    }
    let cmp = |a: &Entrada, b: &Entrada| {
        // Las carpetas siempre van primero, como en el Explorador de Windows.
        b.es_dir.cmp(&a.es_dir).then_with(|| {
            let o = match orden {
                Orden::Nombre | Orden::Relevancia => std::cmp::Ordering::Equal,
                Orden::Modificado => a.modificado.cmp(&b.modificado),
                Orden::Tamano => a.tamano.cmp(&b.tamano),
                Orden::Tipo => a.tipo.cmp(&b.tipo).then_with(|| a.extension.cmp(&b.extension)),
            }
            .then_with(|| cmp_natural(&a.clave, &b.clave));
            if asc {
                o
            } else {
                o.reverse()
            }
        })
    };
    if v.len() > 4096 {
        v.par_sort_unstable_by(cmp);
    } else {
        v.sort_unstable_by(cmp);
    }
}

pub fn consultar(q: &Consulta) -> Resultado<Listado> {
    let base = match &q.origen {
        Origen::Carpeta { ruta } => base_carpeta(ruta, q.forzar)?,
        Origen::Busqueda { canal } => BUSQUEDAS.lock().get(canal).cloned().unwrap_or_default(),
        Origen::Rutas { rutas } => Arc::new(
            rutas
                .par_iter()
                .filter_map(|r| {
                    let p = Path::new(r);
                    fs::metadata(p).ok().map(|m| entrada_con_meta(p, &m))
                })
                .collect(),
        ),
    };
    Ok(aplicar(q, &base, false))
}

/// Como [`consultar`], pero si la carpeta no está en caché y es grande, llama a `adelanto` con las
/// primeras [`LOTE_INICIAL`] entradas (ya filtradas y ordenadas) antes de terminar de leer el resto.
/// Así la interfaz pinta algo en milisegundos aunque la carpeta tenga 100.000 archivos.
pub fn consultar_progresivo(q: &Consulta, adelanto: &mut dyn FnMut(Listado)) -> Resultado<Listado> {
    let Origen::Carpeta { ruta } = &q.origen else { return consultar(q) };
    let clave = PathBuf::from(ruta);
    if !q.forzar && CACHE.lock().contains_key(&clave) {
        return consultar(q);
    }
    let mut lector = fs::read_dir(ruta)?.filter_map(|e| e.ok());
    let primeras: Vec<fs::DirEntry> = lector.by_ref().take(LOTE_INICIAL).collect();
    let mut entradas = entradas_de(&primeras);
    if primeras.len() == LOTE_INICIAL {
        adelanto(aplicar(q, &entradas, true));
        let resto: Vec<fs::DirEntry> = lector.collect();
        entradas.extend(entradas_de(&resto));
    }
    let v = Arc::new(entradas);
    guardar_en_cache(clave, v.clone());
    Ok(aplicar(q, &v, false))
}

fn guardar_en_cache(clave: PathBuf, v: Arc<Vec<Entrada>>) {
    let mut c = CACHE.lock();
    if c.len() >= MAX_CACHE {
        c.clear();
    }
    c.insert(clave, v);
}

/// Filtra, completa tamaños de carpetas conocidos y ordena.
fn aplicar(q: &Consulta, base: &[Entrada], parcial: bool) -> Listado {
    let texto = q.filtro.texto.to_lowercase();
    let filtrar = q.filtro.activo();
    let mut total = 0;
    let mut v: Vec<Entrada> = base
        .iter()
        .filter(|e| q.ocultos || !e.oculto)
        .inspect(|_| total += 1)
        .map(|e| {
            let mut e = e.clone();
            if e.es_dir {
                e.tamano = tamanos::en_cache(&e.ruta);
            }
            e
        })
        .filter(|e| !filtrar || q.filtro.acepta(e, &texto))
        .collect();
    ordenar(&mut v, q.orden, q.asc);
    Listado { entradas: v, total, parcial }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelo::entrada_desde;

    #[test]
    fn orden_natural_y_carpetas_primero() {
        let d = std::env::temp_dir().join(format!("hialo_orden_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("zeta")).unwrap();
        for n in ["img10.png", "img2.png", "a.txt"] {
            fs::write(d.join(n), "x").unwrap();
        }
        let q = Consulta {
            origen: Origen::Carpeta { ruta: d.to_string_lossy().into() },
            orden: Orden::Nombre,
            asc: true,
            ocultos: true,
            filtro: Filtro::default(),
            forzar: true,
        };
        let n: Vec<_> = consultar(&q).unwrap().entradas.into_iter().map(|e| e.nombre).collect();
        assert_eq!(n, ["zeta", "a.txt", "img2.png", "img10.png"]);
    }

    #[test]
    fn adelanto_en_carpetas_grandes() {
        let d = tempfile::tempdir().unwrap();
        for i in 0..(LOTE_INICIAL + 50) {
            fs::write(d.path().join(format!("f{i}")), "x").unwrap();
        }
        let q = Consulta {
            origen: Origen::Carpeta { ruta: d.path().to_string_lossy().into() },
            orden: Orden::Nombre,
            asc: true,
            ocultos: true,
            filtro: Filtro::default(),
            forzar: false,
        };
        let mut adelantos = Vec::new();
        let l = consultar_progresivo(&q, &mut |a| adelantos.push((a.entradas.len(), a.parcial))).unwrap();
        assert_eq!(adelantos, vec![(LOTE_INICIAL, true)]);
        assert_eq!((l.entradas.len(), l.parcial), (LOTE_INICIAL + 50, false));
        // La segunda vez sale de la caché, sin adelanto.
        adelantos.clear();
        consultar_progresivo(&q, &mut |a| adelantos.push((a.entradas.len(), a.parcial))).unwrap();
        assert!(adelantos.is_empty());
    }

    #[test]
    fn filtros_por_tipo_tamano_y_texto() {
        let d = std::env::temp_dir().join(format!("hialo_filtro_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("grande.png"), vec![0u8; 5000]).unwrap();
        fs::write(d.join("chica.png"), "x").unwrap();
        fs::write(d.join("nota.txt"), "x").unwrap();
        let v = leer_dir(d.to_str().unwrap()).unwrap();
        let f = Filtro { tipos: vec![Tipo::Imagen], tam_min: Some(1000), ..Default::default() };
        let r: Vec<_> = v.iter().filter(|e| f.acepta(e, "")).map(|e| e.nombre.as_str()).collect();
        assert_eq!(r, ["grande.png"]);
        let f = Filtro { extensiones: vec![".PNG".into()], ..Default::default() };
        assert_eq!(v.iter().filter(|e| f.acepta(e, "")).count(), 2);
        let f = Filtro { carpeta: "filtro".into(), ..Default::default() };
        assert_eq!(v.iter().filter(|e| f.acepta(e, "")).count(), 3);
        let f = Filtro { carpeta: "otra".into(), ..Default::default() };
        assert_eq!(v.iter().filter(|e| f.acepta(e, "")).count(), 0);
        let f = Filtro { texto: "NOTA".into(), ..Default::default() };
        assert_eq!(v.iter().filter(|e| f.acepta(e, "nota")).count(), 1);
        assert!(entrada_desde(&d.join("nota.txt")).unwrap().tipo == Tipo::Documento);
    }
}
