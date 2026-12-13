//! Historial de versiones ligero para carpetas marcadas.
//!
//! Cada vez que cambia un archivo de una carpeta versionada se guarda una copia de su contenido en
//! un almacén direccionado por contenido (`objetos/ab/<blake3>`), así dos versiones iguales ocupan
//! una sola vez. Los metadatos van en SQLite. Restaurar nunca pisa nada sin guardar antes la versión
//! actual, así que también se puede deshacer.

use crate::control::Control;
use crate::{Error, Resultado};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Tamaño máximo por defecto de un archivo versionado.
pub const MAX_PREDETERMINADO: u64 = 50 * 1024 * 1024;
/// Días que se guardan las versiones por defecto.
pub const DIAS_PREDETERMINADOS: u32 = 30;
/// Versiones más recientes de cada archivo que se conservan aunque sean antiguas.
const MINIMO_POR_ARCHIVO: i64 = 3;

const ESQUEMA: &str = "
CREATE TABLE IF NOT EXISTS carpetas (
    ruta TEXT PRIMARY KEY,
    dias INTEGER NOT NULL,
    max_bytes INTEGER NOT NULL,
    creada INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS versiones (
    id INTEGER PRIMARY KEY,
    ruta TEXT NOT NULL,
    carpeta TEXT NOT NULL,
    hash TEXT NOT NULL,
    tamano INTEGER NOT NULL,
    modificado INTEGER NOT NULL,
    guardado INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS versiones_ruta ON versiones(ruta, guardado);
CREATE INDEX IF NOT EXISTS versiones_carpeta ON versiones(carpeta);
CREATE INDEX IF NOT EXISTS versiones_hash ON versiones(hash);
";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CarpetaVersionada {
    pub ruta: String,
    pub dias: u32,
    pub max_bytes: u64,
    pub versiones: u64,
    pub archivos: u64,
    /// Bytes de las versiones guardadas (sin contar que el contenido repetido se guarda una vez).
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Version {
    pub id: i64,
    pub ruta: String,
    pub tamano: u64,
    /// Fecha de modificación del archivo cuando se guardó (ms).
    pub modificado: u64,
    /// Cuándo se guardó la versión (ms).
    pub guardado: u64,
}

#[derive(Debug, Default)]
pub struct Progreso {
    pub archivos: AtomicU64,
    pub guardados: AtomicU64,
}

#[derive(Debug)]
pub struct Versiones {
    bd: Mutex<Connection>,
    dir: PathBuf,
    temporal: AtomicU64,
}

fn ahora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn texto(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn ms(t: std::io::Result<SystemTime>) -> u64 {
    t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn absoluta(p: &Path) -> Resultado<()> {
    if !p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return Err(Error::RutaInvalida(p.display().to_string()));
    }
    Ok(())
}

/// Archivos y carpetas que no se versionan: repositorios, dependencias, compilaciones y temporales.
pub fn excluido(ruta: &Path) -> bool {
    let carpeta_excluida = ruta.components().any(|c| match c {
        Component::Normal(n) => {
            let n = n.to_string_lossy();
            matches!(n.as_ref(), ".git" | "node_modules" | "target" | "__pycache__" | ".venv" | "$RECYCLE.BIN")
                || n.starts_with(".hialo-")
                // Las bóvedas ya son cifradas y versionarlas solo duplicaría datos ilegibles.
                || n.to_lowercase().ends_with(".boveda")
        }
        _ => false,
    });
    let nombre = ruta.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    carpeta_excluida
        || nombre.starts_with("~$")
        || nombre.starts_with(".~lock")
        || [".tmp", ".crdownload", ".part", ".partial", ".swp", ".download"].iter().any(|e| nombre.ends_with(e))
}

impl Versiones {
    /// Abre (o crea) el almacén en `dir`.
    pub fn abrir(dir: &Path) -> Resultado<Self> {
        fs::create_dir_all(dir.join("objetos"))?;
        let c = Connection::open(dir.join("versiones.db"))?;
        c.execute_batch(ESQUEMA)?;
        Ok(Self { bd: Mutex::new(c), dir: dir.to_path_buf(), temporal: AtomicU64::new(0) })
    }

    fn objeto(&self, hash: &str) -> PathBuf {
        self.dir.join("objetos").join(hash.get(..2).unwrap_or("00")).join(hash)
    }

    /// El almacén nunca se versiona a sí mismo (si alguien versiona su carpeta personal).
    fn propio(&self, ruta: &Path) -> bool {
        ruta.starts_with(&self.dir)
    }

    // ------------------------------------------------------------------ carpetas

    pub fn activar(&self, carpeta: &Path, dias: u32, max_bytes: u64) -> Resultado<()> {
        absoluta(carpeta)?;
        if !carpeta.is_dir() {
            return Err(Error::RutaInvalida(carpeta.display().to_string()));
        }
        if self.propio(carpeta) {
            return Err(Error::Regla("No se puede versionar esa carpeta".into()));
        }
        let bd = self.bd.lock();
        bd.execute(
            "INSERT INTO carpetas (ruta, dias, max_bytes, creada) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(ruta) DO UPDATE SET dias = ?2, max_bytes = ?3",
            params![texto(carpeta), dias.clamp(1, 3650), max_bytes.max(1) as i64, ahora() as i64],
        )?;
        Ok(())
    }

    /// Deja de versionar `carpeta`. Con `borrar`, elimina también sus versiones guardadas.
    pub fn desactivar(&self, carpeta: &Path, borrar: bool) -> Resultado<()> {
        {
            let bd = self.bd.lock();
            bd.execute("DELETE FROM carpetas WHERE ruta = ?1", params![texto(carpeta)])?;
            if borrar {
                bd.execute("DELETE FROM versiones WHERE carpeta = ?1", params![texto(carpeta)])?;
            }
        }
        if borrar {
            self.borrar_huerfanos()?;
        }
        Ok(())
    }

    /// Borra todas las versiones guardadas de `rutas` (archivos o carpetas, con su contenido).
    /// Se usa al mover archivos a una bóveda: si no, el historial guardaría copias sin cifrar.
    pub fn olvidar(&self, rutas: &[PathBuf]) -> Resultado<u64> {
        let mut n = 0;
        {
            let bd = self.bd.lock();
            for r in rutas {
                let t = texto(r);
                let sep = std::path::MAIN_SEPARATOR;
                n += bd.execute(
                    "DELETE FROM versiones WHERE ruta = ?1 OR substr(ruta, 1, length(?2)) = ?2",
                    params![t, format!("{}{sep}", t.trim_end_matches(sep))],
                )? as u64;
            }
        }
        if n > 0 {
            self.borrar_huerfanos()?;
        }
        Ok(n)
    }

    pub fn carpetas(&self) -> Resultado<Vec<CarpetaVersionada>> {
        let bd = self.bd.lock();
        let mut q = bd.prepare(
            "SELECT c.ruta, c.dias, c.max_bytes, COUNT(v.id), COUNT(DISTINCT v.ruta), COALESCE(SUM(v.tamano), 0)
             FROM carpetas c LEFT JOIN versiones v ON v.carpeta = c.ruta GROUP BY c.ruta ORDER BY c.ruta",
        )?;
        let v = q
            .query_map([], |f| {
                Ok(CarpetaVersionada {
                    ruta: f.get(0)?,
                    dias: f.get(1)?,
                    max_bytes: f.get::<_, i64>(2)? as u64,
                    versiones: f.get::<_, i64>(3)? as u64,
                    archivos: f.get::<_, i64>(4)? as u64,
                    bytes: f.get::<_, i64>(5)? as u64,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Carpeta versionada que contiene `ruta` (la más profunda) y su tamaño máximo por archivo.
    pub fn carpeta_de(&self, ruta: &Path) -> Resultado<Option<(PathBuf, u64)>> {
        Ok(self
            .carpetas()?
            .into_iter()
            .map(|c| (PathBuf::from(c.ruta), c.max_bytes))
            .filter(|(c, _)| ruta.starts_with(c))
            .max_by_key(|(c, _)| c.components().count()))
    }

    // ------------------------------------------------------------------ guardar

    /// Guarda una versión de `ruta` si cambió desde la última. Devuelve si se guardó algo.
    pub fn guardar(&self, ruta: &Path) -> Resultado<bool> {
        absoluta(ruta)?;
        if excluido(ruta) || self.propio(ruta) {
            return Ok(false);
        }
        let Some((carpeta, max)) = self.carpeta_de(ruta)? else { return Ok(false) };
        let m = match fs::symlink_metadata(ruta) {
            Ok(m) if m.is_file() => m,
            _ => return Ok(false),
        };
        if m.len() > max {
            return Ok(false);
        }
        let modificado = ms(m.modified());
        // Mismo tamaño y fecha que la última versión: no hace falta ni leer el archivo.
        let ultima: Option<(String, i64, i64)> = self
            .bd
            .lock()
            .query_row(
                "SELECT hash, tamano, modificado FROM versiones WHERE ruta = ?1 ORDER BY guardado DESC, id DESC LIMIT 1",
                params![texto(ruta)],
                |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)),
            )
            .optional()?;
        if let Some((_, t, md)) = &ultima {
            if *t as u64 == m.len() && *md as u64 == modificado {
                return Ok(false);
            }
        }
        let (hash, tamano) = self.copiar_al_almacen(ruta)?;
        if ultima.as_ref().is_some_and(|(h, _, _)| *h == hash) {
            return Ok(false);
        }
        self.bd.lock().execute(
            "INSERT INTO versiones (ruta, carpeta, hash, tamano, modificado, guardado) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![texto(ruta), texto(&carpeta), hash, tamano as i64, modificado as i64, ahora() as i64],
        )?;
        Ok(true)
    }

    /// Copia el archivo al almacén calculando el hash en la misma lectura (lo guardado es
    /// exactamente lo que se hashea aunque el archivo cambie mientras tanto).
    fn copiar_al_almacen(&self, ruta: &Path) -> Resultado<(String, u64)> {
        let tmp = self.dir.join("objetos").join(format!(".tmp-{}-{}", std::process::id(), self.temporal.fetch_add(1, Ordering::Relaxed)));
        let r = (|| -> Resultado<(String, u64)> {
            let mut origen = File::open(ruta)?;
            let mut destino = File::create(&tmp)?;
            let mut h = blake3::Hasher::new();
            let mut buf = vec![0u8; 256 * 1024];
            let mut total = 0u64;
            loop {
                let n = origen.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
                destino.write_all(&buf[..n])?;
                total += n as u64;
            }
            destino.sync_all()?;
            Ok((h.finalize().to_hex().to_string(), total))
        })();
        let (hash, total) = match r {
            Ok(x) => x,
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                return Err(e);
            }
        };
        let final_ = self.objeto(&hash);
        if final_.exists() {
            let _ = fs::remove_file(&tmp);
        } else {
            if let Some(d) = final_.parent() {
                fs::create_dir_all(d)?;
            }
            fs::rename(&tmp, &final_)?;
        }
        Ok((hash, total))
    }

    /// Guarda la versión inicial de todos los archivos de `carpeta` (al activarla).
    pub fn instantanea(&self, carpeta: &Path, control: &Control, progreso: &Progreso) -> Resultado<()> {
        let mut pila = vec![carpeta.to_path_buf()];
        while let Some(d) = pila.pop() {
            let Ok(lectura) = fs::read_dir(&d) else { continue };
            for e in lectura.flatten() {
                control.punto()?;
                let p = e.path();
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_symlink() || excluido(&p) || self.propio(&p) {
                    continue;
                }
                if ft.is_dir() {
                    pila.push(p);
                } else if ft.is_file() {
                    progreso.archivos.fetch_add(1, Ordering::Relaxed);
                    match self.guardar(&p) {
                        Ok(true) => {
                            progreso.guardados.fetch_add(1, Ordering::Relaxed);
                        }
                        Ok(false) => {}
                        Err(e) => tracing::debug!(error = %e, "no se pudo versionar un archivo"),
                    }
                }
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------------ consultar

    fn filas(&self, sql: &str, p: impl rusqlite::Params) -> Resultado<Vec<Version>> {
        let bd = self.bd.lock();
        let mut q = bd.prepare(sql)?;
        let v = q
            .query_map(p, |f| {
                Ok(Version {
                    id: f.get(0)?,
                    ruta: f.get(1)?,
                    tamano: f.get::<_, i64>(2)? as u64,
                    modificado: f.get::<_, i64>(3)? as u64,
                    guardado: f.get::<_, i64>(4)? as u64,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Versiones de un archivo, de la más reciente a la más antigua.
    pub fn versiones_de(&self, ruta: &Path) -> Resultado<Vec<Version>> {
        self.filas(
            "SELECT id, ruta, tamano, modificado, guardado FROM versiones WHERE ruta = ?1 ORDER BY guardado DESC, id DESC",
            params![texto(ruta)],
        )
    }

    /// Última versión de cada archivo de `carpeta` (y subcarpetas) que ya no existe en el disco.
    pub fn eliminados(&self, carpeta: &Path) -> Resultado<Vec<Version>> {
        let prefijo = format!("{}{}", texto(carpeta).trim_end_matches(['/', '\\']), std::path::MAIN_SEPARATOR);
        let todas = self.filas(
            "SELECT id, ruta, tamano, modificado, MAX(guardado) FROM versiones WHERE substr(ruta, 1, ?2) = ?1 GROUP BY ruta ORDER BY 5 DESC",
            params![prefijo, prefijo.chars().count() as i64],
        )?;
        Ok(todas.into_iter().filter(|v| !Path::new(&v.ruta).exists()).collect())
    }

    fn una(&self, id: i64) -> Resultado<(Version, String)> {
        self.bd
            .lock()
            .query_row("SELECT id, ruta, tamano, modificado, guardado, hash FROM versiones WHERE id = ?1", params![id], |f| {
                Ok((
                    Version {
                        id: f.get(0)?,
                        ruta: f.get(1)?,
                        tamano: f.get::<_, i64>(2)? as u64,
                        modificado: f.get::<_, i64>(3)? as u64,
                        guardado: f.get::<_, i64>(4)? as u64,
                    },
                    f.get(5)?,
                ))
            })
            .optional()?
            .ok_or_else(|| Error::Regla("Esa versión ya no existe".into()))
    }

    /// Contenido de una versión (hasta `max` bytes), para la vista previa o el diff.
    pub fn leer(&self, id: i64, max: usize) -> Resultado<Vec<u8>> {
        let (_, hash) = self.una(id)?;
        let mut v = Vec::new();
        File::open(self.objeto(&hash))?.take(max as u64).read_to_end(&mut v)?;
        Ok(v)
    }

    /// Restaura una versión. Con `como_copia` crea «nombre (versión AAAA-MM-DD HH.MM).ext» al lado;
    /// si no, reemplaza el archivo después de guardar su contenido actual como versión.
    pub fn restaurar(&self, id: i64, como_copia: bool) -> Resultado<PathBuf> {
        let (v, hash) = self.una(id)?;
        let original = PathBuf::from(&v.ruta);
        absoluta(&original)?;
        let objeto = self.objeto(&hash);
        let destino = if como_copia || original.is_dir() {
            nombre_copia(&original, v.guardado)
        } else {
            if original.exists() {
                self.guardar(&original)?;
            }
            original.clone()
        };
        let dir = destino.parent().ok_or_else(|| Error::RutaInvalida(v.ruta.clone()))?;
        fs::create_dir_all(dir)?;
        let tmp = dir.join(format!(".hialo-restaurando-{}-{}", std::process::id(), self.temporal.fetch_add(1, Ordering::Relaxed)));
        if let Err(e) = fs::copy(&objeto, &tmp).and_then(|_| fs::rename(&tmp, &destino)) {
            let _ = fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(destino)
    }

    // ------------------------------------------------------------------ limpieza

    /// Borra las versiones más antiguas que los días de su carpeta (conservando siempre las tres
    /// más recientes de cada archivo) y el contenido que ya nadie usa. Devuelve cuántas borró.
    pub fn podar(&self) -> Resultado<u64> {
        let n = {
            let bd = self.bd.lock();
            bd.execute(
                "DELETE FROM versiones WHERE id IN (
                    SELECT v.id FROM versiones v JOIN carpetas c ON c.ruta = v.carpeta
                    WHERE v.guardado < ?1 - c.dias * 86400000
                      AND (SELECT COUNT(*) FROM versiones w WHERE w.ruta = v.ruta AND (w.guardado > v.guardado OR (w.guardado = v.guardado AND w.id > v.id))) >= ?2
                )",
                params![ahora() as i64, MINIMO_POR_ARCHIVO],
            )? as u64
        };
        self.borrar_huerfanos()?;
        Ok(n)
    }

    fn borrar_huerfanos(&self) -> Resultado<()> {
        let usados: std::collections::HashSet<String> = {
            let bd = self.bd.lock();
            let mut q = bd.prepare("SELECT DISTINCT hash FROM versiones")?;
            let v = q.query_map([], |f| f.get::<_, String>(0))?.collect::<Result<_, _>>()?;
            v
        };
        for d in fs::read_dir(self.dir.join("objetos"))?.flatten() {
            if !d.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            for o in fs::read_dir(d.path())?.flatten() {
                let n = o.file_name().to_string_lossy().into_owned();
                if !usados.contains(&n) {
                    let _ = fs::remove_file(o.path());
                }
            }
        }
        Ok(())
    }
}

/// «informe.txt» → «informe (versión 2026-12-13 18.05).txt».
fn nombre_copia(original: &Path, guardado: u64) -> PathBuf {
    let (y, mo, d, h, mi) = fecha(guardado);
    let base = original.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = original.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let dir = original.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut p = dir.join(format!("{base} (versión {y:04}-{mo:02}-{d:02} {h:02}.{mi:02}){ext}"));
    let mut i = 2;
    while p.exists() {
        p = dir.join(format!("{base} (versión {y:04}-{mo:02}-{d:02} {h:02}.{mi:02}) ({i}){ext}"));
        i += 1;
    }
    p
}

/// Fecha UTC (año, mes, día, hora, minuto) de milisegundos Unix (algoritmo de Hinnant).
fn fecha(ms: u64) -> (i64, u32, u32, u32, u32) {
    let s = (ms / 1000) as i64;
    let dias = s.div_euclid(86_400);
    let resto = s.rem_euclid(86_400);
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d, (resto / 3600) as u32, ((resto % 3600) / 60) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn escribir(p: &Path, t: &str) {
        fs::write(p, t).unwrap();
        // Fecha distinta para que no se tome por el mismo contenido sin leerlo.
        let f = File::options().write(true).open(p).unwrap();
        f.set_modified(SystemTime::now() + std::time::Duration::from_secs(t.len() as u64)).unwrap();
    }

    #[test]
    fn guarda_restaura_y_no_duplica() {
        let d = tempfile::tempdir().unwrap();
        let alm = Versiones::abrir(&d.path().join("almacen")).unwrap();
        let docs = d.path().join("docs");
        fs::create_dir(&docs).unwrap();
        let f = docs.join("nota.txt");
        escribir(&f, "uno");
        // Fuera de una carpeta versionada no se guarda nada.
        assert!(!alm.guardar(&f).unwrap());
        alm.activar(&docs, 30, MAX_PREDETERMINADO).unwrap();
        alm.instantanea(&docs, &Control::new(), &Progreso::default()).unwrap();
        assert_eq!(alm.versiones_de(&f).unwrap().len(), 1);
        assert!(!alm.guardar(&f).unwrap(), "sin cambios no hay versión nueva");

        escribir(&f, "dos!");
        assert!(alm.guardar(&f).unwrap());
        let v = alm.versiones_de(&f).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(alm.leer(v[1].id, 100).unwrap(), b"uno");

        // Restaurar en su sitio guarda antes lo actual.
        alm.restaurar(v[1].id, false).unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "uno");
        let v2 = alm.versiones_de(&f).unwrap();
        assert!(v2.iter().any(|x| alm.leer(x.id, 100).unwrap() == b"dos!"));

        // Como copia, al lado y sin tocar el original.
        let copia = alm.restaurar(v[0].id, true).unwrap();
        assert!(copia.file_name().unwrap().to_string_lossy().starts_with("nota (versión "));
        assert_eq!(fs::read_to_string(&copia).unwrap(), "dos!");
        assert_eq!(fs::read_to_string(&f).unwrap(), "uno");

        // El contenido repetido se guarda una sola vez.
        let objetos: usize =
            fs::read_dir(d.path().join("almacen/objetos")).unwrap().flatten().map(|x| fs::read_dir(x.path()).unwrap().count()).sum();
        assert_eq!(objetos, 2);
    }

    #[test]
    fn olvidar_borra_lo_movido_a_una_boveda() {
        let d = tempfile::tempdir().unwrap();
        let alm = Versiones::abrir(&d.path().join("almacen")).unwrap();
        let docs = d.path().join("docs");
        fs::create_dir_all(docs.join("sub")).unwrap();
        fs::create_dir_all(docs.join("Privado.boveda")).unwrap();
        escribir(&docs.join("sub").join("a.txt"), "secreto");
        escribir(&docs.join("subir.txt"), "otro");
        escribir(&docs.join("Privado.boveda").join("indice.bin"), "cifrado");
        alm.activar(&docs, 30, MAX_PREDETERMINADO).unwrap();
        alm.instantanea(&docs, &Control::new(), &Progreso::default()).unwrap();
        assert_eq!(alm.carpetas().unwrap()[0].archivos, 2, "las bóvedas no se versionan");
        assert_eq!(alm.olvidar(&[docs.join("sub")]).unwrap(), 1);
        let c = &alm.carpetas().unwrap()[0];
        assert_eq!(c.archivos, 1, "«subir.txt» no está dentro de «sub»");
        assert!(alm.versiones_de(&docs.join("sub").join("a.txt")).unwrap().is_empty());
    }

    #[test]
    fn eliminados_excluidos_y_poda() {
        let d = tempfile::tempdir().unwrap();
        let alm = Versiones::abrir(&d.path().join("almacen")).unwrap();
        let docs = d.path().join("docs");
        fs::create_dir_all(docs.join("node_modules")).unwrap();
        fs::write(docs.join("node_modules").join("x.js"), "x").unwrap();
        fs::write(docs.join("~$borrador.docx"), "x").unwrap();
        let f = docs.join("a.txt");
        escribir(&f, "a");
        alm.activar(&docs, 1, 10).unwrap();
        alm.instantanea(&docs, &Control::new(), &Progreso::default()).unwrap();
        let c = &alm.carpetas().unwrap()[0];
        assert_eq!((c.archivos, c.versiones), (1, 1), "solo a.txt; node_modules y ~$ se excluyen");
        // Demasiado grande para el máximo de la carpeta.
        escribir(&docs.join("grande.bin"), "más de diez bytes");
        assert!(!alm.guardar(&docs.join("grande.bin")).unwrap());

        fs::remove_file(&f).unwrap();
        let e = alm.eliminados(&docs).unwrap();
        assert_eq!(e.len(), 1);
        let r = alm.restaurar(e[0].id, false).unwrap();
        assert_eq!(fs::read_to_string(r).unwrap(), "a");

        // Con versiones antiguas, la poda respeta las tres más recientes por archivo.
        for i in 0..5 {
            escribir(&f, &"x".repeat(i + 2));
            alm.guardar(&f).unwrap();
        }
        alm.bd.lock().execute("UPDATE versiones SET guardado = guardado - 5 * 86400000", []).unwrap();
        let borradas = alm.podar().unwrap();
        assert_eq!(alm.versiones_de(&f).unwrap().len(), 3);
        assert!(borradas >= 3);
    }

    #[test]
    fn rutas_no_validas_y_nombre_de_copia() {
        let d = tempfile::tempdir().unwrap();
        let alm = Versiones::abrir(&d.path().join("almacen")).unwrap();
        assert!(alm.activar(Path::new("relativa"), 30, 1).is_err());
        assert!(alm.activar(&d.path().join("almacen"), 30, 1).is_err());
        assert_eq!(fecha(0), (1970, 1, 1, 0, 0));
        assert_eq!(fecha(1_765_650_300_000), (2025, 12, 13, 18, 25));
        let n = nombre_copia(Path::new("/x/informe.txt"), 1_765_650_300_000);
        assert_eq!(n, Path::new("/x/informe (versión 2025-12-13 18.25).txt"));
    }
}
