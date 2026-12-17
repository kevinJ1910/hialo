//! Pool de hilos para el trabajo de disco en segundo plano: tamaños de carpetas, mapa de uso,
//! duplicados, limpieza de proyectos y el recorrido del indexador.
//!
//! Ese trabajo puede tardar minutos (calcular el tamaño de todo `C:\`). Si usara el pool global de
//! rayon lo ocuparía entero y el listado de la carpeta siguiente, que también usa rayon, esperaría
//! a que acabara: la ventana parecía congelada. Con un pool propio y más pequeño, el listado
//! siempre encuentra hilos libres.

use rayon::{ThreadPool, ThreadPoolBuilder};
use std::sync::{Arc, LazyLock};

static POOL: LazyLock<Option<Arc<ThreadPool>>> = LazyLock::new(|| {
    let nucleos = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    // La mitad de los núcleos: el disco suele ser el cuello de botella, no la CPU.
    let hilos = (nucleos / 2).max(2);
    match ThreadPoolBuilder::new().num_threads(hilos).thread_name(|i| format!("hialo-fondo-{i}")).build() {
        Ok(p) => Some(Arc::new(p)),
        Err(e) => {
            tracing::warn!(error = %e, "no se pudo crear el pool de fondo; se usará el global");
            None
        }
    }
});

/// El pool de fondo, si se pudo crear.
pub fn pool() -> Option<Arc<ThreadPool>> {
    POOL.clone()
}

/// Ejecuta `f` dentro del pool de fondo: todo `par_iter` que haga corre en él y no en el global.
pub fn instalar<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    match POOL.as_ref() {
        Some(p) => p.install(f),
        None => f(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rayon::prelude::*;

    #[test]
    fn trabaja_en_el_pool_de_fondo() {
        let nombres: Vec<String> =
            instalar(|| (0..16).into_par_iter().map(|_| std::thread::current().name().unwrap_or("").to_string()).collect());
        if pool().is_some() {
            assert!(nombres.iter().all(|n| n.starts_with("hialo-fondo-")), "{nombres:?}");
        }
    }
}
