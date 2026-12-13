//! Integración de Hialo con Claude (se implementa en la fase 7).
//!
//! Reglas que esta crate debe cumplir siempre:
//! - Está **apagada por defecto**: nada se envía hasta que el usuario la active.
//! - Solo ve las carpetas que el usuario elige y muestra qué datos se envían.
//! - La IA **propone** cambios; nunca los ejecuta. Cada cambio lo aprueba o rechaza el usuario.
//! - La clave de API vive en el almacén seguro del sistema (`keyring`), nunca en texto plano ni en el repositorio.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Permisos que el usuario concede a la IA.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Permisos {
    /// Interruptor general. `false` por defecto.
    pub activada: bool,
    /// Carpetas que la IA puede ver. Vacío = ninguna.
    pub carpetas: Vec<PathBuf>,
}

impl Permisos {
    /// ¿Puede la IA leer `ruta`? Solo si está activada y la ruta está dentro de una carpeta permitida.
    pub fn puede_ver(&self, ruta: &std::path::Path) -> bool {
        self.activada && self.carpetas.iter().any(|c| ruta.starts_with(c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apagada_por_defecto() {
        let p = Permisos::default();
        assert!(!p.activada);
        assert!(!p.puede_ver(std::path::Path::new("/")));
    }

    #[test]
    fn solo_carpetas_elegidas() {
        let p = Permisos { activada: true, carpetas: vec!["/datos/fotos".into()] };
        assert!(p.puede_ver(std::path::Path::new("/datos/fotos/viaje/a.jpg")));
        assert!(!p.puede_ver(std::path::Path::new("/datos/contratos/a.pdf")));
        assert!(!p.puede_ver(std::path::Path::new("/datos/fotos-privadas/a.jpg")));
    }
}
