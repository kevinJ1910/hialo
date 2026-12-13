//! Vigilancia de carpetas con `notify`: avisa cuando algo cambia en las carpetas abiertas para
//! refrescar solo esas, sin releer el disco a ciegas.
//!
//! Cada panel registra su carpeta con un canal; se vigila la unión (sin recursión, que es lo que se
//! ve en pantalla). Los eventos se agrupan durante [`AGRUPAR`] para no refrescar mil veces al copiar
//! una carpeta grande.

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::Mutex;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

/// Tiempo durante el que se juntan eventos antes de avisar.
pub const AGRUPAR: Duration = Duration::from_millis(250);

/// Recibe las carpetas vigiladas que cambiaron.
pub type Aviso = Arc<dyn Fn(Vec<PathBuf>) + Send + Sync>;

struct Interno {
    observador: RecommendedWatcher,
    /// canal → carpeta que muestra.
    canales: HashMap<String, PathBuf>,
    /// carpeta → cuántos canales la muestran.
    vigiladas: HashMap<PathBuf, usize>,
}

/// Vigila las carpetas abiertas en los paneles.
pub struct Vigilante {
    interno: Mutex<Interno>,
}

impl std::fmt::Debug for Vigilante {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vigilante").field("carpetas", &self.interno.lock().vigiladas.len()).finish()
    }
}

impl Vigilante {
    pub fn new(aviso: Aviso) -> notify::Result<Self> {
        let (tx, rx) = mpsc::channel::<PathBuf>();
        let observador = notify::recommended_watcher(move |ev: notify::Result<notify::Event>| match ev {
            Ok(ev) if !matches!(ev.kind, notify::EventKind::Access(_)) => {
                for p in ev.paths {
                    let _ = tx.send(p);
                }
            }
            Ok(_) => {}
            Err(e) => tracing::debug!(error = %e, "error de vigilancia"),
        })?;
        std::thread::Builder::new()
            .name("hialo-vigilancia".into())
            .spawn(move || agrupar(&rx, &aviso))
            .map_err(|e| notify::Error::generic(&e.to_string()))?;
        Ok(Self { interno: Mutex::new(Interno { observador, canales: HashMap::new(), vigiladas: HashMap::new() }) })
    }

    /// El panel `canal` ahora muestra `ruta` (o nada si es `None`).
    pub fn mostrar(&self, canal: &str, ruta: Option<&Path>) {
        let mut i = self.interno.lock();
        if let Some(anterior) = i.canales.remove(canal) {
            soltar(&mut i, &anterior);
        }
        let Some(ruta) = ruta else { return };
        let ruta = ruta.to_path_buf();
        i.canales.insert(canal.to_string(), ruta.clone());
        let n = i.vigiladas.entry(ruta.clone()).or_insert(0);
        *n += 1;
        if *n == 1 {
            if let Err(e) = i.observador.watch(&ruta, RecursiveMode::NonRecursive) {
                tracing::debug!(ruta = %ruta.display(), error = %e, "no se puede vigilar");
            }
        }
    }

    /// Carpetas vigiladas ahora mismo.
    pub fn carpetas(&self) -> Vec<PathBuf> {
        self.interno.lock().vigiladas.keys().cloned().collect()
    }
}

fn soltar(i: &mut Interno, ruta: &Path) {
    if let Some(n) = i.vigiladas.get_mut(ruta) {
        *n -= 1;
        if *n == 0 {
            i.vigiladas.remove(ruta);
            let _ = i.observador.unwatch(ruta);
        }
    }
}

/// Junta rutas durante [`AGRUPAR`] y avisa con las carpetas que las contienen.
fn agrupar(rx: &mpsc::Receiver<PathBuf>, aviso: &Aviso) {
    while let Ok(primera) = rx.recv() {
        let mut carpetas = BTreeSet::new();
        let mut anotar = |p: PathBuf| {
            if let Some(padre) = p.parent() {
                carpetas.insert(padre.to_path_buf());
            }
            carpetas.insert(p);
        };
        anotar(primera);
        let limite = std::time::Instant::now() + AGRUPAR;
        while let Some(resto) = limite.checked_duration_since(std::time::Instant::now()) {
            match rx.recv_timeout(resto) {
                Ok(p) => anotar(p),
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
        aviso(carpetas.into_iter().collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn avisa_cambios_en_carpetas_abiertas() {
        let d = tempfile::tempdir().unwrap();
        let carpeta = d.path().canonicalize().unwrap();
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let v = Vigilante::new(Arc::new(move |c| {
            let _ = tx.lock().send(c);
        }))
        .unwrap();
        v.mostrar("panel-1", Some(&carpeta));
        v.mostrar("panel-2", Some(&carpeta));
        assert_eq!(v.carpetas(), vec![carpeta.clone()]);
        std::fs::write(carpeta.join("nuevo.txt"), "x").unwrap();
        let cambios: Vec<PathBuf> = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(cambios.contains(&carpeta), "{cambios:?}");
        v.mostrar("panel-1", None);
        assert_eq!(v.carpetas().len(), 1, "panel-2 sigue mostrándola");
        v.mostrar("panel-2", None);
        assert!(v.carpetas().is_empty());
    }
}
