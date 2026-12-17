//! Servicio de índice: escaneo inicial en segundo plano, persistencia en SQLite y actualización
//! incremental con `notify` (vigilancia recursiva de las carpetas indexadas).

use crate::contenido::{Coincidencia, Contenido};
use crate::indice::{Ent, Hallazgo, Indice};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::{Mutex, RwLock};
use rusqlite::Connection;
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// Carpetas que no se indexan por defecto: enormes y sin interés para buscar por nombre.
pub const EXCLUIR_POR_DEFECTO: &[&str] =
    &[".git", "node_modules", "target", "AppData", "$Recycle.Bin", "System Volume Information", ".cache", ".Trash"];

/// Estado del índice para la interfaz.
#[derive(Debug, Clone, Serialize)]
pub struct EstadoIndice {
    pub elementos: usize,
    pub escaneando: bool,
    /// Archivos cuyo contenido está indexado.
    pub contenido: usize,
    pub indexando_contenido: bool,
    pub raices: Vec<String>,
}

/// Índice compartido con su escaneo, vigilancia y guardado.
pub struct Servicio {
    indice: Arc<RwLock<Indice>>,
    escaneando: Arc<AtomicBool>,
    raices: Vec<PathBuf>,
    _vigilante: Mutex<Option<RecommendedWatcher>>,
    contenido: Option<Arc<Contenido>>,
    cancelar: AtomicBool,
}

impl std::fmt::Debug for Servicio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Servicio").field("raices", &self.raices).finish()
    }
}

fn ms(t: std::io::Result<std::time::SystemTime>) -> u64 {
    t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Recorre `raiz` en paralelo (jwalk) y devuelve un índice nuevo.
pub fn escanear(raiz: &Path, excluir: &[String]) -> Indice {
    let excluir: Vec<String> = excluir.to_vec();
    let walker =
        jwalk::WalkDir::new(raiz).skip_hidden(false).follow_links(false).min_depth(1).parallelism(crate::paralelismo()).process_read_dir(
            move |_, _, _, hijos| {
                for h in hijos.iter_mut().flatten() {
                    if h.file_type.is_dir() && excluir.iter().any(|x| h.file_name.to_string_lossy() == *x) {
                        h.read_children_path = None;
                    }
                }
            },
        );
    let mut i = Indice::new();
    for e in walker.into_iter().flatten() {
        let es_dir = e.file_type.is_dir();
        let (tamano, modificado) = match e.metadata() {
            Ok(m) => (if es_dir { 0 } else { m.len() }, ms(m.modified())),
            Err(_) => (0, 0),
        };
        let dir = i.id_dir(&e.parent_path.to_string_lossy());
        i.empujar(Ent { nombre: e.file_name.to_string_lossy().into(), dir, es_dir, tamano, modificado, vivo: true });
    }
    i
}

/// Guarda el índice completo en SQLite (reemplaza lo anterior en una transacción).
pub fn guardar(indice: &Indice, ruta: &Path) -> rusqlite::Result<()> {
    if let Some(d) = ruta.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let mut c = Connection::open(ruta)?;
    c.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;
         CREATE TABLE IF NOT EXISTS dirs (id INTEGER PRIMARY KEY, ruta TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS ents (dir INTEGER NOT NULL, nombre TEXT NOT NULL, es_dir INTEGER NOT NULL, tamano INTEGER NOT NULL, modificado INTEGER NOT NULL);",
    )?;
    let t = c.transaction()?;
    t.execute("DELETE FROM dirs", [])?;
    t.execute("DELETE FROM ents", [])?;
    {
        let mut d = t.prepare("INSERT INTO dirs (id, ruta) VALUES (?1, ?2)")?;
        for (id, r) in indice.dirs.iter().enumerate() {
            d.execute(rusqlite::params![id as i64, &**r])?;
        }
        let mut e = t.prepare("INSERT INTO ents (dir, nombre, es_dir, tamano, modificado) VALUES (?1, ?2, ?3, ?4, ?5)")?;
        for x in indice.ents.iter().filter(|x| x.vivo) {
            e.execute(rusqlite::params![x.dir as i64, &*x.nombre, x.es_dir, x.tamano as i64, x.modificado as i64])?;
        }
    }
    t.commit()
}

/// Carga un índice guardado. Devuelve un índice vacío si no existe.
pub fn cargar(ruta: &Path) -> rusqlite::Result<Indice> {
    let mut i = Indice::new();
    if !ruta.exists() {
        return Ok(i);
    }
    let c = Connection::open(ruta)?;
    let mut d = c.prepare("SELECT ruta FROM dirs ORDER BY id")?;
    let rutas = d.query_map([], |f| f.get::<_, String>(0))?;
    for r in rutas {
        i.id_dir(&r?);
    }
    let mut e = c.prepare("SELECT dir, nombre, es_dir, tamano, modificado FROM ents")?;
    let filas = e.query_map([], |f| {
        Ok(Ent {
            dir: f.get::<_, i64>(0)? as u32,
            nombre: f.get::<_, String>(1)?.into(),
            es_dir: f.get(2)?,
            tamano: f.get::<_, i64>(3)? as u64,
            modificado: f.get::<_, i64>(4)? as u64,
            vivo: true,
        })
    })?;
    for x in filas {
        i.empujar(x?);
    }
    Ok(i)
}

impl Servicio {
    /// Carga el índice guardado (si hay), lanza un escaneo en segundo plano y vigila las raíces.
    /// `avisar` se llama cuando cambia el estado (al terminar el escaneo).
    /// Con `dir_contenido` también se indexa el contenido de texto, código y PDF.
    pub fn iniciar(
        bd: PathBuf,
        dir_contenido: Option<PathBuf>,
        raices: Vec<PathBuf>,
        excluir: Vec<String>,
        avisar: Arc<dyn Fn(EstadoIndice) + Send + Sync>,
    ) -> Arc<Self> {
        let indice = Arc::new(RwLock::new(Indice::new()));
        let escaneando = Arc::new(AtomicBool::new(true));
        let (tx, rx) = mpsc::channel::<PathBuf>();
        let vigilante = notify::recommended_watcher(move |ev: notify::Result<notify::Event>| {
            if let Ok(ev) = ev {
                if !matches!(ev.kind, notify::EventKind::Access(_)) {
                    for p in ev.paths {
                        let _ = tx.send(p);
                    }
                }
            }
        })
        .map_err(|e| tracing::warn!(error = %e, "índice sin vigilancia"))
        .ok();
        let contenido =
            dir_contenido.and_then(|d| Contenido::abrir(&d).map_err(|e| tracing::warn!(error = %e, "sin búsqueda en contenido")).ok());
        let s = Arc::new(Self {
            indice: indice.clone(),
            escaneando: escaneando.clone(),
            raices: raices.clone(),
            _vigilante: Mutex::new(vigilante),
            contenido,
            cancelar: AtomicBool::new(false),
        });

        let s2 = s.clone();
        let _ = std::thread::Builder::new().name("hialo-indice".into()).spawn(move || {
            let inicio = Instant::now();
            match cargar(&bd) {
                Ok(i) if !i.is_empty() => {
                    tracing::info!(elementos = i.len(), ms = inicio.elapsed().as_millis() as u64, "índice cargado");
                    *s2.indice.write() = i;
                    avisar(s2.estado());
                }
                Ok(_) => {}
                Err(e) => tracing::warn!(error = %e, "no se pudo cargar el índice"),
            }
            // Siempre se reescanea al arrancar: lo guardado sirve para buscar mientras tanto.
            let inicio = Instant::now();
            let mut nuevo = Indice::new();
            for r in &raices {
                let parcial = escanear(r, &excluir);
                fusionar(&mut nuevo, parcial);
            }
            tracing::info!(elementos = nuevo.len(), ms = inicio.elapsed().as_millis() as u64, "escaneo terminado");
            *s2.indice.write() = nuevo;
            s2.escaneando.store(false, Ordering::Relaxed);
            if let Some(v) = s2._vigilante.lock().as_mut() {
                for r in &raices {
                    if let Err(e) = v.watch(r, RecursiveMode::Recursive) {
                        tracing::warn!(raiz = %r.display(), error = %e, "no se puede vigilar la raíz");
                    }
                }
            }
            avisar(s2.estado());
            if let Err(e) = guardar(&s2.indice.read(), &bd) {
                tracing::warn!(error = %e, "no se pudo guardar el índice");
            }
            // Contenido en otro hilo de baja prioridad: no retrasa los cambios del índice de nombres.
            if let Some(c) = s2.contenido.clone() {
                let s3 = s2.clone();
                let avisar = avisar.clone();
                let _ = std::thread::Builder::new().name("hialo-contenido".into()).spawn(move || {
                    let inicio = Instant::now();
                    let archivos: Vec<PathBuf> = {
                        let i = s3.indice.read();
                        (0..i.ents.len()).filter(|&n| i.ents[n].vivo && !i.ents[n].es_dir).map(|n| i.ruta(n)).collect()
                    };
                    c.indexar_todo(archivos, &s3.cancelar);
                    tracing::info!(
                        archivos = c.indexados.load(Ordering::Relaxed),
                        ms = inicio.elapsed().as_millis() as u64,
                        "contenido indexado"
                    );
                    avisar(s3.estado());
                });
            }
            actualizar(&s2, &rx, &bd, &excluir);
        });
        s
    }

    pub fn buscar(&self, consulta: &str, limite: usize, dentro: Option<&Path>) -> Vec<Hallazgo> {
        self.indice.read().buscar(consulta, limite, dentro)
    }

    /// ¿Está `ruta` dentro de alguna carpeta indexada?
    pub fn cubre(&self, ruta: &Path) -> bool {
        self.raices.iter().any(|r| ruta.starts_with(r))
    }

    /// Busca dentro del contenido de los archivos.
    pub fn buscar_contenido(&self, consulta: &str, limite: usize, dentro: Option<&Path>) -> Vec<Coincidencia> {
        self.contenido.as_ref().map(|c| c.buscar(consulta, limite, dentro)).unwrap_or_default()
    }

    /// Detiene el indexado de contenido (al cerrar la app).
    pub fn detener(&self) {
        self.cancelar.store(true, Ordering::Relaxed);
    }

    pub fn estado(&self) -> EstadoIndice {
        EstadoIndice {
            elementos: self.indice.read().len(),
            escaneando: self.escaneando.load(Ordering::Relaxed),
            contenido: self.contenido.as_ref().map(|c| c.indexados.load(Ordering::Relaxed)).unwrap_or(0),
            indexando_contenido: self.contenido.as_ref().is_some_and(|c| c.trabajando.load(Ordering::Relaxed)),
            raices: self.raices.iter().map(|r| r.to_string_lossy().into_owned()).collect(),
        }
    }
}

/// Añade a `destino` todo lo de `origen` (otra raíz).
fn fusionar(destino: &mut Indice, origen: Indice) {
    for e in origen.ents {
        let dir = destino.id_dir(&origen.dirs[e.dir as usize]);
        destino.empujar(Ent { dir, ..e });
    }
}

fn excluida(p: &Path, excluir: &[String]) -> bool {
    p.components().any(|c| excluir.iter().any(|x| c.as_os_str().to_string_lossy() == *x))
}

/// Aplica los cambios del disco al índice, en lotes, y guarda cada cierto tiempo.
fn actualizar(s: &Servicio, rx: &mpsc::Receiver<PathBuf>, bd: &Path, excluir: &[String]) {
    const GUARDAR_CADA: Duration = Duration::from_secs(300);
    let mut ultimo_guardado = Instant::now();
    let mut sucio = false;
    loop {
        let primera = match rx.recv_timeout(GUARDAR_CADA) {
            Ok(p) => p,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if sucio {
                    let mut i = s.indice.write();
                    i.compactar();
                    drop(i);
                    let _ = guardar(&s.indice.read(), bd);
                    sucio = false;
                    ultimo_guardado = Instant::now();
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        };
        let mut rutas = BTreeSet::from([primera]);
        while let Ok(p) = rx.recv_timeout(Duration::from_millis(200)) {
            rutas.insert(p);
        }
        let rutas: Vec<PathBuf> = rutas.into_iter().filter(|r| !excluida(r, excluir)).collect();
        let mut i = s.indice.write();
        for r in &rutas {
            match std::fs::symlink_metadata(r) {
                Ok(m) if m.is_dir() => {
                    i.poner(r, true, 0, ms(m.modified()));
                    // Carpeta nueva o renombrada: indexar su contenido.
                    let sub = escanear(r, excluir);
                    if !sub.is_empty() {
                        i.quitar_contenido(r);
                        fusionar(&mut i, sub);
                    }
                }
                Ok(m) => i.poner(r, false, m.len(), ms(m.modified())),
                Err(_) => i.quitar(r),
            }
        }
        sucio = true;
        drop(i);
        if let Some(c) = &s.contenido {
            let mut cambio = false;
            for r in &rutas {
                if r.is_dir() {
                    continue;
                }
                if r.exists() {
                    cambio |= c.actualizar(r);
                } else {
                    c.quitar(r);
                    cambio = true;
                }
            }
            if cambio {
                c.confirmar();
            }
        }
        if ultimo_guardado.elapsed() > GUARDAR_CADA {
            let _ = guardar(&s.indice.read(), bd);
            sucio = false;
            ultimo_guardado = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn escanea_excluye_guarda_y_carga() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("proyecto/node_modules/x")).unwrap();
        fs::write(d.path().join("proyecto/informe.pdf"), "pdf").unwrap();
        fs::write(d.path().join("proyecto/node_modules/x/basura.js"), "js").unwrap();
        let excluir: Vec<String> = EXCLUIR_POR_DEFECTO.iter().map(|s| s.to_string()).collect();
        let i = escanear(d.path(), &excluir);
        assert_eq!(i.buscar("informe", 5, None)[0].tamano, 3);
        assert!(i.buscar("basura", 5, None).is_empty());
        let bd = d.path().join("indice.db");
        guardar(&i, &bd).unwrap();
        let j = cargar(&bd).unwrap();
        assert_eq!(j.len(), i.len());
        assert_eq!(j.buscar("informe", 5, None)[0].ruta, i.buscar("informe", 5, None)[0].ruta);
    }

    #[test]
    fn servicio_se_actualiza_con_cambios_en_disco() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("raiz")).unwrap();
        let raiz = d.path().join("raiz").canonicalize().unwrap();
        fs::write(raiz.join("antes.txt"), "a").unwrap();
        fs::write(raiz.join("acta.md"), "presupuesto aprobado").unwrap();
        let s = Servicio::iniciar(d.path().join("i.db"), Some(d.path().join("contenido")), vec![raiz.clone()], vec![], Arc::new(|_| {}));
        let esperar = |q: &str, hay: bool| {
            for _ in 0..100 {
                if s.buscar(q, 5, None).is_empty() != hay {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            false
        };
        assert!(esperar("antes", true));
        fs::write(raiz.join("despues.txt"), "b").unwrap();
        assert!(esperar("despues", true), "un archivo nuevo debe aparecer");
        fs::remove_file(raiz.join("antes.txt")).unwrap();
        assert!(esperar("antes", false), "un archivo borrado debe desaparecer");
        assert!(!s.estado().escaneando);
        let mut hay = false;
        for _ in 0..100 {
            if !s.buscar_contenido("presupuesto", 5, None).is_empty() {
                hay = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(hay, "el contenido se indexa en segundo plano");
    }
}
