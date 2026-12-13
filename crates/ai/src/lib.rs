//! Integración de Hialo con Claude (fase 7).
//!
//! Reglas que esta crate cumple siempre:
//! - Está **apagada por defecto**: nada se envía hasta que el usuario la active.
//! - Solo ve las carpetas que el usuario autoriza, y antes de cada envío se muestra el texto exacto
//!   que saldría del equipo ([`tareas::Envio`]).
//! - El contenido de un archivo solo se envía cuando el usuario pide resumir ese archivo.
//! - La IA **propone** cambios; nunca los ejecuta. La aplicación los valida y el usuario los aprueba.
//! - La clave de API vive en el almacén seguro del sistema ([`clave`]), nunca en texto plano, en los
//!   registros ni en el repositorio.
//! - Hay un límite de gasto mensual ([`gasto`]) que se comprueba antes de enviar.

pub mod api;
pub mod clave;
pub mod gasto;
pub mod tareas;

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Modelo que usa Hialo.
pub const MODELO: &str = "claude-opus-5-5";

/// Límite de gasto mensual por defecto, en dólares.
pub const LIMITE_POR_DEFECTO: f64 = 5.0;

/// Errores de la IA, con mensajes listos para la interfaz.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("La IA está apagada. Actívala en Ajustes › IA.")]
    Apagada,
    #[error("No hay clave de API guardada. Añádela en Ajustes › IA.")]
    SinClave,
    #[error("{0}")]
    ClaveMalFormada(&'static str),
    #[error("La carpeta no está autorizada para la IA: {0}")]
    NoAutorizada(String),
    #[error("Almacén de credenciales del sistema: {0}")]
    Almacen(String),
    #[error(
        "Este envío superaría el límite de gasto del mes ({gastado:.2} de {limite:.2} USD). Súbelo en Ajustes › IA si quieres seguir."
    )]
    Limite { gastado: f64, limite: f64 },
    #[error("Claude no puede ayudar con esta petición (la rechazó por seguridad).")]
    Rechazo,
    #[error("La respuesta quedó incompleta por su longitud. Prueba con menos archivos.")]
    Incompleta,
    #[error("La clave de API no es válida o fue revocada.")]
    ClaveInvalida,
    #[error("La clave no tiene permiso para usar este modelo.")]
    SinPermiso,
    #[error("Demasiadas peticiones seguidas; espera un momento y vuelve a intentarlo.")]
    Limitado,
    #[error("El servicio de Claude está saturado; inténtalo en un rato.")]
    Saturado,
    #[error("La API respondió con un error ({0}): {1}")]
    Api(u16, String),
    #[error("No se pudo conectar con la API de Claude: {0}")]
    Red(String),
    #[error("Respuesta inesperada de Claude: {0}")]
    Formato(String),
    #[error("{0}")]
    Validacion(String),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

pub type Resultado<T> = Result<T, Error>;

fn limite_por_defecto() -> f64 {
    LIMITE_POR_DEFECTO
}

/// Permisos que el usuario concede a la IA. Se guardan en `datos/ia.json` (sin la clave).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Permisos {
    /// Interruptor general. `false` por defecto.
    #[serde(default)]
    pub activada: bool,
    /// Carpetas que la IA puede ver. Vacío = ninguna.
    #[serde(default)]
    pub carpetas: Vec<PathBuf>,
    /// Gasto máximo por mes natural, en dólares.
    #[serde(default = "limite_por_defecto")]
    pub limite_mensual_usd: f64,
}

impl Default for Permisos {
    fn default() -> Self {
        Self { activada: false, carpetas: Vec::new(), limite_mensual_usd: LIMITE_POR_DEFECTO }
    }
}

/// Ruta absoluta sin `.` ni `..`.
pub fn ruta_valida(r: &Path) -> Resultado<()> {
    if !r.is_absolute() || r.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return Err(Error::Validacion(format!("Ruta no válida: {}", r.display())));
    }
    Ok(())
}

impl Permisos {
    /// Lee los permisos; si el archivo no existe o está dañado, la IA queda apagada.
    pub fn cargar(archivo: &Path) -> Self {
        fs::read_to_string(archivo).ok().and_then(|t| serde_json::from_str::<Permisos>(&t).ok()).map(|p| p.sanear()).unwrap_or_default()
    }

    pub fn guardar(&self, archivo: &Path) -> Resultado<()> {
        if let Some(d) = archivo.parent() {
            fs::create_dir_all(d)?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| Error::Formato(e.to_string()))?;
        let tmp = archivo.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(tmp, archivo)?;
        Ok(())
    }

    /// Quita carpetas no válidas y deja el límite en un rango razonable.
    fn sanear(mut self) -> Self {
        self.carpetas.retain(|c| ruta_valida(c).is_ok());
        if !self.limite_mensual_usd.is_finite() || self.limite_mensual_usd < 0.0 {
            self.limite_mensual_usd = LIMITE_POR_DEFECTO;
        }
        self
    }

    /// ¿Puede la IA leer `ruta`? Solo si está activada y la ruta está dentro de una carpeta permitida.
    /// Compara por componentes: «/datos/fotos-privadas» no está dentro de «/datos/fotos».
    pub fn puede_ver(&self, ruta: &Path) -> bool {
        self.activada && self.carpeta_de(ruta).is_some()
    }

    /// Carpeta autorizada que contiene `ruta` (sin comprobar el interruptor).
    pub fn carpeta_de(&self, ruta: &Path) -> Option<&Path> {
        if ruta_valida(ruta).is_err() {
            return None;
        }
        self.carpetas.iter().map(PathBuf::as_path).filter(|c| ruta.starts_with(c)).max_by_key(|c| c.components().count())
    }

    /// Como [`Permisos::puede_ver`], pero resolviendo enlaces simbólicos: la ruta real debe seguir
    /// dentro de la carpeta real. Se usa antes de leer el contenido de un archivo.
    pub fn puede_ver_real(&self, ruta: &Path) -> bool {
        let (Some(c), Ok(real)) = (self.carpeta_de(ruta), fs::canonicalize(ruta)) else { return false };
        self.activada && fs::canonicalize(c).is_ok_and(|c| real.starts_with(c))
    }

    /// Comprueba que la IA está activada y puede ver todas las rutas.
    pub fn exigir(&self, rutas: &[PathBuf]) -> Resultado<()> {
        if !self.activada {
            return Err(Error::Apagada);
        }
        match rutas.iter().find(|r| !self.puede_ver(r)) {
            Some(r) => Err(Error::NoAutorizada(r.display().to_string())),
            None => Ok(()),
        }
    }

    pub fn autorizar(&mut self, carpeta: PathBuf) -> Resultado<()> {
        ruta_valida(&carpeta)?;
        if !carpeta.is_dir() {
            return Err(Error::Validacion(format!("No es una carpeta: {}", carpeta.display())));
        }
        if !self.carpetas.contains(&carpeta) {
            self.carpetas.push(carpeta);
            self.carpetas.sort();
        }
        Ok(())
    }

    pub fn revocar(&mut self, carpeta: &Path) {
        self.carpetas.retain(|c| c != carpeta);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ruta absoluta en cualquier sistema («/a/b» no es absoluta en Windows).
    fn abs(r: &str) -> PathBuf {
        let raiz = if cfg!(windows) { "C:\\" } else { "/" };
        Path::new(raiz).join(r.trim_start_matches('/'))
    }

    #[test]
    fn apagada_por_defecto() {
        let p = Permisos::default();
        assert!(!p.activada);
        assert!(p.carpetas.is_empty());
        assert!(!p.puede_ver(Path::new("/")));
        assert!(matches!(p.exigir(&[]), Err(Error::Apagada)));
    }

    #[test]
    fn solo_carpetas_elegidas() {
        let p = Permisos { activada: true, carpetas: vec![abs("datos/fotos")], ..Default::default() };
        assert!(p.puede_ver(&abs("datos/fotos/viaje/a.jpg")));
        assert!(!p.puede_ver(&abs("datos/contratos/a.pdf")));
        assert!(!p.puede_ver(&abs("datos/fotos-privadas/a.jpg")));
        assert!(!p.puede_ver(&abs("datos/fotos/../contratos/a.pdf")));
        assert!(!p.puede_ver(Path::new("datos/fotos/a.jpg")));
        assert!(matches!(p.exigir(&[abs("datos/contratos")]), Err(Error::NoAutorizada(_))));
    }

    #[test]
    fn archivo_danado_deja_la_ia_apagada() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("ia.json");
        fs::write(&f, "{no es json").unwrap();
        assert_eq!(Permisos::cargar(&f), Permisos::default());
        let json = serde_json::json!({ "activada": true, "carpetas": ["relativa", abs("ok")], "limite_mensual_usd": -3 });
        fs::write(&f, json.to_string()).unwrap();
        let p = Permisos::cargar(&f);
        assert_eq!(p.carpetas, vec![abs("ok")]);
        assert_eq!(p.limite_mensual_usd, LIMITE_POR_DEFECTO);
    }

    #[cfg(unix)]
    #[test]
    fn un_enlace_no_saca_de_la_carpeta() {
        let d = tempfile::tempdir().unwrap();
        let dentro = d.path().join("dentro");
        let fuera = d.path().join("fuera");
        fs::create_dir_all(&dentro).unwrap();
        fs::create_dir_all(&fuera).unwrap();
        fs::write(fuera.join("secreto.txt"), "x").unwrap();
        fs::write(dentro.join("nota.txt"), "x").unwrap();
        std::os::unix::fs::symlink(fuera.join("secreto.txt"), dentro.join("enlace.txt")).unwrap();
        let p = Permisos { activada: true, carpetas: vec![dentro.clone()], ..Default::default() };
        assert!(p.puede_ver_real(&dentro.join("nota.txt")));
        assert!(p.puede_ver(&dentro.join("enlace.txt")));
        assert!(!p.puede_ver_real(&dentro.join("enlace.txt")));
    }
}
