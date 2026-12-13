//! Índice en memoria de nombres de archivo, con búsqueda difusa en paralelo.
//!
//! Guarda cada carpeta una sola vez (tabla `dirs`) y cada elemento como nombre + id de carpeta, así
//! un millón de archivos ocupa unas decenas de MB. La búsqueda usa `nucleo-matcher` (el mismo motor
//! que el editor Helix) repartida entre todos los núcleos con rayon.

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf, MAIN_SEPARATOR_STR};

/// Un elemento del índice.
#[derive(Debug, Clone)]
pub struct Ent {
    pub nombre: Box<str>,
    pub dir: u32,
    pub es_dir: bool,
    pub tamano: u64,
    pub modificado: u64,
    /// `false` si se borró (se compacta al guardar).
    pub vivo: bool,
}

/// Un resultado de búsqueda listo para la interfaz.
#[derive(Debug, Clone, Serialize)]
pub struct Hallazgo {
    pub ruta: String,
    pub nombre: String,
    pub carpeta: String,
    pub es_dir: bool,
    pub tamano: u64,
    pub modificado: u64,
    pub puntos: u32,
    /// Posiciones (en caracteres) del nombre que coinciden, para resaltarlas.
    pub posiciones: Vec<u32>,
}

impl Hallazgo {
    /// Convierte el resultado en una [`Entrada`] para mostrarlo, ordenarlo y filtrarlo como una carpeta.
    pub fn a_entrada(self) -> hialo_core::modelo::Entrada {
        let extension = if self.es_dir {
            String::new()
        } else {
            Path::new(&self.nombre).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
        };
        hialo_core::modelo::Entrada {
            tipo: if self.es_dir { hialo_core::modelo::Tipo::Carpeta } else { hialo_core::modelo::tipo_de_extension(&extension) },
            oculto: self.nombre.starts_with('.'),
            tamano: if self.es_dir { None } else { Some(self.tamano) },
            modificado: self.modificado,
            clave: self.nombre.to_lowercase(),
            coincide: Some(self.posiciones),
            fragmento: None,
            nombre: self.nombre,
            ruta: self.ruta,
            es_dir: self.es_dir,
            extension,
        }
    }
}

/// Índice de nombres.
#[derive(Debug, Default)]
pub struct Indice {
    pub(crate) dirs: Vec<Box<str>>,
    pub(crate) dir_id: HashMap<Box<str>, u32>,
    pub(crate) ents: Vec<Ent>,
    /// Elementos de cada carpeta (ids en `ents`).
    pub(crate) hijos: HashMap<u32, Vec<u32>>,
    borrados: usize,
}

fn texto(p: &Path) -> Box<str> {
    p.to_string_lossy().into()
}

impl Indice {
    pub fn new() -> Self {
        Self::default()
    }

    /// Elementos vivos.
    pub fn len(&self) -> usize {
        self.ents.len() - self.borrados
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub(crate) fn id_dir(&mut self, ruta: &str) -> u32 {
        if let Some(&id) = self.dir_id.get(ruta) {
            return id;
        }
        let id = self.dirs.len() as u32;
        let r: Box<str> = ruta.into();
        self.dirs.push(r.clone());
        self.dir_id.insert(r, id);
        id
    }

    pub(crate) fn empujar(&mut self, e: Ent) {
        let id = self.ents.len() as u32;
        self.hijos.entry(e.dir).or_default().push(id);
        self.ents.push(e);
    }

    fn buscar_en_dir(&self, dir: u32, nombre: &str) -> Option<u32> {
        self.hijos.get(&dir)?.iter().copied().find(|&i| self.ents[i as usize].vivo && &*self.ents[i as usize].nombre == nombre)
    }

    /// Añade o actualiza un elemento.
    pub fn poner(&mut self, ruta: &Path, es_dir: bool, tamano: u64, modificado: u64) {
        let (Some(padre), Some(nombre)) = (ruta.parent(), ruta.file_name()) else { return };
        let dir = self.id_dir(&texto(padre));
        let nombre = nombre.to_string_lossy();
        if let Some(i) = self.buscar_en_dir(dir, &nombre) {
            let e = &mut self.ents[i as usize];
            e.es_dir = es_dir;
            e.tamano = tamano;
            e.modificado = modificado;
            return;
        }
        self.empujar(Ent { nombre: nombre.into(), dir, es_dir, tamano, modificado, vivo: true });
    }

    /// Quita un elemento y, si es carpeta, todo lo que contiene.
    pub fn quitar(&mut self, ruta: &Path) {
        let (Some(padre), Some(nombre)) = (ruta.parent(), ruta.file_name()) else { return };
        if let Some(&dir) = self.dir_id.get(&*texto(padre)) {
            if let Some(i) = self.buscar_en_dir(dir, &nombre.to_string_lossy()) {
                self.ents[i as usize].vivo = false;
                self.borrados += 1;
            }
        }
        self.quitar_contenido(ruta);
    }

    /// Quita todo lo que hay dentro de la carpeta `ruta` (no la carpeta).
    pub fn quitar_contenido(&mut self, ruta: &Path) {
        // Todas las carpetas cuyo texto es `ruta` o empieza por «ruta/».
        let base = texto(ruta);
        let prefijo = format!("{base}{MAIN_SEPARATOR_STR}");
        let dirs: Vec<u32> =
            self.dir_id.iter().filter(|(r, _)| r.as_ref() == &*base || r.starts_with(&prefijo)).map(|(_, &id)| id).collect();
        for d in dirs {
            for &i in self.hijos.get(&d).into_iter().flatten() {
                let e = &mut self.ents[i as usize];
                if e.vivo {
                    e.vivo = false;
                    self.borrados += 1;
                }
            }
            self.hijos.remove(&d);
        }
    }

    /// Ruta completa de un elemento.
    pub fn ruta(&self, i: usize) -> PathBuf {
        let e = &self.ents[i];
        Path::new(&*self.dirs[e.dir as usize]).join(&*e.nombre)
    }

    /// Búsqueda difusa por nombre. Con `dentro` solo devuelve elementos bajo esa carpeta.
    /// Si la consulta tiene un separador de ruta se compara con la ruta completa.
    pub fn buscar(&self, consulta: &str, limite: usize, dentro: Option<&Path>) -> Vec<Hallazgo> {
        let consulta = consulta.trim();
        if consulta.is_empty() || limite == 0 {
            return Vec::new();
        }
        let con_ruta = consulta.contains(['/', '\\']);
        // «viaje/playa» debe coincidir también con rutas de Windows («viaje\playa.jpg»).
        let consulta = if con_ruta { consulta.replace(['/', '\\'], MAIN_SEPARATOR_STR) } else { consulta.to_owned() };
        let patron = Pattern::parse(&consulta, CaseMatching::Smart, Normalization::Smart);
        let dentro = dentro.map(|d| {
            let t = texto(d);
            (t.clone(), format!("{t}{MAIN_SEPARATOR_STR}"))
        });
        let admitido = |dir: u32| match &dentro {
            None => true,
            Some((base, pref)) => {
                let d = &*self.dirs[dir as usize];
                d == &**base || d.starts_with(pref.as_str())
            }
        };
        // Filtro de carpetas permitido calculado una vez (miles de carpetas, no millones).
        let dirs_ok: Option<Vec<bool>> = dentro.as_ref().map(|_| (0..self.dirs.len() as u32).map(admitido).collect());

        const TROZO: usize = 16 * 1024;
        let mut puntuados: Vec<(u32, u32)> = self
            .ents
            .par_chunks(TROZO)
            .enumerate()
            .map_init(
                || (Matcher::new(Config::DEFAULT.match_paths()), Vec::new()),
                |(m, buf), (n, trozo)| {
                    let mut v = Vec::new();
                    for (j, e) in trozo.iter().enumerate() {
                        if !e.vivo || dirs_ok.as_ref().is_some_and(|ok| !ok[e.dir as usize]) {
                            continue;
                        }
                        let puntos = if con_ruta {
                            let r = format!("{}{MAIN_SEPARATOR_STR}{}", self.dirs[e.dir as usize], e.nombre);
                            patron.score(Utf32Str::new(&r, buf), m)
                        } else {
                            patron.score(Utf32Str::new(&e.nombre, buf), m)
                        };
                        if let Some(p) = puntos {
                            v.push((p, (n * TROZO + j) as u32));
                        }
                    }
                    v
                },
            )
            .flatten()
            .collect();

        // Mejores primero; a igualdad, nombres más cortos y carpetas antes.
        let orden = |a: &(u32, u32), b: &(u32, u32)| {
            let (ea, eb) = (&self.ents[a.1 as usize], &self.ents[b.1 as usize]);
            b.0.cmp(&a.0).then(ea.nombre.len().cmp(&eb.nombre.len())).then(eb.es_dir.cmp(&ea.es_dir))
        };
        if puntuados.len() > limite {
            puntuados.select_nth_unstable_by(limite, orden);
            puntuados.truncate(limite);
        }
        puntuados.sort_unstable_by(orden);

        let mut m = Matcher::new(Config::DEFAULT);
        let mut buf = Vec::new();
        puntuados
            .into_iter()
            .map(|(puntos, i)| {
                let e = &self.ents[i as usize];
                let mut posiciones = Vec::new();
                patron.indices(Utf32Str::new(&e.nombre, &mut buf), &mut m, &mut posiciones);
                posiciones.sort_unstable();
                posiciones.dedup();
                let carpeta = self.dirs[e.dir as usize].to_string();
                Hallazgo {
                    ruta: self.ruta(i as usize).to_string_lossy().into_owned(),
                    nombre: e.nombre.to_string(),
                    carpeta,
                    es_dir: e.es_dir,
                    tamano: e.tamano,
                    modificado: e.modificado,
                    puntos,
                    posiciones,
                }
            })
            .collect()
    }

    /// Copia compacta sin elementos borrados (para guardar).
    pub fn compactar(&mut self) {
        if self.borrados == 0 {
            return;
        }
        let viejos = std::mem::take(&mut self.ents);
        self.hijos.clear();
        self.borrados = 0;
        for e in viejos.into_iter().filter(|e| e.vivo) {
            self.empujar(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> PathBuf {
        PathBuf::from(s.replace('/', MAIN_SEPARATOR_STR))
    }

    fn indice() -> Indice {
        let mut i = Indice::new();
        for r in
            ["/u/docs/contrato_septiembre.pdf", "/u/docs/contrato_enero.pdf", "/u/fotos/viaje/playa.jpg", "/u/fotos/viaje", "/u/notas.txt"]
        {
            i.poner(&p(r), !r.contains('.'), 10, 0);
        }
        i
    }

    #[test]
    fn busca_difuso_y_resalta() {
        let i = indice();
        let r = i.buscar("contsep", 10, None);
        assert_eq!(r[0].nombre, "contrato_septiembre.pdf");
        assert!(r[0].posiciones.starts_with(&[0, 1, 2, 3]));
        assert_eq!(i.buscar("zzz", 10, None).len(), 0);
    }

    #[test]
    fn limite_y_dentro_de_carpeta() {
        let i = indice();
        assert_eq!(i.buscar("o", 2, None).len(), 2);
        let r = i.buscar("a", 10, Some(&p("/u/fotos")));
        assert!(r.iter().all(|h| h.ruta.starts_with(&*p("/u/fotos").to_string_lossy())));
        assert!(!r.is_empty());
    }

    #[test]
    fn quitar_carpeta_quita_su_contenido_y_poner_actualiza() {
        let mut i = indice();
        assert_eq!(i.len(), 5);
        i.quitar(&p("/u/fotos/viaje"));
        assert_eq!(i.len(), 3);
        assert!(i.buscar("playa", 10, None).is_empty());
        i.poner(&p("/u/notas.txt"), false, 99, 5);
        assert_eq!(i.len(), 3);
        assert_eq!(i.buscar("notas", 1, None)[0].tamano, 99);
        i.compactar();
        assert_eq!((i.len(), i.ents.len()), (3, 3));
    }

    #[test]
    fn consulta_con_ruta() {
        let i = indice();
        for q in ["viaje/playa", "viaje\\playa"] {
            let r = i.buscar(q, 5, None);
            assert_eq!(r.first().map(|h| h.nombre.as_str()), Some("playa.jpg"), "{q}");
        }
    }
}
