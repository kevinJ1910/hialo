//! Cola de operaciones en segundo plano.
//!
//! Copiar, mover y eliminar se ejecutan en su propio hilo, con progreso, pausa, reanudación y
//! cancelación. Al terminar (también si se cancela a mitad) lo hecho se anota en el historial para
//! poder deshacerlo. La interfaz nunca espera a una tarea.

use crate::control::Control;
use crate::historial::{Accion, Historial, Papelera, Resumen};
use crate::operaciones::{self, Avance};
use crate::Error;
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Trabajo que se puede encolar.
#[derive(Debug, Clone)]
pub enum Trabajo {
    Copiar {
        origenes: Vec<PathBuf>,
        destino: PathBuf,
    },
    Mover {
        origenes: Vec<PathBuf>,
        destino: PathBuf,
    },
    Eliminar {
        rutas: Vec<PathBuf>,
    },
    /// Comprimir `origenes` en el `.zip` nuevo `destino`.
    Comprimir {
        origenes: Vec<PathBuf>,
        destino: PathBuf,
    },
    /// Extraer `zip` en la carpeta nueva `destino`.
    Extraer {
        zip: PathBuf,
        destino: PathBuf,
    },
}

impl Trabajo {
    fn tipo(&self) -> &'static str {
        match self {
            Trabajo::Copiar { .. } => "copiar",
            Trabajo::Mover { .. } => "mover",
            Trabajo::Eliminar { .. } => "eliminar",
            Trabajo::Comprimir { .. } => "comprimir",
            Trabajo::Extraer { .. } => "extraer",
        }
    }

    /// Carpetas afectadas (para refrescar listados y tamaños al terminar).
    pub fn rutas(&self) -> Vec<PathBuf> {
        match self {
            Trabajo::Copiar { origenes, destino } | Trabajo::Mover { origenes, destino } => {
                let mut v = origenes.clone();
                v.push(destino.clone());
                v
            }
            Trabajo::Eliminar { rutas } => rutas.clone(),
            Trabajo::Comprimir { destino, .. } | Trabajo::Extraer { destino, .. } => vec![destino.clone()],
        }
    }
}

/// Fase de una tarea.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fase {
    EnCurso,
    Pausada,
    Terminada,
    Cancelada,
    Fallida,
}

/// Estado de una tarea tal como lo ve la interfaz.
#[derive(Debug, Clone, Serialize)]
pub struct EstadoTarea {
    pub id: u64,
    pub tipo: &'static str,
    pub fase: Fase,
    pub avance: Avance,
    pub elementos: usize,
    pub error: Option<String>,
}

struct Tarea {
    estado: Mutex<EstadoTarea>,
    control: Control,
}

/// Función que recibe cada cambio de estado (para emitir eventos a la interfaz).
pub type Observador = Arc<dyn Fn(&EstadoTarea, &[PathBuf]) + Send + Sync>;
/// Función que recibe los movimientos hechos (mover, renombrar, deshacer…), en orden.
pub type AlMover = Arc<dyn Fn(&[crate::operaciones::Par]) + Send + Sync>;

/// Cola de tareas con historial compartido.
pub struct Cola {
    tareas: Mutex<BTreeMap<u64, Arc<Tarea>>>,
    siguiente: AtomicU64,
    historial: Arc<Mutex<Historial>>,
    papelera: Arc<dyn Papelera>,
    observador: Observador,
    al_mover: Mutex<Option<AlMover>>,
}

impl std::fmt::Debug for Cola {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cola").field("tareas", &self.tareas.lock().len()).finish()
    }
}

/// Intervalo mínimo entre avisos de progreso de una tarea.
const INTERVALO: Duration = Duration::from_millis(100);

impl Cola {
    pub fn new(papelera: Arc<dyn Papelera>, observador: Observador) -> Arc<Self> {
        Arc::new(Self {
            tareas: Mutex::new(BTreeMap::new()),
            siguiente: AtomicU64::new(1),
            historial: Arc::new(Mutex::new(Historial::default())),
            papelera,
            observador,
            al_mover: Mutex::new(None),
        })
    }

    /// Inicia un trabajo en segundo plano y devuelve su id.
    pub fn encolar(self: &Arc<Self>, trabajo: Trabajo) -> u64 {
        let id = self.siguiente.fetch_add(1, Ordering::Relaxed);
        let elementos = match &trabajo {
            Trabajo::Copiar { origenes, .. } | Trabajo::Mover { origenes, .. } => origenes.len(),
            Trabajo::Eliminar { rutas } => rutas.len(),
            Trabajo::Comprimir { origenes, .. } => origenes.len(),
            Trabajo::Extraer { .. } => 1,
        };
        let tarea = Arc::new(Tarea {
            estado: Mutex::new(EstadoTarea {
                id,
                tipo: trabajo.tipo(),
                fase: Fase::EnCurso,
                avance: Avance::default(),
                elementos,
                error: None,
            }),
            control: Control::new(),
        });
        self.tareas.lock().insert(id, tarea.clone());
        let cola = self.clone();
        std::thread::spawn(move || cola.ejecutar(&tarea, trabajo));
        id
    }

    fn ejecutar(&self, tarea: &Tarea, trabajo: Trabajo) {
        let rutas = trabajo.rutas();
        let inicio = Instant::now();
        tracing::info!(tipo = trabajo.tipo(), elementos = tarea.estado.lock().elementos, "tarea iniciada");
        (self.observador)(&tarea.estado.lock().clone(), &[]);

        let ultimo: Mutex<Option<Instant>> = Mutex::new(None);
        let aviso = |a: &Avance| {
            let mut u = ultimo.lock();
            if u.is_none_or(|t| t.elapsed() >= INTERVALO) {
                *u = Some(Instant::now());
                let e = {
                    let mut e = tarea.estado.lock();
                    e.avance = a.clone();
                    e.clone()
                };
                (self.observador)(&e, &[]);
            }
        };
        let mut pares = Vec::new();
        let (resultado, accion) = match &trabajo {
            Trabajo::Copiar { origenes, destino } => {
                let r = operaciones::copiar(origenes, destino, &tarea.control, &aviso, &mut pares);
                (r, Accion::Copiar { pares })
            }
            Trabajo::Mover { origenes, destino } => {
                let r = operaciones::mover(origenes, destino, &tarea.control, &aviso, &mut pares);
                (r, Accion::Mover { pares })
            }
            Trabajo::Eliminar { rutas } => {
                let r = tarea.control.punto().and_then(|_| self.papelera.enviar(rutas));
                let hechas = if r.is_ok() { rutas.clone() } else { Vec::new() };
                (r, Accion::Eliminar { rutas: hechas })
            }
            Trabajo::Comprimir { origenes, destino } => {
                let r = crate::comprimir::comprimir(origenes, destino, &tarea.control, &aviso);
                (r, Accion::Crear { ruta: destino.clone(), que: "comprimir" })
            }
            Trabajo::Extraer { zip, destino } => {
                let r = crate::comprimir::extraer(zip, destino, &tarea.control, &aviso);
                (r, Accion::Crear { ruta: destino.clone(), que: "extraer" })
            }
        };
        self.avisar_movimientos(&accion, false);
        // Un zip o una extracción que no terminó no deja nada: no hay qué deshacer.
        let sin_efecto = matches!(accion, Accion::Crear { .. }) && resultado.is_err();
        if !sin_efecto {
            self.historial.lock().registrar(accion);
        }

        let final_ = {
            let mut e = tarea.estado.lock();
            e.avance.hechos = e.avance.total.max(e.avance.hechos);
            match &resultado {
                Ok(()) => e.fase = Fase::Terminada,
                Err(Error::Cancelado) => e.fase = Fase::Cancelada,
                Err(err) => {
                    e.fase = Fase::Fallida;
                    e.error = Some(err.to_string());
                }
            }
            e.clone()
        };
        tracing::info!(id = final_.id, fase = ?final_.fase, ms = inicio.elapsed().as_millis() as u64, "tarea terminada");
        (self.observador)(&final_, &rutas);
    }

    fn con_tarea(&self, id: u64, f: impl FnOnce(&Tarea)) {
        if let Some(t) = self.tareas.lock().get(&id).cloned() {
            f(&t);
        }
    }

    pub fn pausar(&self, id: u64) {
        self.con_tarea(id, |t| {
            t.control.pausar();
            let e = {
                let mut e = t.estado.lock();
                if e.fase == Fase::EnCurso {
                    e.fase = Fase::Pausada;
                }
                e.clone()
            };
            (self.observador)(&e, &[]);
        });
    }

    pub fn reanudar(&self, id: u64) {
        self.con_tarea(id, |t| {
            let e = {
                let mut e = t.estado.lock();
                if e.fase == Fase::Pausada {
                    e.fase = Fase::EnCurso;
                }
                e.clone()
            };
            t.control.reanudar();
            (self.observador)(&e, &[]);
        });
    }

    pub fn cancelar(&self, id: u64) {
        self.con_tarea(id, |t| t.control.cancelar());
    }

    /// Estado de todas las tareas, más recientes primero.
    pub fn tareas(&self) -> Vec<EstadoTarea> {
        self.tareas.lock().values().rev().map(|t| t.estado.lock().clone()).collect()
    }

    /// Quita de la lista las tareas que ya acabaron.
    pub fn limpiar(&self) {
        self.tareas.lock().retain(|_, t| matches!(t.estado.lock().fase, Fase::EnCurso | Fase::Pausada));
    }

    /// Anota una operación instantánea (renombrar, crear carpeta) para poder deshacerla.
    /// Anota una operación hecha fuera de la cola (renombrar, crear carpeta…).
    pub fn registrar(&self, a: Accion) {
        self.avisar_movimientos(&a, false);
        self.historial.lock().registrar(a);
    }

    pub fn deshacer(&self) -> crate::Resultado<Accion> {
        let a = self.historial.lock().deshacer(self.papelera.as_ref())?;
        self.avisar_movimientos(&a, true);
        Ok(a)
    }

    pub fn rehacer(&self) -> crate::Resultado<Accion> {
        let a = self.historial.lock().rehacer(self.papelera.as_ref())?;
        self.avisar_movimientos(&a, false);
        Ok(a)
    }

    /// Registra quién debe enterarse de los movimientos (p. ej. las etiquetas).
    pub fn al_mover(&self, f: AlMover) {
        *self.al_mover.lock() = Some(f);
    }

    fn avisar_movimientos(&self, a: &Accion, inversa: bool) {
        let m = a.movimientos(inversa);
        if m.is_empty() {
            return;
        }
        if let Some(f) = self.al_mover.lock().clone() {
            f(&m);
        }
    }

    pub fn resumen(&self) -> Resumen {
        self.historial.lock().resumen()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::historial::prueba::PapeleraFalsa;
    use std::fs;

    fn esperar(cola: &Cola, id: u64) -> EstadoTarea {
        for _ in 0..500 {
            let e = cola.tareas().into_iter().find(|t| t.id == id).unwrap();
            if !matches!(e.fase, Fase::EnCurso | Fase::Pausada) {
                return e;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("la tarea no terminó");
    }

    #[test]
    fn copia_en_segundo_plano_y_deshace() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir(d.path().join("dest")).unwrap();
        fs::write(d.path().join("a.txt"), "hola").unwrap();
        let avisos = Arc::new(Mutex::new(Vec::new()));
        let a2 = avisos.clone();
        let cola = Cola::new(Arc::new(PapeleraFalsa::new(&d.path().join("p"))), Arc::new(move |e, _| a2.lock().push(e.fase.clone())));
        let id = cola.encolar(Trabajo::Copiar { origenes: vec![d.path().join("a.txt")], destino: d.path().join("dest") });
        assert_eq!(esperar(&cola, id).fase, Fase::Terminada);
        assert!(d.path().join("dest").join("a.txt").exists());
        assert_eq!(avisos.lock().last(), Some(&Fase::Terminada));
        assert_eq!(cola.resumen().deshacer.as_deref(), Some("copiar 1 elemento"));
        cola.deshacer().unwrap();
        assert!(!d.path().join("dest").join("a.txt").exists());
        cola.limpiar();
        assert!(cola.tareas().is_empty());
    }

    #[test]
    fn comprime_extrae_y_deshace() {
        let d = tempfile::tempdir().unwrap();
        let fotos = d.path().join("Fotos");
        fs::create_dir(&fotos).unwrap();
        fs::write(fotos.join("a.txt"), "hola").unwrap();
        let cola = Cola::new(Arc::new(PapeleraFalsa::new(&d.path().join("p"))), Arc::new(|_, _| {}));
        let zip = d.path().join("Fotos.zip");
        let id = cola.encolar(Trabajo::Comprimir { origenes: vec![fotos.clone()], destino: zip.clone() });
        assert_eq!(esperar(&cola, id).fase, Fase::Terminada);
        assert!(zip.is_file());
        assert_eq!(cola.resumen().deshacer.as_deref(), Some("comprimir «Fotos.zip»"));

        let carpeta = d.path().join("Extraído");
        let id = cola.encolar(Trabajo::Extraer { zip: zip.clone(), destino: carpeta.clone() });
        assert_eq!(esperar(&cola, id).fase, Fase::Terminada);
        assert_eq!(fs::read_to_string(carpeta.join("Fotos/a.txt")).unwrap(), "hola");

        // Deshacer manda lo creado a la papelera (los originales no se tocan) y rehacer lo recupera.
        cola.deshacer().unwrap();
        assert!(!carpeta.exists());
        cola.deshacer().unwrap();
        assert!(!zip.exists());
        assert!(fotos.join("a.txt").exists());
        cola.rehacer().unwrap();
        assert!(zip.is_file());

        // Un zip roto falla sin dejar nada ni anotar nada en el historial.
        let roto = d.path().join("roto.zip");
        fs::write(&roto, "no es un zip").unwrap();
        let id = cola.encolar(Trabajo::Extraer { zip: roto, destino: d.path().join("roto") });
        assert_eq!(esperar(&cola, id).fase, Fase::Fallida);
        assert!(!d.path().join("roto").exists());
        assert_eq!(cola.resumen().deshacer.as_deref(), Some("comprimir «Fotos.zip»"));
    }

    #[test]
    fn pausada_y_cancelada() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir(d.path().join("dest")).unwrap();
        fs::write(d.path().join("g.bin"), vec![7u8; 9 << 20]).unwrap();
        let cola = Cola::new(Arc::new(PapeleraFalsa::new(&d.path().join("p"))), Arc::new(|_, _| {}));
        let id = cola.encolar(Trabajo::Copiar { origenes: vec![d.path().join("g.bin")], destino: d.path().join("dest") });
        cola.pausar(id);
        cola.cancelar(id);
        let e = esperar(&cola, id);
        assert!(matches!(e.fase, Fase::Cancelada | Fase::Terminada), "{e:?}");
        if e.fase == Fase::Cancelada {
            assert!(!d.path().join("dest/g.bin").exists() || fs::metadata(d.path().join("dest/g.bin")).unwrap().len() == 9 << 20);
        }
    }

    #[test]
    fn las_etiquetas_siguen_a_mover_renombrar_y_deshacer() {
        use crate::organizacion::{Clase, Organizacion};
        let d = tempfile::tempdir().unwrap();
        fs::create_dir(d.path().join("dest")).unwrap();
        let f = d.path().join("a.txt");
        fs::write(&f, "hola").unwrap();
        let org = Arc::new(Organizacion::en_memoria().unwrap());
        let e = org.crear_marca("Importante", "#e5484d", Clase::Etiqueta).unwrap();
        org.marcar(std::slice::from_ref(&f), e, true).unwrap();
        let cola = Cola::new(Arc::new(PapeleraFalsa::new(&d.path().join("p"))), Arc::new(|_, _| {}));
        let o = org.clone();
        cola.al_mover(Arc::new(move |pares| o.mover(pares).unwrap()));
        let ruta = |r: &std::path::Path| r.to_string_lossy().into_owned();

        let id = cola.encolar(Trabajo::Mover { origenes: vec![f.clone()], destino: d.path().join("dest") });
        assert_eq!(esperar(&cola, id).fase, Fase::Terminada);
        let movido = d.path().join("dest").join("a.txt");
        assert_eq!(org.rutas_de(e).unwrap(), [ruta(&movido)]);

        // Renombrado masivo registrado en la cola.
        let propuestas = crate::renombrado::proponer(
            std::slice::from_ref(&movido),
            &crate::renombrado::Patron { plantilla: "nuevo".into(), ..Default::default() },
        )
        .unwrap();
        let pasos = crate::renombrado::aplicar(&propuestas).unwrap();
        cola.registrar(Accion::RenombrarVarios { pares: pasos });
        assert_eq!(org.rutas_de(e).unwrap(), [ruta(&d.path().join("dest").join("nuevo.txt"))]);
        assert_eq!(cola.resumen().deshacer.as_deref(), Some("renombrar 1 elemento"));

        cola.deshacer().unwrap();
        assert_eq!(org.rutas_de(e).unwrap(), [ruta(&movido)]);
        cola.deshacer().unwrap();
        assert_eq!(org.rutas_de(e).unwrap(), [ruta(&f)]);
        assert!(f.exists());
        cola.rehacer().unwrap();
        assert_eq!(org.rutas_de(e).unwrap(), [ruta(&movido)]);
    }
}
