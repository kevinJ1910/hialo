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

/// Papelera del sistema para el historial de deshacer.
impl hialo_core::historial::Papelera for Nativo {
    fn enviar(&self, rutas: &[PathBuf]) -> hialo_core::Resultado<()> {
        trash::delete_all(rutas).map_err(|e| hialo_core::Error::Papelera(e.to_string()))
    }

    fn restaurar(&self, rutas: &[PathBuf]) -> hialo_core::Resultado<()> {
        papelera::restaurar(rutas)
    }
}

#[cfg(any(windows, all(unix, not(target_os = "macos"))))]
mod papelera {
    use hialo_core::{Error, Resultado};
    use std::path::PathBuf;

    /// Restaura, para cada ruta, el elemento borrado más recientemente desde esa ubicación.
    pub fn restaurar(rutas: &[PathBuf]) -> Resultado<()> {
        let error = |e: trash::Error| Error::Papelera(e.to_string());
        let items = trash::os_limited::list().map_err(error)?;
        let mut elegidos = Vec::with_capacity(rutas.len());
        for r in rutas {
            let item = items
                .iter()
                .filter(|i| &i.original_path() == r)
                .max_by_key(|i| i.time_deleted)
                .ok_or_else(|| Error::Papelera(format!("«{}» ya no está en la papelera", r.display())))?;
            elegidos.push(item.clone());
        }
        trash::os_limited::restore_all(elegidos).map_err(error)
    }
}

#[cfg(not(any(windows, all(unix, not(target_os = "macos")))))]
mod papelera {
    use hialo_core::{Error, Resultado};
    use std::path::PathBuf;

    pub fn restaurar(_: &[PathBuf]) -> Resultado<()> {
        Err(Error::Papelera("restaurar desde la papelera no está disponible en este sistema".into()))
    }
}

#[cfg(all(test, any(windows, all(unix, not(target_os = "macos")))))]
mod pruebas_papelera {
    use super::*;
    use hialo_core::historial::Papelera;

    /// Envía un archivo a la papelera real y lo restaura (en Linux usa la papelera freedesktop).
    #[test]
    fn enviar_y_restaurar() {
        let d = tempfile::tempdir_in(dirs::home_dir().unwrap_or_else(std::env::temp_dir)).unwrap();
        let f = d.path().join(format!("hialo-papelera-{}.txt", std::process::id()));
        std::fs::write(&f, "hola").unwrap();
        Nativo.enviar(std::slice::from_ref(&f)).unwrap();
        assert!(!f.exists());
        Nativo.restaurar(std::slice::from_ref(&f)).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "hola");
    }
}

/// Número de compilación de Windows (p. ej. 26100); `None` fuera de Windows o si no se sabe.
/// La terminal lo necesita para saber cómo redibuja ConPTY las líneas al cambiar de tamaño.
pub fn compilacion_windows() -> Option<u32> {
    if !cfg!(windows) {
        return None;
    }
    sysinfo::System::kernel_version().and_then(|v| v.rsplit('.').next().and_then(|n| n.trim().parse().ok()))
}

/// Número de procesos cuyo padre es `pid`. Sirve para saber si una terminal tiene un programa en
/// marcha (y entonces no escribir en ella).
pub fn procesos_hijos(pid: u32) -> usize {
    let mut s = sysinfo::System::new();
    s.refresh_processes_specifics(sysinfo::ProcessesToUpdate::All, true, sysinfo::ProcessRefreshKind::nothing());
    let padre = sysinfo::Pid::from_u32(pid);
    s.processes().values().filter(|p| p.parent() == Some(padre)).count()
}
