//! Deshacer y rehacer para todas las operaciones.
//!
//! Cada operación terminada (o cancelada a mitad) se anota como una [`Accion`] con lo que realmente
//! hizo. Deshacer aplica la acción inversa; nada se borra de forma definitiva: lo que hay que retirar
//! va a la papelera, y deshacer una eliminación lo restaura desde ella.

use crate::control::Control;
use crate::operaciones::{self, Par};
use crate::{Error, Resultado};
use serde::Serialize;
use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;

/// Papelera del sistema. La implementa `hialo-platform`; en pruebas se usa una falsa.
pub trait Papelera: Send + Sync {
    /// Envía las rutas a la papelera.
    fn enviar(&self, rutas: &[PathBuf]) -> Resultado<()>;
    /// Restaura a su sitio original las rutas enviadas más recientemente.
    fn restaurar(&self, rutas: &[PathBuf]) -> Resultado<()>;
}

/// Una operación hecha, con lo necesario para invertirla.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Accion {
    Copiar {
        pares: Vec<Par>,
    },
    Mover {
        pares: Vec<Par>,
    },
    Renombrar {
        de: PathBuf,
        a: PathBuf,
    },
    /// Renombrado masivo: pasos hechos en orden (incluye los nombres temporales).
    RenombrarVarios {
        pares: Vec<Par>,
    },
    CrearCarpeta {
        ruta: PathBuf,
    },
    Eliminar {
        rutas: Vec<PathBuf>,
    },
    /// Algo nuevo generado a partir de otros archivos (un `.zip` o una carpeta extraída).
    /// Deshacer lo manda a la papelera y rehacer lo recupera de ella.
    Crear {
        ruta: PathBuf,
        que: &'static str,
    },
}

impl Accion {
    /// Movimientos que hace esta acción (al rehacerla) o su inversa (al deshacerla), en orden.
    /// Sirve para que las etiquetas sigan a los archivos.
    pub fn movimientos(&self, inversa: bool) -> Vec<Par> {
        let pares: Vec<Par> = match self {
            Accion::Mover { pares } | Accion::RenombrarVarios { pares } => pares.clone(),
            Accion::Renombrar { de, a } => vec![(de.clone(), a.clone())],
            _ => return Vec::new(),
        };
        if inversa {
            pares.into_iter().rev().map(|(a, b)| (b, a)).collect()
        } else {
            pares
        }
    }

    /// Texto corto para la interfaz («Deshacer: mover 3 elementos»).
    pub fn describir(&self) -> String {
        let n = |k: usize| if k == 1 { "1 elemento".to_string() } else { format!("{k} elementos") };
        match self {
            Accion::Copiar { pares } => format!("copiar {}", n(pares.len())),
            Accion::Mover { pares } => format!("mover {}", n(pares.len())),
            Accion::Renombrar { a, .. } => format!("renombrar a «{}»", a.file_name().map(|s| s.to_string_lossy()).unwrap_or_default()),
            Accion::RenombrarVarios { pares } => format!("renombrar {}", n(pares.len() / 2)),
            Accion::CrearCarpeta { .. } => "crear carpeta".into(),
            Accion::Eliminar { rutas } => format!("eliminar {}", n(rutas.len())),
            Accion::Crear { ruta, que } => {
                format!("{que} «{}»", ruta.file_name().map(|s| s.to_string_lossy()).unwrap_or_default())
            }
        }
    }

    /// Rutas cuyo contenido cambia al deshacer o rehacer (para refrescar cachés).
    pub fn rutas(&self) -> Vec<PathBuf> {
        match self {
            Accion::Copiar { pares } | Accion::Mover { pares } | Accion::RenombrarVarios { pares } => {
                pares.iter().flat_map(|(a, b)| [a.clone(), b.clone()]).collect()
            }
            Accion::Renombrar { de, a } => vec![de.clone(), a.clone()],
            Accion::CrearCarpeta { ruta } => vec![ruta.clone()],
            Accion::Eliminar { rutas } => rutas.clone(),
            Accion::Crear { ruta, .. } => vec![ruta.clone()],
        }
    }

    fn deshacer(&self, papelera: &dyn Papelera) -> Resultado<()> {
        match self {
            // Las copias se retiran a la papelera, nunca se borran.
            Accion::Copiar { pares } => {
                let creados: Vec<PathBuf> = pares.iter().map(|(_, d)| d.clone()).filter(|d| d.exists()).collect();
                if creados.is_empty() {
                    Ok(())
                } else {
                    papelera.enviar(&creados)
                }
            }
            Accion::Mover { pares } | Accion::RenombrarVarios { pares } => {
                pares.iter().rev().try_for_each(|(o, d)| operaciones::mover_exacto(d, o))
            }
            Accion::Renombrar { de, a } => operaciones::mover_exacto(a, de),
            Accion::CrearCarpeta { ruta } => {
                if fs::read_dir(ruta)?.next().is_none() {
                    Ok(fs::remove_dir(ruta)?)
                } else {
                    papelera.enviar(std::slice::from_ref(ruta))
                }
            }
            Accion::Eliminar { rutas } => papelera.restaurar(rutas),
            Accion::Crear { ruta, .. } => {
                if ruta.exists() {
                    papelera.enviar(std::slice::from_ref(ruta))
                } else {
                    Ok(())
                }
            }
        }
    }

    fn rehacer(&self, papelera: &dyn Papelera) -> Resultado<()> {
        match self {
            Accion::Copiar { pares } => {
                let ctl = Control::new();
                pares.iter().try_for_each(|(o, d)| operaciones::copiar_exacto(o, d, &ctl, &|_| {}))
            }
            Accion::Mover { pares } | Accion::RenombrarVarios { pares } => {
                pares.iter().try_for_each(|(o, d)| operaciones::mover_exacto(o, d))
            }
            Accion::Renombrar { de, a } => operaciones::mover_exacto(de, a),
            Accion::CrearCarpeta { ruta } => Ok(fs::create_dir(ruta)?),
            Accion::Eliminar { rutas } => papelera.enviar(rutas),
            Accion::Crear { ruta, .. } => papelera.restaurar(std::slice::from_ref(ruta)),
        }
    }
}

/// Estado visible del historial.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Resumen {
    pub deshacer: Option<String>,
    pub rehacer: Option<String>,
}

/// Pilas de deshacer y rehacer.
#[derive(Debug)]
pub struct Historial {
    hecho: VecDeque<Accion>,
    deshecho: Vec<Accion>,
    limite: usize,
}

impl Default for Historial {
    fn default() -> Self {
        Self::new(200)
    }
}

impl Historial {
    pub fn new(limite: usize) -> Self {
        Self { hecho: VecDeque::new(), deshecho: Vec::new(), limite: limite.max(1) }
    }

    /// Anota una operación nueva. Borra lo que hubiera para rehacer, como cualquier editor.
    pub fn registrar(&mut self, a: Accion) {
        let vacia = match &a {
            Accion::Copiar { pares } | Accion::Mover { pares } | Accion::RenombrarVarios { pares } => pares.is_empty(),
            Accion::Eliminar { rutas } => rutas.is_empty(),
            _ => false,
        };
        if vacia {
            return;
        }
        self.deshecho.clear();
        self.hecho.push_back(a);
        if self.hecho.len() > self.limite {
            self.hecho.pop_front();
        }
    }

    /// Deshace la última operación. Si falla, la acción vuelve a su pila para poder reintentarlo.
    pub fn deshacer(&mut self, papelera: &dyn Papelera) -> Resultado<Accion> {
        let a = self.hecho.pop_back().ok_or(Error::HistorialVacio("deshacer"))?;
        match a.deshacer(papelera) {
            Ok(()) => {
                self.deshecho.push(a.clone());
                Ok(a)
            }
            Err(e) => {
                self.hecho.push_back(a);
                Err(e)
            }
        }
    }

    /// Rehace la última operación deshecha.
    pub fn rehacer(&mut self, papelera: &dyn Papelera) -> Resultado<Accion> {
        let a = self.deshecho.pop().ok_or(Error::HistorialVacio("rehacer"))?;
        match a.rehacer(papelera) {
            Ok(()) => {
                self.hecho.push_back(a.clone());
                Ok(a)
            }
            Err(e) => {
                self.deshecho.push(a);
                Err(e)
            }
        }
    }

    pub fn resumen(&self) -> Resumen {
        Resumen { deshacer: self.hecho.back().map(Accion::describir), rehacer: self.deshecho.last().map(Accion::describir) }
    }
}

/// Papelera falsa para pruebas: mueve a una carpeta aparte y recuerda el origen.
#[cfg(test)]
pub(crate) mod prueba {
    use super::*;
    use parking_lot::Mutex;
    use std::path::Path;

    #[derive(Debug)]
    pub struct PapeleraFalsa {
        dir: PathBuf,
        items: Mutex<Vec<(PathBuf, PathBuf)>>,
        contador: std::sync::atomic::AtomicUsize,
    }

    impl PapeleraFalsa {
        pub fn new(dir: &Path) -> Self {
            fs::create_dir_all(dir).unwrap();
            Self { dir: dir.to_path_buf(), items: Mutex::new(Vec::new()), contador: Default::default() }
        }
    }

    impl Papelera for PapeleraFalsa {
        fn enviar(&self, rutas: &[PathBuf]) -> Resultado<()> {
            let mut items = self.items.lock();
            for r in rutas {
                let dest = self.dir.join(self.contador.fetch_add(1, std::sync::atomic::Ordering::Relaxed).to_string());
                fs::rename(r, &dest)?;
                items.push((r.clone(), dest));
            }
            Ok(())
        }

        fn restaurar(&self, rutas: &[PathBuf]) -> Resultado<()> {
            let mut items = self.items.lock();
            for r in rutas {
                let i = items.iter().rposition(|(o, _)| o == r).ok_or_else(|| Error::Papelera("no está en la papelera".into()))?;
                let (o, d) = items.remove(i);
                fs::rename(d, o)?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::prueba::PapeleraFalsa;
    use super::*;
    use proptest::prelude::*;
    use std::collections::BTreeMap;
    use std::path::Path;

    /// Foto del árbol: ruta relativa → contenido (None para carpetas).
    fn foto(raiz: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
        fn rec(raiz: &Path, p: &Path, m: &mut BTreeMap<String, Option<Vec<u8>>>) {
            for e in fs::read_dir(p).unwrap().flatten() {
                let ruta = e.path();
                let rel = ruta.strip_prefix(raiz).unwrap().to_string_lossy().replace('\\', "/");
                if ruta.is_dir() {
                    m.insert(rel, None);
                    rec(raiz, &ruta, m);
                } else {
                    m.insert(rel, Some(fs::read(&ruta).unwrap()));
                }
            }
        }
        let mut m = BTreeMap::new();
        rec(raiz, raiz, &mut m);
        m
    }

    #[derive(Debug, Clone)]
    enum Op {
        Copiar(usize, usize),
        Mover(usize, usize),
        Renombrar(usize, u8),
        Crear(usize, u8),
        Eliminar(usize),
    }

    fn op() -> impl Strategy<Value = Op> {
        prop_oneof![
            (0..20usize, 0..20usize).prop_map(|(a, b)| Op::Copiar(a, b)),
            (0..20usize, 0..20usize).prop_map(|(a, b)| Op::Mover(a, b)),
            (0..20usize, any::<u8>()).prop_map(|(a, n)| Op::Renombrar(a, n)),
            (0..20usize, any::<u8>()).prop_map(|(a, n)| Op::Crear(a, n)),
            (0..20usize).prop_map(Op::Eliminar),
        ]
    }

    /// Elementos y carpetas actuales del árbol, en orden estable.
    fn elementos(raiz: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
        let f = foto(raiz);
        let todos: Vec<PathBuf> = f.keys().map(|k| raiz.join(k)).collect();
        let mut dirs: Vec<PathBuf> = f.iter().filter(|(_, v)| v.is_none()).map(|(k, _)| raiz.join(k)).collect();
        dirs.insert(0, raiz.to_path_buf());
        (todos, dirs)
    }

    fn aplicar(raiz: &Path, op: &Op, pap: &PapeleraFalsa) -> Option<Accion> {
        let (todos, dirs) = elementos(raiz);
        let ctl = Control::new();
        let elegir = |v: &Vec<PathBuf>, i: usize| v.get(i % v.len().max(1)).cloned();
        match op {
            Op::Copiar(a, b) => {
                let (o, d) = (elegir(&todos, *a)?, elegir(&dirs, *b)?);
                let mut h = Vec::new();
                operaciones::copiar(&[o], &d, &ctl, &|_| {}, &mut h).ok()?;
                Some(Accion::Copiar { pares: h })
            }
            Op::Mover(a, b) => {
                let (o, d) = (elegir(&todos, *a)?, elegir(&dirs, *b)?);
                let mut h = Vec::new();
                operaciones::mover(&[o], &d, &ctl, &|_| {}, &mut h).ok()?;
                Some(Accion::Mover { pares: h })
            }
            Op::Renombrar(a, n) => {
                let o = elegir(&todos, *a)?;
                let nuevo = operaciones::renombrar(&o.to_string_lossy(), &format!("r{n}")).ok()?;
                Some(Accion::Renombrar { de: o, a: nuevo.into() })
            }
            Op::Crear(a, n) => {
                let d = elegir(&dirs, *a)?;
                let ruta = operaciones::crear_carpeta(&d.to_string_lossy(), &format!("c{n}")).ok()?;
                Some(Accion::CrearCarpeta { ruta: ruta.into() })
            }
            Op::Eliminar(a) => {
                let o = elegir(&todos, *a)?;
                pap.enviar(std::slice::from_ref(&o)).ok()?;
                Some(Accion::Eliminar { rutas: vec![o] })
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

        /// Cualquier secuencia de operaciones se deshace por completo y se rehace igual.
        #[test]
        fn deshacer_y_rehacer_restauran_el_arbol(ops in prop::collection::vec(op(), 1..12)) {
            let tmp = tempfile::tempdir().unwrap();
            let raiz = tmp.path().join("raiz");
            fs::create_dir_all(raiz.join("a/b")).unwrap();
            fs::write(raiz.join("x.txt"), "equis").unwrap();
            fs::write(raiz.join("a/y.txt"), "ye").unwrap();
            fs::write(raiz.join("a/b/z.bin"), [1u8, 2, 3]).unwrap();
            let pap = PapeleraFalsa::new(&tmp.path().join("papelera"));
            let inicial = foto(&raiz);

            let mut h = Historial::default();
            for o in &ops {
                if let Some(a) = aplicar(&raiz, o, &pap) {
                    h.registrar(a);
                }
            }
            let final_ = foto(&raiz);

            while h.resumen().deshacer.is_some() {
                h.deshacer(&pap).unwrap();
            }
            prop_assert_eq!(foto(&raiz), inicial);

            while h.resumen().rehacer.is_some() {
                h.rehacer(&pap).unwrap();
            }
            prop_assert_eq!(foto(&raiz), final_);
        }
    }

    #[test]
    fn registrar_borra_rehacer_y_respeta_limite() {
        let tmp = tempfile::tempdir().unwrap();
        let pap = PapeleraFalsa::new(&tmp.path().join("p"));
        let mut h = Historial::new(2);
        for i in 0..3 {
            let ruta = tmp.path().join(format!("c{i}"));
            fs::create_dir(&ruta).unwrap();
            h.registrar(Accion::CrearCarpeta { ruta });
        }
        assert_eq!(h.hecho.len(), 2);
        h.deshacer(&pap).unwrap();
        assert!(h.resumen().rehacer.is_some());
        h.registrar(Accion::CrearCarpeta { ruta: tmp.path().join("otra") });
        assert!(h.resumen().rehacer.is_none());
        assert!(matches!(h.rehacer(&pap), Err(Error::HistorialVacio(_))));
    }
}
