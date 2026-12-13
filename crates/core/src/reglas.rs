//! Reglas de organización: «en esta carpeta, si un archivo cumple X, haz Y».
//!
//! Primero siempre se simulan ([`simular`]): la interfaz muestra qué pasaría y el usuario confirma.
//! Las acciones van por la cola normal, así que se pueden deshacer. Nada se borra: «papelera» envía a
//! la papelera del sistema.

use crate::modelo;
use crate::{Error, Resultado};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Condicion {
    /// Extensiones sin punto, en minúsculas («pdf», «jpg»).
    Extension {
        lista: Vec<String>,
    },
    NombreContiene {
        texto: String,
    },
    TamanoMayor {
        bytes: u64,
    },
    TamanoMenor {
        bytes: u64,
    },
    /// Modificado hace más de `dias` días.
    MasAntiguo {
        dias: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum AccionRegla {
    Mover { destino: String },
    Copiar { destino: String },
    Etiquetar { marca: i64 },
    Papelera,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Regla {
    pub id: String,
    pub nombre: String,
    /// Carpeta que se revisa (sin subcarpetas).
    pub carpeta: String,
    /// Todas deben cumplirse.
    pub condiciones: Vec<Condicion>,
    pub accion: AccionRegla,
    /// Se aplica sola cuando llegan archivos nuevos a la carpeta.
    #[serde(default)]
    pub automatica: bool,
}

/// Lo que haría la regla con un archivo.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Paso {
    pub ruta: String,
    pub nombre: String,
    pub tamano: u64,
    /// Ruta final al mover o copiar.
    pub destino: Option<String>,
    /// El paso no se hará (p. ej. ya existe en el destino).
    pub omitido: Option<String>,
}

/// Una ruta es segura si es absoluta y no tiene componentes `..` (evita salir de la carpeta indicada).
pub fn ruta_segura(r: &str) -> Resultado<PathBuf> {
    let p = PathBuf::from(r.trim());
    if r.trim().is_empty() || !p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return Err(Error::RutaInvalida(r.to_string()));
    }
    Ok(p)
}

pub fn validar(r: &Regla) -> Resultado<()> {
    if r.nombre.trim().is_empty() || r.nombre.chars().count() > 80 {
        return Err(Error::Regla("La regla necesita un nombre (máx. 80 caracteres)".into()));
    }
    if r.id.is_empty() || r.id.len() > 64 || !r.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(Error::Regla("Identificador de regla no válido".into()));
    }
    let carpeta = ruta_segura(&r.carpeta)?;
    if !carpeta.is_dir() {
        return Err(Error::Regla(format!("La carpeta «{}» no existe", r.carpeta)));
    }
    if r.condiciones.is_empty() {
        return Err(Error::Regla("Añade al menos una condición".into()));
    }
    if let AccionRegla::Mover { destino } | AccionRegla::Copiar { destino } = &r.accion {
        let d = ruta_segura(destino)?;
        if d == carpeta {
            return Err(Error::Regla("El destino no puede ser la misma carpeta".into()));
        }
    }
    Ok(())
}

impl Condicion {
    fn cumple(&self, nombre: &str, ext: &str, tamano: u64, modificado: u64, ahora: u64) -> bool {
        match self {
            Condicion::Extension { lista } => lista.iter().any(|e| e.trim_start_matches('.').eq_ignore_ascii_case(ext)),
            Condicion::NombreContiene { texto } => nombre.to_lowercase().contains(&texto.to_lowercase()),
            Condicion::TamanoMayor { bytes } => tamano > *bytes,
            Condicion::TamanoMenor { bytes } => tamano < *bytes,
            Condicion::MasAntiguo { dias } => ahora.saturating_sub(modificado) > dias.saturating_mul(86_400_000),
        }
    }
}

/// Qué archivos de la carpeta cumplen la regla y qué se haría con cada uno. No toca nada.
pub fn simular(r: &Regla) -> Resultado<Vec<Paso>> {
    validar(r)?;
    let ahora = modelo::ms(Ok(std::time::SystemTime::now()));
    let mut pasos = Vec::new();
    for e in fs::read_dir(&r.carpeta)?.flatten() {
        let Ok(m) = e.metadata() else { continue };
        if !m.is_file() {
            continue;
        }
        let nombre = e.file_name().to_string_lossy().into_owned();
        // Archivos de descarga a medias o temporales: se dejan en paz.
        let ext = Path::new(&nombre).extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        if matches!(ext.as_str(), "crdownload" | "part" | "partial" | "tmp" | "download") || nombre.starts_with(".hialo-") {
            continue;
        }
        if !r.condiciones.iter().all(|c| c.cumple(&nombre, &ext, m.len(), modelo::ms(m.modified()), ahora)) {
            continue;
        }
        let destino = match &r.accion {
            AccionRegla::Mover { destino } | AccionRegla::Copiar { destino } => Some(Path::new(destino).join(&nombre)),
            _ => None,
        };
        let omitido = destino.as_ref().filter(|d| d.exists()).map(|_| "Ya existe en el destino".to_string());
        pasos.push(Paso {
            ruta: e.path().to_string_lossy().into_owned(),
            nombre,
            tamano: m.len(),
            destino: destino.map(|d| d.to_string_lossy().into_owned()),
            omitido,
        });
    }
    pasos.sort_by(|a, b| a.nombre.cmp(&b.nombre));
    Ok(pasos)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regla(carpeta: &Path, destino: &Path) -> Regla {
        Regla {
            id: "r-1".into(),
            nombre: "PDF grandes a Documentos".into(),
            carpeta: carpeta.to_string_lossy().into(),
            condiciones: vec![Condicion::Extension { lista: vec![".PDF".into()] }, Condicion::TamanoMayor { bytes: 10 }],
            accion: AccionRegla::Mover { destino: destino.to_string_lossy().into() },
            automatica: false,
        }
    }

    #[test]
    fn simula_sin_tocar_nada() {
        let d = tempfile::tempdir().unwrap();
        let (o, dst) = (d.path().join("descargas"), d.path().join("docs"));
        fs::create_dir_all(&o).unwrap();
        fs::create_dir_all(&dst).unwrap();
        fs::write(o.join("factura.pdf"), vec![0u8; 100]).unwrap();
        fs::write(o.join("mini.pdf"), b"x").unwrap();
        fs::write(o.join("foto.jpg"), vec![0u8; 100]).unwrap();
        fs::write(o.join("bajando.pdf.crdownload"), vec![0u8; 100]).unwrap();
        fs::write(dst.join("repetido.pdf"), b"y").unwrap();
        fs::write(o.join("repetido.pdf"), vec![0u8; 50]).unwrap();
        let pasos = simular(&regla(&o, &dst)).unwrap();
        assert_eq!(pasos.iter().map(|p| p.nombre.as_str()).collect::<Vec<_>>(), ["factura.pdf", "repetido.pdf"]);
        assert!(pasos[0].omitido.is_none() && pasos[1].omitido.is_some());
        assert!(o.join("factura.pdf").exists(), "simular no mueve nada");
    }

    #[test]
    fn rechaza_rutas_peligrosas() {
        let d = tempfile::tempdir().unwrap();
        let mut r = regla(d.path(), &d.path().join("x"));
        r.accion = AccionRegla::Mover { destino: format!("{}/../fuera", d.path().display()) };
        assert!(validar(&r).is_err());
        r.accion = AccionRegla::Mover { destino: "relativa/carpeta".into() };
        assert!(validar(&r).is_err());
        r.accion = AccionRegla::Mover { destino: d.path().to_string_lossy().into() };
        assert!(validar(&r).is_err(), "destino igual a la carpeta");
        r.accion = AccionRegla::Papelera;
        r.id = "../x".into();
        assert!(validar(&r).is_err());
        r.id = "ok".into();
        r.condiciones.clear();
        assert!(validar(&r).is_err());
        r.condiciones.push(Condicion::MasAntiguo { dias: 30 });
        validar(&r).unwrap();
    }
}
