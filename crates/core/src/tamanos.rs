//! Cálculo del tamaño de carpetas en segundo plano, en paralelo, cancelable y con caché.

use parking_lot::{Mutex, RwLock};
use rayon::prelude::*;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

/// Tamaños calculados: ruta → (bytes, cuándo).
static CACHE: LazyLock<RwLock<HashMap<PathBuf, (u64, Instant)>>> = LazyLock::new(Default::default);
/// Trabajo en curso por canal (un canal = un panel de una ventana).
static TRABAJOS: LazyLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = LazyLock::new(Default::default);

/// Pasado este tiempo, un tamaño en caché se muestra pero se vuelve a calcular.
const FRESCO: Duration = Duration::from_secs(90);
/// Se guardan en caché también las subcarpetas hasta esta profundidad: entrar en ellas es instantáneo.
const PROF_CACHE: usize = 3;

pub fn en_cache(ruta: &str) -> Option<u64> {
    CACHE.read().get(Path::new(ruta)).map(|(t, _)| *t)
}

fn fresco(ruta: &Path) -> Option<u64> {
    CACHE.read().get(ruta).filter(|(_, i)| i.elapsed() < FRESCO).map(|(t, _)| *t)
}

/// Borra la ruta y todos sus antecesores de la caché (su tamaño cambió).
pub fn invalidar(ruta: &Path) {
    let mut c = CACHE.write();
    let mut p = Some(ruta);
    while let Some(x) = p {
        c.remove(x);
        p = x.parent();
    }
}

/// Tamaño recursivo de una carpeta. `None` si se canceló. Corre en el pool de fondo.
pub fn calcular(ruta: &Path, cancelar: &AtomicBool) -> Option<u64> {
    crate::fondo::instalar(|| recorrer(ruta, cancelar, 0))
}

/// Cada cuántas entradas de una misma carpeta se vuelve a mirar si hay que cancelar.
const REVISAR_CADA: usize = 512;

fn recorrer(ruta: &Path, cancelar: &AtomicBool, prof: usize) -> Option<u64> {
    if cancelar.load(Ordering::Relaxed) {
        return None;
    }
    if prof > 0 {
        if let Some(t) = fresco(ruta) {
            return Some(t);
        }
    }
    let Ok(lectura) = fs::read_dir(ruta) else { return Some(0) };
    let mut archivos = 0u64;
    let mut subdirs = Vec::new();
    for (n, e) in lectura.flatten().enumerate() {
        // Una carpeta con cientos de miles de archivos no debe retrasar la cancelación.
        if n % REVISAR_CADA == REVISAR_CADA - 1 && cancelar.load(Ordering::Relaxed) {
            return None;
        }
        let Ok(ft) = e.file_type() else { continue };
        // No seguir enlaces ni puntos de reanálisis: evita bucles y contar dos veces.
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            subdirs.push(e.path());
        } else if let Ok(m) = e.metadata() {
            archivos += m.len();
        }
    }
    let sub: Option<u64> = subdirs
        .par_iter()
        .map(|d| recorrer(d, cancelar, prof + 1))
        .try_fold(|| 0u64, |a, b| b.map(|b| a + b))
        .try_reduce(|| 0, |a, b| Some(a + b));
    let total = archivos + sub?;
    if prof <= PROF_CACHE {
        CACHE.write().insert(ruta.to_path_buf(), (total, Instant::now()));
    }
    Some(total)
}

/// Lanza el cálculo de varias carpetas; cancela lo que el mismo canal tuviera en curso.
/// `avisar(ruta, bytes)` se llama por cada carpeta terminada (también si estaba en caché).
pub fn solicitar<F>(canal: String, rutas: Vec<String>, avisar: F)
where
    F: Fn(String, u64) + Send + Sync + 'static,
{
    let cancelar = Arc::new(AtomicBool::new(false));
    if let Some(anterior) = TRABAJOS.lock().insert(canal.clone(), cancelar.clone()) {
        anterior.store(true, Ordering::Relaxed);
    }
    std::thread::spawn(move || {
        // Primero las que ya están en caché, para que la interfaz las muestre al instante.
        let (listas, pendientes): (Vec<_>, Vec<_>) = rutas.into_iter().partition(|r| fresco(Path::new(r)).is_some());
        for r in listas {
            if let Some(t) = fresco(Path::new(&r)) {
                avisar(r, t);
            }
        }
        crate::fondo::instalar(|| {
            pendientes.par_iter().for_each(|r| {
                if let Some(t) = recorrer(Path::new(r), &cancelar, 0) {
                    avisar(r.clone(), t);
                }
            });
        });
        let mut t = TRABAJOS.lock();
        if t.get(&canal).is_some_and(|c| Arc::ptr_eq(c, &cancelar)) {
            t.remove(&canal);
        }
    });
}

pub fn cancelar(canal: &str) {
    if let Some(c) = TRABAJOS.lock().remove(canal) {
        c.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suma_recursiva_y_cache() {
        let d = std::env::temp_dir().join(format!("hialo_tam_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("a/b")).unwrap();
        fs::write(d.join("x"), vec![0u8; 100]).unwrap();
        fs::write(d.join("a/y"), vec![0u8; 50]).unwrap();
        fs::write(d.join("a/b/z"), vec![0u8; 7]).unwrap();
        assert_eq!(calcular(&d, &AtomicBool::new(false)), Some(157));
        assert_eq!(en_cache(d.join("a").to_str().unwrap()), Some(57));
        invalidar(&d.join("a/b"));
        assert_eq!(en_cache(d.to_str().unwrap()), None);
        assert_eq!(calcular(&d, &AtomicBool::new(true)), None);
    }
}
