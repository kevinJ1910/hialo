//! Límite de gasto: cuánto se lleva gastado en el mes natural y si un envío cabe todavía.
//!
//! Antes de enviar se reserva el peor caso (todo el texto de entrada más la salida máxima). Al
//! terminar se anota lo que la API dice que se usó. Los precios son los publicados por Anthropic por
//! millón de tokens; un modelo desconocido se cobra al precio más alto para no quedarse corto.

use crate::{Error, Resultado};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Precio en dólares por millón de tokens (entrada, salida).
pub fn precio(modelo: &str) -> (f64, f64) {
    match modelo {
        "claude-opus-5-5" => (4.0, 20.0),
        "claude-opus-5" | "claude-opus-4-8" | "claude-opus-4-7" => (5.0, 25.0),
        _ => (10.0, 50.0),
    }
}

/// Tokens que dice la API que se usaron.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Uso {
    pub entrada: u64,
    pub salida: u64,
}

pub fn coste(modelo: &str, uso: Uso) -> f64 {
    let (e, s) = precio(modelo);
    (uso.entrada as f64 * e + uso.salida as f64 * s) / 1_000_000.0
}

/// Estimación prudente de tokens de un texto (más tokens de los reales en texto normal).
pub fn tokens_estimados(texto: &str) -> u64 {
    (texto.chars().count() as u64).div_ceil(3) + 50
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Registro {
    mes: String,
    usd: f64,
    peticiones: u64,
}

/// Gasto del mes, guardado en `datos/ia-gasto.json`.
#[derive(Debug)]
pub struct Gasto {
    archivo: Option<PathBuf>,
    actual: parking_lot::Mutex<Registro>,
}

impl Gasto {
    pub fn abrir(archivo: Option<PathBuf>) -> Self {
        let r = archivo.as_deref().and_then(|a| fs::read_to_string(a).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Self { archivo, actual: parking_lot::Mutex::new(r) }
    }

    /// Dólares gastados en el mes actual y número de peticiones.
    pub fn del_mes(&self) -> (f64, u64) {
        let r = self.actual.lock();
        if r.mes == mes_actual() {
            (r.usd, r.peticiones)
        } else {
            (0.0, 0)
        }
    }

    /// Error si `maximo` dólares más no caben en `limite`.
    pub fn comprobar(&self, maximo: f64, limite: f64) -> Resultado<()> {
        let (gastado, _) = self.del_mes();
        if gastado + maximo > limite {
            return Err(Error::Limite { gastado, limite });
        }
        Ok(())
    }

    pub fn anotar(&self, usd: f64) {
        let mut r = self.actual.lock();
        let mes = mes_actual();
        if r.mes != mes {
            *r = Registro { mes, usd: 0.0, peticiones: 0 };
        }
        r.usd += usd.max(0.0);
        r.peticiones += 1;
        if let Some(a) = &self.archivo {
            if let Err(e) = guardar(a, &r) {
                tracing::warn!(error = %e, "no se pudo guardar el gasto de la IA");
            }
        }
    }
}

fn guardar(archivo: &Path, r: &Registro) -> std::io::Result<()> {
    if let Some(d) = archivo.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(archivo, serde_json::to_string(r).unwrap_or_default())
}

/// «AAAA-MM» del mes actual en UTC.
pub fn mes_actual() -> String {
    let dias = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() / 86_400).unwrap_or(0);
    let (a, m, _) = civil(dias as i64);
    format!("{a:04}-{m:02}")
}

/// Fecha civil (año, mes, día) de un número de días desde 1970-01-01 (algoritmo de H. Hinnant).
pub fn civil(dias: i64) -> (i64, u32, u32) {
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let a = yoe + era * 400 + i64::from(m <= 2);
    (a, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fechas() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_435), (2025, 12, 13));
        assert_eq!(civil(11_016), (2000, 2, 29));
    }

    #[test]
    fn costes() {
        assert!((coste("claude-opus-5-5", Uso { entrada: 1_000_000, salida: 0 }) - 4.0).abs() < 1e-9);
        assert!((coste("claude-opus-4-8", Uso { entrada: 0, salida: 1_000_000 }) - 25.0).abs() < 1e-9);
        assert!(coste("modelo-nuevo", Uso { entrada: 1000, salida: 1000 }) > coste("claude-opus-5-5", Uso { entrada: 1000, salida: 1000 }));
    }

    #[test]
    fn limite_y_persistencia() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("gasto.json");
        let g = Gasto::abrir(Some(f.clone()));
        g.comprobar(0.5, 1.0).unwrap();
        g.anotar(0.75);
        assert!(matches!(g.comprobar(0.5, 1.0), Err(Error::Limite { .. })));
        let g2 = Gasto::abrir(Some(f));
        assert_eq!(g2.del_mes(), (0.75, 1));
    }

    #[test]
    fn mes_nuevo_empieza_en_cero() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("gasto.json");
        fs::write(&f, r#"{"mes":"1999-01","usd":99.0,"peticiones":5}"#).unwrap();
        let g = Gasto::abrir(Some(f));
        assert_eq!(g.del_mes(), (0.0, 0));
        g.anotar(0.1);
        assert_eq!(g.del_mes().1, 1);
    }
}
