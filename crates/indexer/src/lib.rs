//! Búsqueda de archivos de Hialo.
//!
//! Hoy contiene la búsqueda recursiva en paralelo con `jwalk`. En la fase 2 se añade aquí el índice
//! persistente (SQLite + `notify`), la búsqueda difusa con `nucleo` y la búsqueda en contenido con `tantivy`.

pub mod busqueda;
pub mod contenido;
pub mod indice;
pub mod servicio;
pub mod vigilancia;
