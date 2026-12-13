//! Errores del núcleo.
//!
//! Se usa `thiserror` para que cada error tenga un tipo concreto (útil en pruebas y para decidir qué
//! mostrar) y un mensaje en español listo para la interfaz.

use std::io;

/// Errores que pueden ocurrir en las operaciones del núcleo.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("Nombre no válido")]
    NombreInvalido,
    #[error("Ruta no válida: {0}")]
    RutaInvalida(String),
    #[error("Ya existe un elemento con ese nombre")]
    YaExiste,
    #[error("No se puede {0} una carpeta dentro de sí misma")]
    DentroDeSiMisma(&'static str),
    #[error("Archivo binario")]
    Binario,
    #[error("Operación cancelada")]
    Cancelado,
    #[error("No se pudo usar la papelera: {0}")]
    Papelera(String),
    #[error("No hay nada que {0}")]
    HistorialVacio(&'static str),
    #[error("Configuración no válida: {0}")]
    Config(String),
}

/// Atajo para `Result<T, Error>`.
pub type Resultado<T> = Result<T, Error>;
