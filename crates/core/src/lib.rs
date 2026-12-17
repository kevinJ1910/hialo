//! Núcleo de Hialo.
//!
//! Esta crate no sabe nada de Tauri ni de la interfaz: recibe rutas y consultas y devuelve datos.
//! Así se puede probar sola, medir con criterion y reutilizar (por ejemplo en una CLI).

pub mod boveda;
pub mod cola;
pub mod comprimir;
pub mod config;
pub mod control;
pub mod duplicados;
pub mod error;
pub mod fondo;
pub mod git;
pub mod historial;
pub mod listado;
pub mod modelo;
pub mod operaciones;
pub mod organizacion;
pub mod proyectos;
pub mod reglas;
pub mod renombrado;
pub mod sincronizacion;
pub mod tamanos;
pub mod uso;
pub mod versiones;

pub use error::{Error, Resultado};
