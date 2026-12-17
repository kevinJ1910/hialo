//! Detección de archivos duplicados: primero por tamaño, luego por un hash parcial (los primeros
//! 64 KB) y al final por el hash BLAKE3 completo. Solo se lee entero lo que ya coincide en todo lo
//! anterior, así que en la práctica se leen muy pocos archivos completos.

use crate::control::Control;
use crate::modelo;
use crate::{Error, Resultado};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const PARCIAL: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Copia {
    pub ruta: String,
    pub modificado: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Grupo {
    pub tamano: u64,
    pub hash: String,
    pub copias: Vec<Copia>,
}

impl Grupo {
    /// Espacio que se recupera dejando una sola copia.
    pub fn recuperable(&self) -> u64 {
        self.tamano * (self.copias.len() as u64).saturating_sub(1)
    }
}

/// Progreso compartido: fase (0 recorrer, 1 hash parcial, 2 hash completo), hechos y total.
#[derive(Debug, Default)]
pub struct Progreso {
    pub fase: AtomicU64,
    pub hechos: AtomicU64,
    pub total: AtomicU64,
}

/// Busca duplicados dentro de `raices` (recursivo, sin seguir enlaces). Ignora archivos menores que
/// `min_tamano` (los vacíos siempre). Devuelve los grupos ordenados por espacio recuperable.
pub fn buscar(raices: &[PathBuf], min_tamano: u64, control: &Control, progreso: &Progreso) -> Resultado<Vec<Grupo>> {
    crate::fondo::instalar(|| buscar_en_fondo(raices, min_tamano, control, progreso))
}

fn buscar_en_fondo(raices: &[PathBuf], min_tamano: u64, control: &Control, progreso: &Progreso) -> Resultado<Vec<Grupo>> {
    // 1. Recorrer y agrupar por tamaño.
    let mut archivos: Vec<(PathBuf, u64, u64)> = Vec::new();
    let mut vistos = HashSet::new();
    for r in raices {
        recorrer(r, min_tamano.max(1), control, progreso, &mut archivos)?;
    }
    // La misma raíz dos veces, o una dentro de otra, no debe dar duplicados falsos.
    archivos.retain(|(p, _, _)| vistos.insert(p.clone()));
    let mut por_tamano: HashMap<u64, Vec<(PathBuf, u64)>> = HashMap::new();
    for (p, t, m) in archivos {
        por_tamano.entry(t).or_default().push((p, m));
    }
    let candidatos: Vec<(u64, Vec<(PathBuf, u64)>)> = por_tamano.into_iter().filter(|(_, v)| v.len() > 1).collect();

    // 2. Hash parcial y 3. completo, en paralelo.
    let grupos = refinar(candidatos, 1, control, progreso, |p, _| hash(p, Some(PARCIAL)))?;
    let grupos = refinar(grupos, 2, control, progreso, |p, t| if t as usize <= PARCIAL { Ok(String::new()) } else { hash(p, None) })?;

    let mut out: Vec<Grupo> = grupos
        .into_iter()
        .filter_map(|(tamano, v)| {
            let h = v.first().and_then(|(p, _)| hash(p, Some(PARCIAL)).ok()).unwrap_or_default();
            let copias = quitar_enlaces(v);
            (copias.len() > 1).then(|| Grupo {
                tamano,
                hash: h,
                copias: copias.into_iter().map(|(p, m)| Copia { ruta: p.to_string_lossy().into_owned(), modificado: m }).collect(),
            })
        })
        .collect();
    out.sort_by(|a, b| b.recuperable().cmp(&a.recuperable()).then_with(|| a.copias[0].ruta.cmp(&b.copias[0].ruta)));
    Ok(out)
}

fn recorrer(dir: &Path, min: u64, control: &Control, progreso: &Progreso, out: &mut Vec<(PathBuf, u64, u64)>) -> Resultado<()> {
    control.punto()?;
    let Ok(lectura) = fs::read_dir(dir) else { return Ok(()) };
    for e in lectura.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            recorrer(&e.path(), min, control, progreso, out)?;
        } else if let Ok(m) = e.metadata() {
            if m.len() >= min {
                progreso.hechos.fetch_add(1, Ordering::Relaxed);
                out.push((e.path(), m.len(), modelo::ms(m.modified())));
            }
        }
    }
    Ok(())
}

type Lista = Vec<(PathBuf, u64)>;

/// Divide cada grupo según `clave` y se queda con los subgrupos de 2 o más.
fn refinar(
    grupos: Vec<(u64, Lista)>,
    fase: u64,
    control: &Control,
    progreso: &Progreso,
    clave: impl Fn(&Path, u64) -> std::io::Result<String> + Sync,
) -> Resultado<Vec<(u64, Lista)>> {
    progreso.fase.store(fase, Ordering::Relaxed);
    progreso.hechos.store(0, Ordering::Relaxed);
    progreso.total.store(grupos.iter().map(|(_, v)| v.len() as u64).sum(), Ordering::Relaxed);
    let hechos = AtomicU64::new(0);
    let r: Vec<Resultado<Vec<(u64, Lista)>>> = grupos
        .into_par_iter()
        .map(|(t, v)| {
            let mut sub: HashMap<String, Lista> = HashMap::new();
            for (p, m) in v {
                control.punto()?;
                // Un archivo que no se puede leer (en uso, sin permiso) simplemente se omite.
                if let Ok(k) = clave(&p, t) {
                    sub.entry(k).or_default().push((p, m));
                }
                progreso.hechos.store(hechos.fetch_add(1, Ordering::Relaxed) + 1, Ordering::Relaxed);
            }
            Ok(sub.into_values().filter(|v| v.len() > 1).map(|v| (t, v)).collect())
        })
        .collect();
    let mut out = Vec::new();
    for x in r {
        out.extend(x?);
    }
    Ok(out)
}

/// BLAKE3 de todo el archivo o de sus primeros `limite` bytes.
fn hash(p: &Path, limite: Option<usize>) -> std::io::Result<String> {
    let mut f = fs::File::open(p)?;
    let mut h = blake3::Hasher::new();
    match limite {
        Some(n) => {
            let mut buf = vec![0u8; n];
            let mut leidos = 0;
            while leidos < n {
                let k = f.read(&mut buf[leidos..])?;
                if k == 0 {
                    break;
                }
                leidos += k;
            }
            h.update(&buf[..leidos]);
        }
        None => {
            h.update_reader(&mut f)?;
        }
    }
    Ok(h.finalize().to_hex()[..32].to_string())
}

/// Dos rutas al mismo archivo (enlace duro) no son duplicados: borrar una no libera espacio.
fn quitar_enlaces(v: Lista) -> Lista {
    let mut ids = HashSet::new();
    v.into_iter().filter(|(p, _)| file_id::get_file_id(p).map(|id| ids.insert(id)).unwrap_or(true)).collect()
}

/// Comprueba antes de borrar que cada copia sigue siendo idéntica a la que se conserva.
/// Evita enviar a la papelera algo que cambió desde el análisis.
pub fn verificar(conservar: &Path, borrar: &[PathBuf]) -> Resultado<()> {
    let referencia = hash(conservar, None)?;
    let tam = fs::metadata(conservar)?.len();
    for b in borrar {
        if b == conservar {
            return Err(Error::Regla("No se puede borrar la copia que se conserva".into()));
        }
        if fs::metadata(b)?.len() != tam || hash(b, None)? != referencia {
            return Err(Error::Regla(format!("«{}» cambió desde el análisis; vuelve a buscar duplicados", b.display())));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encuentra_solo_iguales() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("sub")).unwrap();
        let grande: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let mut casi = grande.clone();
        *casi.last_mut().unwrap() ^= 1; // mismo tamaño y mismos primeros 64 KB, distinto final
        fs::write(d.path().join("a.bin"), &grande).unwrap();
        fs::write(d.path().join("sub/a_copia.bin"), &grande).unwrap();
        fs::write(d.path().join("casi.bin"), &casi).unwrap();
        fs::write(d.path().join("x.txt"), "hola").unwrap();
        fs::write(d.path().join("sub/y.txt"), "hola").unwrap();
        fs::write(d.path().join("vacio1"), "").unwrap();
        fs::write(d.path().join("vacio2"), "").unwrap();
        let g = buscar(&[d.path().to_path_buf(), d.path().join("sub")], 0, &Control::new(), &Progreso::default()).unwrap();
        assert_eq!(g.len(), 2, "{g:?}");
        assert_eq!(g[0].tamano, 200_000);
        assert_eq!(g[0].copias.len(), 2);
        assert_eq!(g[0].recuperable(), 200_000);
        assert_eq!(g[1].copias.len(), 2);
        // Con tamaño mínimo se ignoran los pequeños.
        let g = buscar(&[d.path().to_path_buf()], 1000, &Control::new(), &Progreso::default()).unwrap();
        assert_eq!(g.len(), 1);

        let (a, b) = (PathBuf::from(&g[0].copias[0].ruta), PathBuf::from(&g[0].copias[1].ruta));
        verificar(&a, std::slice::from_ref(&b)).unwrap();
        assert!(verificar(&a, std::slice::from_ref(&a)).is_err());
        fs::write(&b, &casi).unwrap();
        assert!(verificar(&a, &[b]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn enlaces_duros_no_cuentan() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("a"), "contenido").unwrap();
        fs::hard_link(d.path().join("a"), d.path().join("b")).unwrap();
        assert!(buscar(&[d.path().to_path_buf()], 0, &Control::new(), &Progreso::default()).unwrap().is_empty());
    }

    #[test]
    fn cancelable() {
        let d = tempfile::tempdir().unwrap();
        let c = Control::new();
        c.cancelar();
        assert!(matches!(buscar(&[d.path().to_path_buf()], 0, &c, &Progreso::default()), Err(Error::Cancelado)));
    }
}
