//! Errores del núcleo.
//!
//! Se usa `thiserror` para que cada error tenga un tipo concreto (útil en pruebas y para decidir qué
//! mostrar) y un mensaje en español listo para la interfaz.

use std::io;

/// Errores que pueden ocurrir en las operaciones del núcleo.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}", mensaje_io(.0))]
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
    #[error("Error en la base de datos local: {0}")]
    BaseDatos(String),
    #[error("{0}")]
    Regla(String),
    #[error("Git: {0}")]
    Git(String),
    #[error("{0}")]
    Boveda(String),
    #[error("Archivo ZIP: {0}")]
    Zip(String),
}

/// Mensaje en español para los errores de disco más comunes; el resto se muestra tal cual.
fn mensaje_io(e: &io::Error) -> String {
    use io::ErrorKind::*;
    let m = match e.kind() {
        PermissionDenied => "No tienes permiso para acceder a esta ubicación",
        NotFound => "No se encontró el archivo o la carpeta (¿se movió o se desconectó la unidad?)",
        AlreadyExists => "Ya existe un elemento con ese nombre",
        StorageFull => "No queda espacio en el disco",
        ReadOnlyFilesystem => "La unidad es de solo lectura",
        DirectoryNotEmpty => "La carpeta no está vacía",
        InvalidFilename => "El nombre o la ruta no son válidos (¿demasiado larga?)",
        ResourceBusy => "El archivo está en uso por otro programa",
        CrossesDevices => "No se puede mover directamente entre unidades",
        _ => return e.to_string(),
    };
    m.to_string()
}

/// Atajo para `Result<T, Error>`.
pub type Resultado<T> = Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mensajes_en_espanol() {
        let e: Error = io::Error::from(io::ErrorKind::PermissionDenied).into();
        assert_eq!(e.to_string(), "No tienes permiso para acceder a esta ubicación");
        let e: Error = io::Error::other("otro").into();
        assert_eq!(e.to_string(), "otro");
    }
}
