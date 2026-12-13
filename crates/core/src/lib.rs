//! Núcleo de Hialo.
//!
//! Esta crate no sabe nada de Tauri ni de la interfaz: recibe rutas y consultas y devuelve datos.
//! Así se puede probar sola, medir con criterion y reutilizar (por ejemplo en una CLI).

pub mod config;
pub mod error;
pub mod listado;
pub mod modelo;
pub mod operaciones;
pub mod tamanos;

pub use error::{Error, Resultado};
