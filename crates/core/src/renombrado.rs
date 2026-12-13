//! Renombrado masivo con patrones, vista previa y deshacer.
//!
//! La plantilla construye el nombre (sin extensión) con marcadores:
//! `{nombre}` nombre actual (tras buscar y reemplazar), `{n}` contador, `{fecha}` fecha de modificación
//! (AAAA-MM-DD), `{padre}` carpeta que lo contiene y `{ext}` extensión. La extensión se conserva.

use crate::operaciones::{self, validar_nombre, Par};
use crate::{Error, Resultado};
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Caso {
    #[default]
    Igual,
    Minusculas,
    Mayusculas,
    /// Primera letra de cada palabra en mayúscula.
    Titulo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Patron {
    pub plantilla: String,
    pub buscar: String,
    pub reemplazar: String,
    pub regex: bool,
    pub distinguir_mayusculas: bool,
    pub caso: Caso,
    pub inicio: u64,
    pub paso: u64,
    pub digitos: usize,
}

impl Default for Patron {
    fn default() -> Self {
        Self {
            plantilla: "{nombre}".into(),
            buscar: String::new(),
            reemplazar: String::new(),
            regex: false,
            distinguir_mayusculas: false,
            caso: Caso::Igual,
            inicio: 1,
            paso: 1,
            digitos: 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Propuesta {
    pub ruta: String,
    pub actual: String,
    pub nuevo: String,
    /// Motivo por el que no se puede aplicar (nombre inválido, repetido, ya existe…).
    pub error: Option<String>,
}

/// Calcula los nombres nuevos sin tocar el disco.
pub fn proponer(rutas: &[PathBuf], p: &Patron) -> Resultado<Vec<Propuesta>> {
    let re = compilar(p)?;
    let mut v: Vec<Propuesta> = rutas
        .iter()
        .enumerate()
        .map(|(i, ruta)| {
            let actual = ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let es_dir = ruta.is_dir();
            let (base, ext) = partir(&actual, es_dir);
            let base = match &re {
                Some(re) => re.replace_all(base, p.reemplazar.as_str()).into_owned(),
                None => base.to_string(),
            };
            let n = p.inicio.saturating_add(p.paso.saturating_mul(i as u64));
            let padre = ruta.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let fecha = fs::metadata(ruta).and_then(|m| m.modified()).map(fecha_iso).unwrap_or_default();
            let mut nuevo = p
                .plantilla
                .replace("{nombre}", &base)
                .replace("{n}", &format!("{n:0width$}", width = p.digitos.min(12)))
                .replace("{fecha}", &fecha)
                .replace("{padre}", &padre)
                .replace("{ext}", ext);
            nuevo = aplicar_caso(nuevo.trim(), p.caso);
            if !ext.is_empty() {
                nuevo = format!("{nuevo}.{ext}");
            }
            let error = validar_nombre(&nuevo).err().map(|e| e.to_string());
            Propuesta { ruta: ruta.to_string_lossy().into_owned(), actual, nuevo, error }
        })
        .collect();

    revisar_choques(&mut v);
    Ok(v)
}

/// Propuesta a partir de nombres ya decididos (p. ej. por un plugin), con las mismas comprobaciones
/// que el renombrado masivo: nombre válido, sin repetidos y sin pisar archivos ajenos al lote.
pub fn proponer_nombres(pares: &[(PathBuf, String)]) -> Vec<Propuesta> {
    let mut v: Vec<Propuesta> = pares
        .iter()
        .map(|(ruta, nuevo)| {
            let actual = ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let nuevo = nuevo.trim().to_string();
            let error = validar_nombre(&nuevo).err().map(|e| e.to_string());
            Propuesta { ruta: ruta.to_string_lossy().into_owned(), actual, nuevo, error }
        })
        .collect();
    revisar_choques(&mut v);
    v
}

fn revisar_choques(v: &mut [Propuesta]) {
    // Choques: dos elementos con el mismo nombre final en la misma carpeta, o con un archivo existente
    // que no forma parte del lote (los del lote se liberan al renombrarse).
    let en_lote: std::collections::HashSet<String> = v.iter().map(|x| clave(Path::new(&x.ruta))).collect();
    let mut vistos: HashMap<String, usize> = HashMap::new();
    for x in v.iter() {
        if x.error.is_none() {
            *vistos.entry(clave(&destino(x))).or_default() += 1;
        }
    }
    for x in v.iter_mut() {
        if x.error.is_some() || x.nuevo == x.actual {
            continue;
        }
        let d = destino(x);
        let k = clave(&d);
        if vistos.get(&k).copied().unwrap_or(0) > 1 {
            x.error = Some("Nombre repetido en el lote".into());
        } else if d.exists() && !en_lote.contains(&k) {
            x.error = Some("Ya existe un elemento con ese nombre".into());
        }
    }
}

/// Renombra en dos fases (primero a nombres temporales) para permitir intercambios como a↔b.
/// Devuelve los pasos hechos, en orden, para el historial. Si algo falla, deshace lo hecho.
pub fn aplicar(propuestas: &[Propuesta]) -> Resultado<Vec<Par>> {
    if let Some(p) = propuestas.iter().find(|p| p.error.is_some()) {
        return Err(Error::Regla(format!("«{}»: {}", p.actual, p.error.as_deref().unwrap_or_default())));
    }
    let cambios: Vec<&Propuesta> = propuestas.iter().filter(|p| p.nuevo != p.actual).collect();
    let mut hechos: Vec<Par> = Vec::new();
    let r = (|| {
        let mut temporales = Vec::with_capacity(cambios.len());
        for (i, p) in cambios.iter().enumerate() {
            let origen = PathBuf::from(&p.ruta);
            let tmp = origen.with_file_name(format!(".hialo-renombrando-{}-{i}", std::process::id()));
            operaciones::mover_exacto(&origen, &tmp)?;
            hechos.push((origen, tmp.clone()));
            temporales.push(tmp);
        }
        for (tmp, p) in temporales.into_iter().zip(&cambios) {
            let d = destino(p);
            operaciones::mover_exacto(&tmp, &d)?;
            hechos.push((tmp, d));
        }
        Ok(())
    })();
    match r {
        Ok(()) => Ok(hechos),
        Err(e) => {
            for (de, a) in hechos.iter().rev() {
                let _ = operaciones::mover_exacto(a, de);
            }
            Err(e)
        }
    }
}

fn destino(p: &Propuesta) -> PathBuf {
    Path::new(&p.ruta).with_file_name(&p.nuevo)
}

/// Windows no distingue mayúsculas en los nombres: «A.txt» y «a.txt» chocan.
fn clave(p: &Path) -> String {
    let t = p.to_string_lossy();
    if cfg!(windows) {
        t.to_lowercase()
    } else {
        t.into_owned()
    }
}

fn compilar(p: &Patron) -> Resultado<Option<Regex>> {
    if p.buscar.is_empty() {
        return Ok(None);
    }
    let fuente = if p.regex { p.buscar.clone() } else { regex::escape(&p.buscar) };
    RegexBuilder::new(&fuente)
        .case_insensitive(!p.distinguir_mayusculas)
        // Límite de tamaño: una expresión enorme no puede bloquear la aplicación.
        .size_limit(1 << 20)
        .build()
        .map(Some)
        .map_err(|e| Error::Regla(format!("Expresión no válida: {e}")))
}

fn partir(nombre: &str, es_dir: bool) -> (&str, &str) {
    if es_dir {
        return (nombre, "");
    }
    match nombre.rfind('.') {
        Some(i) if i > 0 => (&nombre[..i], &nombre[i + 1..]),
        _ => (nombre, ""),
    }
}

fn aplicar_caso(s: &str, c: Caso) -> String {
    match c {
        Caso::Igual => s.to_string(),
        Caso::Minusculas => s.to_lowercase(),
        Caso::Mayusculas => s.to_uppercase(),
        Caso::Titulo => {
            let mut out = String::with_capacity(s.len());
            let mut inicio = true;
            for ch in s.chars() {
                if inicio && ch.is_alphabetic() {
                    out.extend(ch.to_uppercase());
                    inicio = false;
                } else {
                    out.extend(ch.to_lowercase());
                }
                if ch.is_whitespace() || ch == '_' || ch == '-' {
                    inicio = true;
                }
            }
            out
        }
    }
}

/// Fecha civil (UTC) en formato AAAA-MM-DD, sin dependencias de fechas.
fn fecha_iso(t: std::time::SystemTime) -> String {
    let dias = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() / 86_400).unwrap_or(0) as i64;
    // Algoritmo de Howard Hinnant (days_from_civil inverso).
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombres_dados_se_validan() {
        let d = tempfile::tempdir().unwrap();
        let r = lote(d.path(), &["A b.txt", "c.txt", "otro.txt"]);
        let v = proponer_nombres(&[(r[0].clone(), "a-b.txt".into()), (r[1].clone(), "otro.txt".into())]);
        assert!(v[0].error.is_none());
        assert_eq!(v[1].error.as_deref(), Some("Ya existe un elemento con ese nombre"));
        let v = proponer_nombres(&[(r[0].clone(), "../fuera.txt".into())]);
        assert!(v[0].error.is_some(), "no se puede salir de la carpeta");
        let v = proponer_nombres(&[(r[0].clone(), "x.txt".into()), (r[1].clone(), "x.txt".into())]);
        assert!(v.iter().all(|p| p.error.is_some()), "repetidos en el lote");
        aplicar(&proponer_nombres(&[(r[0].clone(), "a-b.txt".into())])).unwrap();
        assert!(d.path().join("a-b.txt").exists());
    }

    fn lote(d: &Path, nombres: &[&str]) -> Vec<PathBuf> {
        nombres
            .iter()
            .map(|n| {
                let r = d.join(n);
                fs::write(&r, n).unwrap();
                r
            })
            .collect()
    }

    #[test]
    fn plantilla_contador_y_caso() {
        let d = tempfile::tempdir().unwrap();
        let r = lote(d.path(), &["IMG_001.JPG", "IMG_002.JPG"]);
        let p = Patron { plantilla: "viaje {n}".into(), digitos: 3, inicio: 7, caso: Caso::Titulo, ..Default::default() };
        let v = proponer(&r, &p).unwrap();
        assert_eq!(v.iter().map(|x| x.nuevo.as_str()).collect::<Vec<_>>(), ["Viaje 007.JPG", "Viaje 008.JPG"]);
        let p = Patron { buscar: "img_".into(), reemplazar: "foto-".into(), caso: Caso::Minusculas, ..Default::default() };
        assert_eq!(proponer(&r, &p).unwrap()[0].nuevo, "foto-001.JPG");
        let p = Patron { buscar: r"(\d+)$".into(), reemplazar: "n$1".into(), regex: true, ..Default::default() };
        assert_eq!(proponer(&r, &p).unwrap()[1].nuevo, "IMG_n002.JPG");
        assert!(proponer(&r, &Patron { buscar: "(".into(), regex: true, ..Default::default() }).is_err());
        assert_eq!(fecha_iso(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_765_584_000)), "2025-12-13");
    }

    #[test]
    fn detecta_choques_y_nombres_invalidos() {
        let d = tempfile::tempdir().unwrap();
        let r = lote(d.path(), &["a.txt", "b.txt"]);
        fs::write(d.path().join("fijo.txt"), "").unwrap();
        let v = proponer(&r, &Patron { plantilla: "fijo".into(), ..Default::default() }).unwrap();
        assert!(v.iter().all(|x| x.error.is_some()));
        let v = proponer(&r[..1], &Patron { plantilla: "fijo".into(), ..Default::default() }).unwrap();
        assert_eq!(v[0].error.as_deref(), Some("Ya existe un elemento con ese nombre"));
        let v = proponer(&r[..1], &Patron { plantilla: "a:b".into(), ..Default::default() }).unwrap();
        assert!(v[0].error.is_some());
        assert!(aplicar(&v).is_err());
    }

    #[test]
    fn intercambio_y_deshacer() {
        let d = tempfile::tempdir().unwrap();
        let r = lote(d.path(), &["a.txt", "b.txt"]);
        // a→b y b→a a la vez: solo funciona gracias a los nombres temporales.
        let v = vec![
            Propuesta { ruta: r[0].to_string_lossy().into(), actual: "a.txt".into(), nuevo: "b.txt".into(), error: None },
            Propuesta { ruta: r[1].to_string_lossy().into(), actual: "b.txt".into(), nuevo: "a.txt".into(), error: None },
        ];
        let pasos = aplicar(&v).unwrap();
        assert_eq!(fs::read_to_string(d.path().join("a.txt")).unwrap(), "b.txt");
        assert_eq!(fs::read_to_string(d.path().join("b.txt")).unwrap(), "a.txt");
        // Deshacer en orden inverso deja todo como estaba.
        for (de, a) in pasos.iter().rev() {
            operaciones::mover_exacto(a, de).unwrap();
        }
        assert_eq!(fs::read_to_string(d.path().join("a.txt")).unwrap(), "a.txt");
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 2);
    }
}
