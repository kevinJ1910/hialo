//! Todo lo que depende del sistema operativo, detrás del trait [`Sistema`].
//!
//! La implementación [`Nativo`] usa crates multiplataforma (`sysinfo`, `dirs`, `trash`, `open`), así
//! que funciona en Windows y también en Linux, donde corre el CI. Lo exclusivo de Windows (diario USN,
//! iconos y menú contextual del shell) se añadirá en módulos `#[cfg(windows)]` dentro de esta crate.

use serde::Serialize;
use std::path::{Path, PathBuf};

/// Errores de las funciones del sistema.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("No se pudo enviar a la papelera: {0}")]
    Papelera(String),
    #[error("No se pudo abrir: {0}")]
    Abrir(#[from] std::io::Error),
}

/// Una unidad o volumen montado.
#[derive(Debug, Clone, Serialize)]
pub struct Unidad {
    pub nombre: String,
    pub punto_montaje: String,
    pub total: u64,
    pub libre: u64,
}

/// Una carpeta conocida (Escritorio, Descargas…) para el lateral.
#[derive(Debug, Clone, Serialize)]
pub struct Acceso {
    pub nombre: String,
    pub ruta: String,
    pub icono: String,
}

/// Funciones del sistema operativo que usa Hialo.
pub trait Sistema: Send + Sync {
    /// Unidades montadas con su espacio total y libre.
    fn unidades(&self) -> Vec<Unidad>;
    /// Carpetas conocidas del usuario que existen.
    fn accesos_rapidos(&self) -> Vec<Acceso>;
    /// Envía a la papelera (nunca borra de forma definitiva).
    fn a_papelera(&self, rutas: &[PathBuf]) -> Result<(), Error>;
    /// Abre con la aplicación predeterminada, sin esperar a que se cierre.
    fn abrir(&self, ruta: &Path) -> Result<(), Error>;
}

/// Implementación para el sistema en el que corre Hialo.
#[derive(Debug, Default, Clone, Copy)]
pub struct Nativo;

impl Sistema for Nativo {
    fn unidades(&self) -> Vec<Unidad> {
        sysinfo::Disks::new_with_refreshed_list()
            .iter()
            .map(|d| {
                let montaje = d.mount_point().to_string_lossy().into_owned();
                let nombre = d.name().to_string_lossy().into_owned();
                Unidad {
                    nombre: if nombre.is_empty() { montaje.clone() } else { nombre },
                    punto_montaje: montaje,
                    total: d.total_space(),
                    libre: d.available_space(),
                }
            })
            .collect()
    }

    fn accesos_rapidos(&self) -> Vec<Acceso> {
        let candidatos: [(&str, Option<PathBuf>, &str); 7] = [
            ("Inicio", dirs::home_dir(), "home"),
            ("Escritorio", dirs::desktop_dir(), "desktop"),
            ("Descargas", dirs::download_dir(), "download"),
            ("Documentos", dirs::document_dir(), "document"),
            ("Imágenes", dirs::picture_dir(), "image"),
            ("Música", dirs::audio_dir(), "music"),
            ("Vídeos", dirs::video_dir(), "video"),
        ];
        candidatos
            .into_iter()
            .filter_map(|(n, p, i)| {
                p.filter(|p| p.exists()).map(|p| Acceso { nombre: n.into(), ruta: p.to_string_lossy().into_owned(), icono: i.into() })
            })
            .collect()
    }

    fn a_papelera(&self, rutas: &[PathBuf]) -> Result<(), Error> {
        trash::delete_all(rutas).map_err(|e| Error::Papelera(e.to_string()))
    }

    fn abrir(&self, ruta: &Path) -> Result<(), Error> {
        // `open` lanza el programa asociado sin pasar por un shell con texto construido a mano.
        open::that_detached(ruta)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accesos_existen() {
        for a in Nativo.accesos_rapidos() {
            assert!(Path::new(&a.ruta).exists());
        }
    }
}
