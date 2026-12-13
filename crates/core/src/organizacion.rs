//! Etiquetas, colecciones virtuales, espacios de trabajo y reglas, guardados en una base SQLite local.
//!
//! Un archivo puede tener varias etiquetas y estar en varias colecciones sin duplicarse: solo se guarda
//! su ruta y su identificador estable (`file-id`: volumen + índice NTFS en Windows, dispositivo + inodo
//! en Unix). Cuando Hialo mueve o renombra algo se actualiza la ruta al momento ([`Organizacion::mover`]);
//! si lo movió otro programa, [`Organizacion::reubicar`] lo vuelve a encontrar por su identificador.

use crate::{Error, Resultado};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf, MAIN_SEPARATOR_STR};

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::BaseDatos(e.to_string())
    }
}

/// Etiqueta (se muestra junto al archivo) o colección (carpeta virtual en el lateral).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Clase {
    Etiqueta,
    Coleccion,
}

impl Clase {
    fn texto(self) -> &'static str {
        match self {
            Clase::Etiqueta => "etiqueta",
            Clase::Coleccion => "coleccion",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Marca {
    pub id: i64,
    pub nombre: String,
    pub color: String,
    pub clase: Clase,
    /// Número de elementos.
    pub cuenta: u64,
}

/// Identificador del archivo que no cambia al moverlo dentro del mismo volumen.
pub fn id_estable(ruta: &Path) -> Option<String> {
    file_id::get_file_id(ruta).ok().map(|id| format!("{id:?}"))
}

#[derive(Debug)]
pub struct Organizacion {
    bd: Mutex<Connection>,
}

const ESQUEMA: &str = "
PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;
CREATE TABLE IF NOT EXISTS elementos (
    id INTEGER PRIMARY KEY, ruta TEXT NOT NULL UNIQUE, carpeta TEXT NOT NULL, id_archivo TEXT);
CREATE INDEX IF NOT EXISTS elementos_carpeta ON elementos(carpeta);
CREATE INDEX IF NOT EXISTS elementos_id_archivo ON elementos(id_archivo);
CREATE TABLE IF NOT EXISTS marcas (
    id INTEGER PRIMARY KEY, nombre TEXT NOT NULL, color TEXT NOT NULL, clase TEXT NOT NULL,
    UNIQUE(nombre, clase));
CREATE TABLE IF NOT EXISTS marcado (
    elemento INTEGER NOT NULL REFERENCES elementos(id) ON DELETE CASCADE,
    marca INTEGER NOT NULL REFERENCES marcas(id) ON DELETE CASCADE,
    PRIMARY KEY (elemento, marca));
CREATE TABLE IF NOT EXISTS espacios (nombre TEXT PRIMARY KEY, datos TEXT NOT NULL, actualizado INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS reglas (id TEXT PRIMARY KEY, datos TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS sincronizaciones (id TEXT PRIMARY KEY, datos TEXT NOT NULL);
";

fn texto(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn carpeta_de(p: &Path) -> String {
    p.parent().map(texto).unwrap_or_default()
}

fn validar_nombre_marca(nombre: &str) -> Resultado<String> {
    let n = nombre.trim();
    if n.is_empty() || n.chars().count() > 60 {
        return Err(Error::NombreInvalido);
    }
    Ok(n.to_string())
}

/// Solo colores `#rgb` o `#rrggbb`: el valor acaba en el CSS de la interfaz.
fn validar_color(color: &str) -> Resultado<String> {
    let c = color.trim();
    let ok = c.starts_with('#') && matches!(c.len(), 4 | 7) && c[1..].chars().all(|x| x.is_ascii_hexdigit());
    if ok {
        Ok(c.to_ascii_lowercase())
    } else {
        Err(Error::Config(format!("color no válido: {color}")))
    }
}

impl Organizacion {
    pub fn abrir(ruta: &Path) -> Resultado<Self> {
        if let Some(d) = ruta.parent() {
            std::fs::create_dir_all(d)?;
        }
        let c = Connection::open(ruta)?;
        c.execute_batch(ESQUEMA)?;
        Ok(Self { bd: Mutex::new(c) })
    }

    /// Base en memoria (pruebas).
    pub fn en_memoria() -> Resultado<Self> {
        let c = Connection::open_in_memory()?;
        c.execute_batch(ESQUEMA)?;
        Ok(Self { bd: Mutex::new(c) })
    }

    // ------------------------------------------------------------------ marcas

    pub fn crear_marca(&self, nombre: &str, color: &str, clase: Clase) -> Resultado<i64> {
        let (n, c) = (validar_nombre_marca(nombre)?, validar_color(color)?);
        let bd = self.bd.lock();
        bd.execute("INSERT INTO marcas (nombre, color, clase) VALUES (?1, ?2, ?3)", params![n, c, clase.texto()]).map_err(|e| {
            if e.to_string().contains("UNIQUE") {
                Error::YaExiste
            } else {
                e.into()
            }
        })?;
        Ok(bd.last_insert_rowid())
    }

    pub fn editar_marca(&self, id: i64, nombre: &str, color: &str) -> Resultado<()> {
        let (n, c) = (validar_nombre_marca(nombre)?, validar_color(color)?);
        self.bd.lock().execute("UPDATE marcas SET nombre = ?1, color = ?2 WHERE id = ?3", params![n, c, id]).map_err(|e| {
            if e.to_string().contains("UNIQUE") {
                Error::YaExiste
            } else {
                e.into()
            }
        })?;
        Ok(())
    }

    /// Borra la etiqueta o colección; los archivos no se tocan.
    pub fn borrar_marca(&self, id: i64) -> Resultado<()> {
        let bd = self.bd.lock();
        bd.execute("DELETE FROM marcas WHERE id = ?1", [id])?;
        bd.execute("DELETE FROM elementos WHERE id NOT IN (SELECT elemento FROM marcado)", [])?;
        Ok(())
    }

    pub fn marcas(&self) -> Resultado<Vec<Marca>> {
        let bd = self.bd.lock();
        let mut q = bd.prepare(
            "SELECT m.id, m.nombre, m.color, m.clase, COUNT(x.elemento) FROM marcas m
             LEFT JOIN marcado x ON x.marca = m.id GROUP BY m.id ORDER BY m.clase, m.nombre COLLATE NOCASE",
        )?;
        let v = q
            .query_map([], |f| {
                let clase: String = f.get(3)?;
                Ok(Marca {
                    id: f.get(0)?,
                    nombre: f.get(1)?,
                    color: f.get(2)?,
                    clase: if clase == "coleccion" { Clase::Coleccion } else { Clase::Etiqueta },
                    cuenta: f.get::<_, i64>(4)? as u64,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Pone (`poner = true`) o quita la marca a cada ruta.
    pub fn marcar(&self, rutas: &[PathBuf], marca: i64, poner: bool) -> Resultado<()> {
        let mut bd = self.bd.lock();
        let t = bd.transaction()?;
        for r in rutas {
            let rt = texto(r);
            if poner {
                t.execute(
                    "INSERT INTO elementos (ruta, carpeta, id_archivo) VALUES (?1, ?2, ?3)
                     ON CONFLICT(ruta) DO UPDATE SET id_archivo = COALESCE(excluded.id_archivo, id_archivo)",
                    params![rt, carpeta_de(r), id_estable(r)],
                )?;
                t.execute(
                    "INSERT OR IGNORE INTO marcado (elemento, marca) SELECT id, ?2 FROM elementos WHERE ruta = ?1",
                    params![rt, marca],
                )?;
            } else {
                t.execute(
                    "DELETE FROM marcado WHERE marca = ?2 AND elemento = (SELECT id FROM elementos WHERE ruta = ?1)",
                    params![rt, marca],
                )?;
            }
        }
        t.execute("DELETE FROM elementos WHERE id NOT IN (SELECT elemento FROM marcado)", [])?;
        t.commit()?;
        Ok(())
    }

    /// Rutas con la marca (contenido de una colección o etiqueta).
    pub fn rutas_de(&self, marca: i64) -> Resultado<Vec<String>> {
        let bd = self.bd.lock();
        let mut q = bd.prepare("SELECT e.ruta FROM elementos e JOIN marcado x ON x.elemento = e.id WHERE x.marca = ?1 ORDER BY e.ruta")?;
        let v = q.query_map([marca], |f| f.get(0))?.collect::<Result<Vec<String>, _>>()?;
        Ok(v)
    }

    /// Marcas de los elementos que están directamente en `carpeta` (para pintar la lista).
    pub fn marcas_en(&self, carpeta: &Path) -> Resultado<HashMap<String, Vec<i64>>> {
        self.marcas_donde("e.carpeta = ?1", &[texto(carpeta)])
    }

    /// Marcas de rutas concretas (resultados de búsqueda o colecciones).
    pub fn marcas_de(&self, rutas: &[String]) -> Resultado<HashMap<String, Vec<i64>>> {
        let mut m = HashMap::new();
        for trozo in rutas.chunks(500) {
            let marcas = vec!["?"; trozo.len()].join(",");
            m.extend(self.marcas_donde(&format!("e.ruta IN ({marcas})"), trozo)?);
        }
        Ok(m)
    }

    fn marcas_donde(&self, cond: &str, args: &[String]) -> Resultado<HashMap<String, Vec<i64>>> {
        let bd = self.bd.lock();
        let mut q = bd.prepare(&format!("SELECT e.ruta, x.marca FROM elementos e JOIN marcado x ON x.elemento = e.id WHERE {cond}"))?;
        let mut m: HashMap<String, Vec<i64>> = HashMap::new();
        let filas = q.query_map(rusqlite::params_from_iter(args), |f| Ok((f.get::<_, String>(0)?, f.get::<_, i64>(1)?)))?;
        for f in filas {
            let (r, id) = f?;
            m.entry(r).or_default().push(id);
        }
        Ok(m)
    }

    // ------------------------------------------------------------- movimientos

    /// Actualiza las rutas tras mover o renombrar `de` → `a` (también todo lo que hubiera dentro).
    pub fn mover(&self, pares: &[(PathBuf, PathBuf)]) -> Resultado<()> {
        let mut bd = self.bd.lock();
        let t = bd.transaction()?;
        for (de, a) in pares {
            let (d, n) = (texto(de), texto(a));
            t.execute("UPDATE elementos SET ruta = ?2, carpeta = ?3 WHERE ruta = ?1", params![d, n, carpeta_de(a)])?;
            // Descendientes: se sustituye el prefijo «de/» por «a/».
            let (pd, pn) = (format!("{d}{MAIN_SEPARATOR_STR}"), format!("{n}{MAIN_SEPARATOR_STR}"));
            let mut q = t.prepare("SELECT id, ruta FROM elementos WHERE substr(ruta, 1, ?2) = ?1")?;
            let hijos = q
                .query_map(params![pd, pd.chars().count() as i64], |f| Ok((f.get::<_, i64>(0)?, f.get::<_, String>(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            drop(q);
            for (id, r) in hijos {
                if let Some(resto) = r.strip_prefix(&pd) {
                    let nueva = PathBuf::from(format!("{pn}{resto}"));
                    t.execute(
                        "UPDATE elementos SET ruta = ?2, carpeta = ?3 WHERE id = ?1",
                        params![id, texto(&nueva), carpeta_de(&nueva)],
                    )?;
                }
            }
        }
        t.commit()?;
        Ok(())
    }

    /// Elementos marcados cuya ruta ya no existe: (ruta, id estable).
    pub fn perdidos(&self) -> Resultado<Vec<(String, Option<String>)>> {
        let bd = self.bd.lock();
        let mut q = bd.prepare("SELECT ruta, id_archivo FROM elementos")?;
        let v = q.query_map([], |f| Ok((f.get::<_, String>(0)?, f.get::<_, Option<String>>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
        Ok(v.into_iter().filter(|(r, _)| !Path::new(r).exists()).collect())
    }

    /// Busca entre `candidatas` la que tiene el mismo identificador estable que la ruta perdida y, si
    /// la encuentra, actualiza la ruta. Devuelve la ruta nueva.
    pub fn reubicar(&self, perdida: &str, id: &str, candidatas: &[PathBuf]) -> Resultado<Option<PathBuf>> {
        let Some(nueva) = candidatas.iter().find(|c| id_estable(c).as_deref() == Some(id)) else { return Ok(None) };
        self.mover(&[(PathBuf::from(perdida), nueva.clone())])?;
        Ok(Some(nueva.clone()))
    }

    // ---------------------------------------------------- espacios y reglas (JSON)

    pub fn guardar_espacio(&self, nombre: &str, datos: &str) -> Resultado<()> {
        let n = validar_nombre_marca(nombre)?;
        let ahora = crate::modelo::ms(Ok(std::time::SystemTime::now()));
        self.bd.lock().execute(
            "INSERT INTO espacios (nombre, datos, actualizado) VALUES (?1, ?2, ?3)
             ON CONFLICT(nombre) DO UPDATE SET datos = excluded.datos, actualizado = excluded.actualizado",
            params![n, datos, ahora as i64],
        )?;
        Ok(())
    }

    /// (nombre, datos, actualizado), los más recientes primero.
    pub fn espacios(&self) -> Resultado<Vec<(String, String, u64)>> {
        let bd = self.bd.lock();
        let mut q = bd.prepare("SELECT nombre, datos, actualizado FROM espacios ORDER BY actualizado DESC")?;
        let v = q.query_map([], |f| Ok((f.get(0)?, f.get(1)?, f.get::<_, i64>(2)? as u64)))?.collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    pub fn borrar_espacio(&self, nombre: &str) -> Resultado<()> {
        self.bd.lock().execute("DELETE FROM espacios WHERE nombre = ?1", [nombre])?;
        Ok(())
    }

    pub fn guardar_regla(&self, id: &str, datos: &str) -> Resultado<()> {
        self.bd.lock().execute(
            "INSERT INTO reglas (id, datos) VALUES (?1, ?2) ON CONFLICT(id) DO UPDATE SET datos = excluded.datos",
            params![id, datos],
        )?;
        Ok(())
    }

    pub fn reglas(&self) -> Resultado<Vec<String>> {
        let bd = self.bd.lock();
        let mut q = bd.prepare("SELECT datos FROM reglas ORDER BY rowid")?;
        let v = q.query_map([], |f| f.get(0))?.collect::<Result<Vec<String>, _>>()?;
        Ok(v)
    }

    pub fn guardar_sincronizacion(&self, id: &str, datos: &str) -> Resultado<()> {
        self.bd.lock().execute(
            "INSERT INTO sincronizaciones (id, datos) VALUES (?1, ?2) ON CONFLICT(id) DO UPDATE SET datos = excluded.datos",
            params![id, datos],
        )?;
        Ok(())
    }

    pub fn sincronizaciones(&self) -> Resultado<Vec<String>> {
        let bd = self.bd.lock();
        let mut q = bd.prepare("SELECT datos FROM sincronizaciones ORDER BY rowid")?;
        let v = q.query_map([], |f| f.get(0))?.collect::<Result<Vec<String>, _>>()?;
        Ok(v)
    }

    pub fn borrar_sincronizacion(&self, id: &str) -> Resultado<()> {
        self.bd.lock().execute("DELETE FROM sincronizaciones WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn borrar_regla(&self, id: &str) -> Resultado<()> {
        self.bd.lock().execute("DELETE FROM reglas WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Para pruebas y diagnóstico: id estable guardado de una ruta.
    pub fn id_guardado(&self, ruta: &Path) -> Resultado<Option<String>> {
        let bd = self.bd.lock();
        Ok(bd.query_row("SELECT id_archivo FROM elementos WHERE ruta = ?1", [texto(ruta)], |f| f.get(0)).optional()?.flatten())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn marcar_listar_y_quitar() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a.txt"), d.path().join("b.txt"));
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        let o = Organizacion::en_memoria().unwrap();
        let rojo = o.crear_marca("Urgente", "#e5484d", Clase::Etiqueta).unwrap();
        let col = o.crear_marca("Proyecto X", "#3e63dd", Clase::Coleccion).unwrap();
        assert!(matches!(o.crear_marca("Urgente", "#000", Clase::Etiqueta), Err(Error::YaExiste)));
        assert!(o.crear_marca("Malo", "red; background:url(x)", Clase::Etiqueta).is_err());

        o.marcar(&[a.clone(), b.clone()], rojo, true).unwrap();
        o.marcar(std::slice::from_ref(&a), col, true).unwrap();
        // El mismo archivo en una etiqueta y una colección, sin duplicarse.
        let m = o.marcas_en(d.path()).unwrap();
        assert_eq!(m[&texto(&a)].len(), 2);
        assert_eq!(o.rutas_de(col).unwrap(), [texto(&a)]);
        assert!(o.id_guardado(&a).unwrap().is_some());
        let cuentas: Vec<_> = o.marcas().unwrap().iter().map(|m| (m.nombre.clone(), m.cuenta)).collect();
        assert_eq!(cuentas, [("Proyecto X".to_string(), 1), ("Urgente".to_string(), 2)]);

        o.marcar(std::slice::from_ref(&b), rojo, false).unwrap();
        assert!(!o.marcas_de(&[texto(&b)]).unwrap().contains_key(&texto(&b)));
        o.borrar_marca(rojo).unwrap();
        assert_eq!(o.marcas().unwrap().len(), 1);
    }

    #[test]
    fn sigue_a_los_archivos_movidos() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("docs/sub")).unwrap();
        let f = d.path().join("docs").join("sub").join("x.txt");
        fs::write(&f, "x").unwrap();
        let o = Organizacion::en_memoria().unwrap();
        let e = o.crear_marca("Importante", "#fa0", Clase::Etiqueta).unwrap();
        o.marcar(std::slice::from_ref(&f), e, true).unwrap();

        // Hialo mueve la carpeta que lo contiene: se actualiza al momento.
        let nueva = d.path().join("archivo");
        fs::rename(d.path().join("docs"), &nueva).unwrap();
        o.mover(&[(d.path().join("docs"), nueva.clone())]).unwrap();
        let ruta = nueva.join("sub").join("x.txt");
        assert_eq!(o.rutas_de(e).unwrap(), [texto(&ruta)]);
        assert_eq!(o.marcas_en(&nueva.join("sub")).unwrap().len(), 1);

        // Otro programa lo mueve: se reubica por su identificador estable.
        let otra = d.path().join("renombrado.txt");
        fs::rename(&ruta, &otra).unwrap();
        let perdidos = o.perdidos().unwrap();
        assert_eq!(perdidos.len(), 1);
        let (r, id) = &perdidos[0];
        let id = id.as_deref().unwrap();
        let señuelo = d.path().join("otro.txt");
        fs::write(&señuelo, "x").unwrap();
        assert_eq!(o.reubicar(r, id, &[señuelo, otra.clone()]).unwrap(), Some(otra.clone()));
        assert_eq!(o.rutas_de(e).unwrap(), [texto(&otra)]);
        assert!(o.perdidos().unwrap().is_empty());
    }

    #[test]
    fn espacios_y_reglas() {
        let o = Organizacion::en_memoria().unwrap();
        o.guardar_espacio("Trabajo", "{\"a\":1}").unwrap();
        o.guardar_espacio("Trabajo", "{\"a\":2}").unwrap();
        assert_eq!(o.espacios().unwrap()[0].1, "{\"a\":2}");
        o.borrar_espacio("Trabajo").unwrap();
        assert!(o.espacios().unwrap().is_empty());
        o.guardar_regla("r1", "{}").unwrap();
        assert_eq!(o.reglas().unwrap().len(), 1);
        o.borrar_regla("r1").unwrap();
        assert!(o.reglas().unwrap().is_empty());
    }
}
