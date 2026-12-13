//! Configuración persistente en TOML.
//!
//! Se guarda en el directorio de configuración del sistema
//! (en Windows `%APPDATA%\kevinJ1910\Hialo\config\config.toml`).
//! Si el archivo no existe se usan los valores por defecto; si está dañado se renombra a
//! `config.toml.danado` y se arranca con los valores por defecto, para no perder la copia del usuario.

use crate::{Error, Resultado};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const ARCHIVO: &str = "config.toml";

/// Configuración completa de Hialo.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub indice: Indice,
    pub registro: Registro,
    pub herramientas: Herramientas,
}

/// Herramientas para desarrolladores: editor externo y terminal integrada.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Herramientas {
    /// Programa del editor (nombre en el PATH o ruta completa). Vacío = el primero que se detecte.
    pub editor: String,
    /// Argumentos del editor. `{ruta}` se sustituye por la ruta; si no aparece, la ruta va al final.
    /// Cada elemento es un argumento: nunca pasa por un intérprete de comandos.
    pub argumentos: Vec<String>,
    /// Intérprete de la terminal integrada. Vacío = PowerShell 7, Windows PowerShell o `$SHELL`.
    pub terminal: String,
    /// La terminal cambia de carpeta al navegar (solo si no hay un programa en marcha).
    pub seguir_carpeta: bool,
}

impl Default for Herramientas {
    fn default() -> Self {
        Self { editor: String::new(), argumentos: vec!["{ruta}".into()], terminal: String::new(), seguir_carpeta: true }
    }
}

/// Índice de búsqueda instantánea.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Indice {
    pub activado: bool,
    /// Indexar también el contenido de archivos de texto, código y PDF.
    pub contenido: bool,
    /// Carpetas que se indexan. Vacío = la carpeta personal.
    pub raices: Vec<PathBuf>,
    /// Nombres de carpeta que no se recorren.
    pub excluir: Vec<String>,
}

impl Default for Indice {
    fn default() -> Self {
        Self {
            activado: true,
            contenido: true,
            raices: Vec::new(),
            excluir: [".git", "node_modules", "target", "AppData", "$Recycle.Bin", "System Volume Information", ".cache", ".Trash"]
                .map(String::from)
                .to_vec(),
        }
    }
}

/// Comportamiento general del explorador.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// Mostrar archivos y carpetas ocultos.
    pub mostrar_ocultos: bool,
    /// Calcular el tamaño de las carpetas en segundo plano.
    pub tamanos_carpetas: bool,
    /// Generar miniaturas de imágenes.
    pub miniaturas: bool,
    /// Carpeta con la que se abre Hialo. Vacío = carpeta personal.
    pub carpeta_inicial: String,
}

/// Opciones del registro de diagnóstico (nunca incluye contenido de archivos ni secretos).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Registro {
    /// Nivel mínimo: `error`, `warn`, `info`, `debug` o `trace`.
    pub nivel: String,
}

impl Default for General {
    fn default() -> Self {
        Self { mostrar_ocultos: false, tamanos_carpetas: true, miniaturas: true, carpeta_inicial: String::new() }
    }
}

impl Default for Registro {
    fn default() -> Self {
        Self { nivel: "info".into() }
    }
}

/// Directorios estándar de Hialo según el sistema operativo.
#[derive(Debug, Clone)]
pub struct Rutas {
    pub config: PathBuf,
    pub datos: PathBuf,
    pub cache: PathBuf,
}

impl Rutas {
    /// Rutas del sistema (`None` si el sistema no tiene carpeta personal).
    pub fn sistema() -> Option<Self> {
        let p = directories::ProjectDirs::from("com", "kevinJ1910", "Hialo")?;
        Some(Self { config: p.config_dir().to_path_buf(), datos: p.data_local_dir().to_path_buf(), cache: p.cache_dir().to_path_buf() })
    }

    /// Ruta del archivo de configuración.
    pub fn archivo_config(&self) -> PathBuf {
        self.config.join(ARCHIVO)
    }
}

impl Config {
    /// Lee la configuración de `ruta`. Nunca falla: ante un problema usa los valores por defecto.
    pub fn cargar(ruta: &Path) -> Self {
        match fs::read_to_string(ruta) {
            Ok(texto) => match toml::from_str(&texto) {
                Ok(c) => c,
                Err(e) => {
                    tracing::warn!(error = %e, "configuración dañada; se guarda una copia y se usan valores por defecto");
                    let _ = fs::rename(ruta, ruta.with_extension("toml.danado"));
                    Self::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                tracing::warn!(error = %e, "no se pudo leer la configuración");
                Self::default()
            }
        }
    }

    /// Guarda de forma atómica: escribe un temporal y lo renombra, así un corte de luz no deja el archivo a medias.
    pub fn guardar(&self, ruta: &Path) -> Resultado<()> {
        let texto = toml::to_string_pretty(self).map_err(|e| Error::Config(e.to_string()))?;
        if let Some(dir) = ruta.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = ruta.with_extension("toml.tmp");
        fs::write(&tmp, texto)?;
        fs::rename(&tmp, ruta)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ida_y_vuelta() {
        let d = tempfile::tempdir().unwrap();
        let ruta = d.path().join("sub").join(ARCHIVO);
        assert_eq!(Config::cargar(&ruta), Config::default());
        let mut c = Config::default();
        c.general.mostrar_ocultos = true;
        c.registro.nivel = "debug".into();
        c.guardar(&ruta).unwrap();
        assert_eq!(Config::cargar(&ruta), c);
    }

    #[test]
    fn campos_que_faltan_usan_valores_por_defecto() {
        let d = tempfile::tempdir().unwrap();
        let ruta = d.path().join(ARCHIVO);
        fs::write(&ruta, "[general]\nmostrar_ocultos = true\n").unwrap();
        let c = Config::cargar(&ruta);
        assert!(c.general.mostrar_ocultos && c.general.miniaturas);
        assert_eq!(c.registro.nivel, "info");
    }

    #[test]
    fn archivo_danado_se_conserva() {
        let d = tempfile::tempdir().unwrap();
        let ruta = d.path().join(ARCHIVO);
        fs::write(&ruta, "esto no es toml [[[").unwrap();
        assert_eq!(Config::cargar(&ruta), Config::default());
        assert!(d.path().join("config.toml.danado").exists());
    }
}
