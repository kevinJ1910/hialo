//! Análisis del uso de disco para el mapa (treemap).
//!
//! Se recorre la carpeta en paralelo y se guarda un árbol compacto: todas las subcarpetas, pero de cada
//! carpeta solo sus `ARCHIVOS_POR_CARPETA` archivos más grandes; el resto se suma en «Otros archivos».
//! Así un disco con millones de archivos cabe en poca memoria y explorar el mapa no vuelve a leer el disco.

use rayon::prelude::*;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Archivos que se guardan por carpeta con su nombre.
const ARCHIVOS_POR_CARPETA: usize = 48;

#[derive(Debug, Clone)]
pub struct Nodo {
    pub nombre: Box<str>,
    pub tamano: u64,
    /// Número de archivos contenidos (recursivo).
    pub archivos: u64,
    pub es_dir: bool,
    pub hijos: Vec<Nodo>,
    /// Bytes y número de archivos pequeños agrupados (no guardados uno a uno).
    pub resto: (u64, u64),
}

/// Lo que se manda a la interfaz: una parte del árbol, podada.
#[derive(Debug, Serialize, PartialEq)]
pub struct Vista {
    pub nombre: String,
    pub ruta: String,
    pub tamano: u64,
    pub archivos: u64,
    pub es_dir: bool,
    /// Elemento agregado («Otros…»), no se puede abrir ni borrar.
    pub agrupado: bool,
    pub hijos: Vec<Vista>,
}

/// Progreso del recorrido, compartido entre hilos.
#[derive(Debug, Default)]
pub struct Progreso {
    pub bytes: AtomicU64,
    pub archivos: AtomicU64,
}

/// Recorre `raiz`. Devuelve `None` si se canceló.
pub fn analizar(raiz: &Path, cancelar: &AtomicBool, progreso: &Progreso) -> Option<Nodo> {
    crate::fondo::instalar(|| analizar_en_fondo(raiz, cancelar, progreso))
}

fn analizar_en_fondo(raiz: &Path, cancelar: &AtomicBool, progreso: &Progreso) -> Option<Nodo> {
    let nombre = raiz.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| raiz.to_string_lossy().into_owned());
    recorrer(raiz, nombre.into(), cancelar, progreso)
}

fn recorrer(ruta: &Path, nombre: Box<str>, cancelar: &AtomicBool, progreso: &Progreso) -> Option<Nodo> {
    if cancelar.load(Ordering::Relaxed) {
        return None;
    }
    let mut archivos: Vec<Nodo> = Vec::new();
    let mut subdirs: Vec<(PathBuf, Box<str>)> = Vec::new();
    if let Ok(lectura) = fs::read_dir(ruta) {
        for e in lectura.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            // Igual que en `tamanos`: no se siguen enlaces (evita bucles y contar dos veces).
            if ft.is_symlink() {
                continue;
            }
            let n: Box<str> = e.file_name().to_string_lossy().into();
            if ft.is_dir() {
                subdirs.push((e.path(), n));
            } else if let Ok(m) = e.metadata() {
                progreso.bytes.fetch_add(m.len(), Ordering::Relaxed);
                progreso.archivos.fetch_add(1, Ordering::Relaxed);
                archivos.push(Nodo { nombre: n, tamano: m.len(), archivos: 1, es_dir: false, hijos: Vec::new(), resto: (0, 0) });
            }
        }
    }
    let dirs: Option<Vec<Nodo>> = subdirs.into_par_iter().map(|(p, n)| recorrer(&p, n, cancelar, progreso)).collect();
    let mut hijos = dirs?;

    archivos.sort_unstable_by_key(|h| std::cmp::Reverse(h.tamano));
    let mut resto = (0, 0);
    if archivos.len() > ARCHIVOS_POR_CARPETA {
        for a in archivos.drain(ARCHIVOS_POR_CARPETA..) {
            resto.0 += a.tamano;
            resto.1 += 1;
        }
    }
    hijos.append(&mut archivos);
    hijos.sort_unstable_by_key(|h| std::cmp::Reverse(h.tamano));
    hijos.shrink_to_fit();
    let tamano = hijos.iter().map(|h| h.tamano).sum::<u64>() + resto.0;
    let total_archivos = hijos.iter().map(|h| h.archivos).sum::<u64>() + resto.1;
    Some(Nodo { nombre, tamano, archivos: total_archivos, es_dir: true, hijos, resto })
}

impl Nodo {
    /// Busca el nodo de `ruta`, que debe estar dentro de `raiz` (la ruta del propio nodo).
    pub fn buscar(&self, raiz: &Path, ruta: &Path) -> Option<&Nodo> {
        let rel = ruta.strip_prefix(raiz).ok()?;
        let mut n = self;
        for parte in rel.components() {
            let p = parte.as_os_str().to_string_lossy();
            n = n.hijos.iter().find(|h| *h.nombre == *p)?;
        }
        Some(n)
    }

    /// Quita `ruta` del árbol (se envió a la papelera) y descuenta su tamaño de los antecesores.
    pub fn quitar(&mut self, raiz: &Path, ruta: &Path) -> bool {
        let Ok(rel) = ruta.strip_prefix(raiz) else { return false };
        let partes: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        quitar_en(self, &partes).is_some()
    }

    /// Vista podada a `profundidad` niveles. En cada carpeta, lo que ocupa menos de la fracción `min` de esa
    /// carpeta se agrupa en «Otros»; también lo que pasa del máximo de elementos del nivel.
    pub fn vista(&self, ruta: &Path, profundidad: u32, min: f64) -> Vista {
        self.vista_con(ruta, profundidad, min, 0)
    }

    fn vista_con(&self, ruta: &Path, profundidad: u32, min: f64, nivel: usize) -> Vista {
        // El primer nivel ocupa todo el mapa; los siguientes van dentro de rectángulos pequeños.
        const MAX_POR_NIVEL: [usize; 3] = [150, 60, 20];
        let maximo = MAX_POR_NIVEL[nivel.min(MAX_POR_NIVEL.len() - 1)];
        let minimo = ((self.tamano as f64 * min) as u64).max(1);
        let mut hijos = Vec::new();
        if profundidad > 0 && self.es_dir {
            let (mut otros, mut n_otros, mut a_otros) = (self.resto.0, self.resto.1, self.resto.1);
            for h in &self.hijos {
                if h.tamano >= minimo && hijos.len() < maximo {
                    hijos.push(h.vista_con(&ruta.join(&*h.nombre), profundidad - 1, min, nivel + 1));
                } else {
                    otros += h.tamano;
                    n_otros += 1;
                    a_otros += h.archivos;
                }
            }
            if otros > 0 {
                hijos.push(Vista {
                    nombre: format!("Otros ({n_otros})"),
                    ruta: String::new(),
                    tamano: otros,
                    archivos: a_otros,
                    es_dir: false,
                    agrupado: true,
                    hijos: Vec::new(),
                });
            }
        }
        Vista {
            nombre: self.nombre.to_string(),
            ruta: ruta.to_string_lossy().into_owned(),
            tamano: self.tamano,
            archivos: self.archivos,
            es_dir: self.es_dir,
            agrupado: false,
            hijos,
        }
    }
}

/// Devuelve (bytes, archivos) quitados.
fn quitar_en(n: &mut Nodo, partes: &[String]) -> Option<(u64, u64)> {
    let (primera, resto) = partes.split_first()?;
    let i = n.hijos.iter().position(|h| *h.nombre == **primera)?;
    let quitado = if resto.is_empty() {
        let h = n.hijos.remove(i);
        (h.tamano, h.archivos)
    } else {
        quitar_en(&mut n.hijos[i], resto)?
    };
    n.tamano = n.tamano.saturating_sub(quitado.0);
    n.archivos = n.archivos.saturating_sub(quitado.1);
    n.hijos.sort_unstable_by_key(|h| std::cmp::Reverse(h.tamano));
    Some(quitado)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arbol() -> (tempfile::TempDir, Nodo) {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("a/b")).unwrap();
        fs::write(d.path().join("x.bin"), vec![0u8; 1000]).unwrap();
        fs::write(d.path().join("a/y"), vec![0u8; 300]).unwrap();
        fs::write(d.path().join("a/b/z"), vec![0u8; 50]).unwrap();
        for i in 0..60 {
            fs::write(d.path().join(format!("a/b/p{i}")), vec![0u8; 1]).unwrap();
        }
        let p = Progreso::default();
        let n = analizar(d.path(), &AtomicBool::new(false), &p).unwrap();
        assert_eq!(p.bytes.load(Ordering::Relaxed), 1410);
        (d, n)
    }

    #[test]
    fn suma_y_agrupa_archivos_pequenos() {
        let (d, n) = arbol();
        assert_eq!((n.tamano, n.archivos), (1410, 63));
        assert_eq!(&*n.hijos[0].nombre, "x.bin");
        let b = n.buscar(d.path(), &d.path().join("a/b")).unwrap();
        assert_eq!(b.hijos.len(), ARCHIVOS_POR_CARPETA);
        assert_eq!(b.resto, (13, 13));
        assert_eq!(b.tamano, 110);
    }

    #[test]
    fn vista_poda_y_quitar_descuenta() {
        let (d, mut n) = arbol();
        let v = n.vista(d.path(), 1, 0.1);
        // x.bin (1000) y a (410) superan el 10 %; no hay más.
        assert_eq!(v.hijos.iter().map(|h| h.nombre.as_str()).collect::<Vec<_>>(), ["x.bin", "a"]);
        assert!(v.hijos[1].hijos.is_empty());
        let v = n.vista(d.path(), 2, 0.5);
        assert_eq!(v.hijos.len(), 2);
        assert!(v.hijos[1].agrupado && v.hijos[1].tamano == 410);

        assert!(n.quitar(d.path(), &d.path().join("a/y")));
        assert_eq!(n.tamano, 1110);
        assert_eq!(n.buscar(d.path(), &d.path().join("a")).unwrap().tamano, 110);
        assert!(!n.quitar(d.path(), &d.path().join("no/existe")));
        assert!(!n.quitar(d.path(), Path::new("/fuera")));
    }

    #[test]
    fn cancelar_devuelve_none() {
        let d = tempfile::tempdir().unwrap();
        assert!(analizar(d.path(), &AtomicBool::new(true), &Progreso::default()).is_none());
    }
}
