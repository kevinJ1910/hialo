//! Búsqueda recursiva en paralelo (jwalk), en segundo plano y cancelable.
//! Los resultados se acumulan en `listado` para que la interfaz los ordene y filtre igual que una carpeta.

use hialo_core::listado;
use hialo_core::modelo::entrada_con_meta;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

const MAX_RESULTADOS: usize = 10_000;
static TRABAJOS: LazyLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = LazyLock::new(Default::default);

/// `progreso(n, fin)` se llama como mucho cada 150 ms y al terminar.
pub fn iniciar<F>(canal: String, raiz: String, texto: String, progreso: F)
where
    F: Fn(usize, bool) + Send + 'static,
{
    let cancelar = Arc::new(AtomicBool::new(false));
    if let Some(a) = TRABAJOS.lock().insert(canal.clone(), cancelar.clone()) {
        a.store(true, Ordering::Relaxed);
    }
    listado::guardar_busqueda(&canal, Vec::new());
    std::thread::spawn(move || {
        let q = texto.to_lowercase();
        let mut res = Vec::new();
        let mut ultimo = Instant::now();
        let walker = jwalk::WalkDir::new(&raiz).skip_hidden(false).follow_links(false).min_depth(1).parallelism(crate::paralelismo());
        for e in walker.into_iter().flatten() {
            if cancelar.load(Ordering::Relaxed) {
                return;
            }
            if !e.file_name.to_string_lossy().to_lowercase().contains(&q) {
                continue;
            }
            if let Ok(m) = e.metadata() {
                res.push(entrada_con_meta(&e.path(), &m));
            }
            if res.len() >= MAX_RESULTADOS {
                break;
            }
            if ultimo.elapsed() > Duration::from_millis(150) {
                ultimo = Instant::now();
                listado::guardar_busqueda(&canal, res.clone());
                progreso(res.len(), false);
            }
        }
        if !cancelar.load(Ordering::Relaxed) {
            let n = res.len();
            listado::guardar_busqueda(&canal, res);
            progreso(n, true);
        }
    });
}

pub fn cancelar(canal: &str) {
    if let Some(c) = TRABAJOS.lock().remove(canal) {
        c.store(true, Ordering::Relaxed);
    }
    listado::olvidar_busqueda(canal);
}
