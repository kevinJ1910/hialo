//! Búsqueda de archivos de Hialo.
//!
//! Hoy contiene la búsqueda recursiva en paralelo con `jwalk`. En la fase 2 se añade aquí el índice
//! persistente (SQLite + `notify`), la búsqueda difusa con `nucleo` y la búsqueda en contenido con `tantivy`.

pub mod busqueda;
pub mod contenido;
pub mod indice;
pub mod servicio;
pub mod vigilancia;

/// Paralelismo de los recorridos con `jwalk`: el pool de fondo de `hialo-core`, para que indexar
/// el disco al arrancar o buscar por nombre no ocupe el pool global que usa el listado de carpetas.
/// Sin `busy_timeout`: se recorre desde un hilo propio, así que no hay riesgo de bloqueo mutuo y
/// un pool ocupado (calculando tamaños) solo hace esperar, no corta el recorrido a medias.
pub(crate) fn paralelismo() -> jwalk::Parallelism {
    match hialo_core::fondo::pool() {
        Some(pool) => jwalk::Parallelism::RayonExistingPool { pool, busy_timeout: None },
        None => jwalk::Parallelism::RayonDefaultPool { busy_timeout: std::time::Duration::from_secs(1) },
    }
}
