//! Operaciones sobre archivos: copiar, mover, renombrar, crear carpetas y leer texto.
//!
//! Las operaciones largas reciben un [`Control`] (pausa/cancelación) y un aviso de [`Avance`], y anotan
//! en `hechos` cada par origen → destino terminado, para que el historial pueda deshacerlas aunque se
//! cancelen a mitad. Eliminar no está aquí: siempre va a la papelera, que implementa `hialo-platform`.

use crate::control::Control;
use crate::{Error, Resultado};
use serde::Serialize;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Origen y destino de un elemento copiado o movido.
pub type Par = (PathBuf, PathBuf);

/// Progreso de una operación larga.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Avance {
    /// Bytes procesados.
    pub hechos: u64,
    /// Bytes totales (calculados antes de empezar).
    pub total: u64,
    /// Elemento en curso.
    pub actual: String,
}

/// Función que recibe el avance. Se llama como mucho una vez por bloque copiado.
pub type Aviso<'a> = &'a (dyn Fn(&Avance) + Sync);

/// Tamaño de bloque al copiar archivos grandes: permite pausar y cancelar a mitad de archivo.
const BLOQUE: usize = 1 << 20;
/// Por debajo de este tamaño se usa la copia del sistema (más rápida y conserva atributos).
const COPIA_DIRECTA: u64 = 4 << 20;

/// Comprueba que `nombre` sea un único componente válido en Windows (y por tanto en otros sistemas).
/// Evita *path traversal* (`..`, separadores) y nombres que Windows no admite.
pub fn validar_nombre(nombre: &str) -> Resultado<()> {
    const PROHIBIDOS: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    const RESERVADOS: [&str; 22] = [
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4",
        "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    let base = nombre.split('.').next().unwrap_or_default().to_lowercase();
    let invalido = nombre.trim().is_empty()
        || nombre == "."
        || nombre == ".."
        || nombre.ends_with(['.', ' '])
        || nombre.chars().any(|c| c.is_control() || PROHIBIDOS.contains(&c))
        || RESERVADOS.contains(&base.as_str())
        || nombre.len() > 255;
    if invalido {
        Err(Error::NombreInvalido)
    } else {
        Ok(())
    }
}

/// Devuelve un destino que no exista: "nombre (copia)", "nombre (copia 2)", ...
fn destino_libre(dir: &Path, nombre: &std::ffi::OsStr) -> PathBuf {
    let directo = dir.join(nombre);
    if !directo.exists() {
        return directo;
    }
    let p = Path::new(nombre);
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut n = 1;
    loop {
        let sufijo = if n == 1 { " (copia)".to_string() } else { format!(" (copia {n})") };
        let c = dir.join(format!("{stem}{sufijo}{ext}"));
        if !c.exists() {
            return c;
        }
        n += 1;
    }
}

/// Bytes totales de las rutas (recursivo, sin seguir enlaces).
pub fn tamano_total(rutas: &[PathBuf]) -> u64 {
    fn medir(p: &Path) -> u64 {
        let Ok(m) = fs::symlink_metadata(p) else { return 0 };
        if m.is_dir() {
            fs::read_dir(p).map(|l| l.flatten().map(|e| medir(&e.path())).sum()).unwrap_or(0)
        } else {
            m.len()
        }
    }
    rutas.iter().map(|r| medir(r)).sum()
}

struct Copia<'a> {
    control: &'a Control,
    aviso: Aviso<'a>,
    avance: Avance,
}

impl Copia<'_> {
    fn recursiva(&mut self, origen: &Path, destino: &Path) -> Resultado<()> {
        self.control.punto()?;
        let meta = fs::symlink_metadata(origen)?;
        if meta.is_dir() {
            fs::create_dir_all(destino)?;
            for e in fs::read_dir(origen)? {
                let e = e?;
                self.recursiva(&e.path(), &destino.join(e.file_name()))?;
            }
            Ok(())
        } else {
            self.avance.actual = origen.to_string_lossy().into_owned();
            let r = self.archivo(origen, destino, &meta);
            if r.is_err() {
                // No dejar un archivo a medias.
                let _ = fs::remove_file(destino);
            }
            r
        }
    }

    fn archivo(&mut self, origen: &Path, destino: &Path, meta: &fs::Metadata) -> Resultado<()> {
        if meta.len() < COPIA_DIRECTA {
            fs::copy(origen, destino)?;
            self.avance.hechos += meta.len();
            (self.aviso)(&self.avance);
            return Ok(());
        }
        let mut src = fs::File::open(origen)?;
        let mut dst = fs::File::create(destino)?;
        let mut buf = vec![0u8; BLOQUE];
        loop {
            self.control.punto()?;
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            dst.write_all(&buf[..n])?;
            self.avance.hechos += n as u64;
            (self.aviso)(&self.avance);
        }
        dst.flush()?;
        if let Ok(t) = meta.modified() {
            let _ = dst.set_modified(t);
        }
        let _ = fs::set_permissions(destino, meta.permissions());
        Ok(())
    }
}

fn comprobar_destino(o: &Path, dir: &Path, verbo: &'static str) -> Resultado<()> {
    if o.is_dir() && dir.starts_with(o) {
        return Err(Error::DentroDeSiMisma(verbo));
    }
    Ok(())
}

fn nombre_de(o: &Path) -> Resultado<&std::ffi::OsStr> {
    o.file_name().ok_or_else(|| Error::RutaInvalida(o.display().to_string()))
}

/// Copia `origenes` dentro de `destino` sin sobrescribir (añade « (copia N)» si hace falta).
pub fn copiar(origenes: &[PathBuf], destino: &Path, control: &Control, aviso: Aviso, hechos: &mut Vec<Par>) -> Resultado<()> {
    let mut c = Copia { control, aviso, avance: Avance { total: tamano_total(origenes), ..Default::default() } };
    for o in origenes {
        comprobar_destino(o, destino, "copiar")?;
        let dest = destino_libre(destino, nombre_de(o)?);
        // Se anota antes de copiar: si se cancela a mitad, deshacer también retira lo copiado.
        hechos.push((o.clone(), dest.clone()));
        c.recursiva(o, &dest)?;
    }
    Ok(())
}

/// Mueve `origenes` dentro de `destino`. En la misma unidad es instantáneo; entre unidades copia y
/// solo borra el original cuando la copia terminó bien.
pub fn mover(origenes: &[PathBuf], destino: &Path, control: &Control, aviso: Aviso, hechos: &mut Vec<Par>) -> Resultado<()> {
    let mut c = Copia { control, aviso, avance: Avance::default() };
    for o in origenes {
        comprobar_destino(o, destino, "mover")?;
        if o.parent() == Some(destino) {
            continue; // ya está en el destino
        }
        let dest = destino_libre(destino, nombre_de(o)?);
        mover_con(&mut c, o, &dest)?;
        hechos.push((o.clone(), dest));
    }
    Ok(())
}

fn mover_con(c: &mut Copia, o: &Path, dest: &Path) -> Resultado<()> {
    c.control.punto()?;
    if fs::rename(o, dest).is_ok() {
        return Ok(());
    }
    c.avance.total += tamano_total(&[o.to_path_buf()]);
    if let Err(e) = c.recursiva(o, dest) {
        // Copia incompleta en la otra unidad: se retira y el original queda intacto.
        let _ = if dest.is_dir() { fs::remove_dir_all(dest) } else { fs::remove_file(dest) };
        return Err(e);
    }
    if o.is_dir() {
        fs::remove_dir_all(o)?
    } else {
        fs::remove_file(o)?
    }
    Ok(())
}

/// Mueve `de` exactamente a `a` (falla si `a` ya existe). Lo usa el historial para deshacer y rehacer.
pub fn mover_exacto(de: &Path, a: &Path) -> Resultado<()> {
    if a.exists() {
        return Err(Error::YaExiste);
    }
    if let Some(p) = a.parent() {
        fs::create_dir_all(p)?;
    }
    let ctl = Control::new();
    mover_con(&mut Copia { control: &ctl, aviso: &|_| {}, avance: Avance::default() }, de, a)
}

/// Copia `de` exactamente a `a` (falla si `a` ya existe).
pub fn copiar_exacto(de: &Path, a: &Path, control: &Control, aviso: Aviso) -> Resultado<()> {
    if a.exists() {
        return Err(Error::YaExiste);
    }
    let mut c = Copia { control, aviso, avance: Avance { total: tamano_total(&[de.to_path_buf()]), ..Default::default() } };
    c.recursiva(de, a)
}

pub fn renombrar(ruta: &str, nuevo: &str) -> Resultado<String> {
    validar_nombre(nuevo)?;
    let p = Path::new(ruta);
    let dest = p.parent().ok_or_else(|| Error::RutaInvalida(ruta.to_string()))?.join(nuevo);
    if dest.exists() {
        return Err(Error::YaExiste);
    }
    fs::rename(p, &dest)?;
    Ok(dest.to_string_lossy().into_owned())
}

pub fn crear_carpeta(dir: &str, nombre: &str) -> Resultado<String> {
    validar_nombre(nombre)?;
    let dest = Path::new(dir).join(nombre);
    fs::create_dir(&dest)?;
    Ok(dest.to_string_lossy().into_owned())
}

/// Lee el inicio de un archivo de texto para la vista previa (máx. `max` bytes).
pub fn leer_texto(ruta: &str, max: usize) -> Resultado<String> {
    let mut buf = Vec::with_capacity(max.min(64 * 1024));
    fs::File::open(ruta)?.take(max as u64).read_to_end(&mut buf)?;
    if buf.iter().take(4096).any(|&b| b == 0) {
        return Err(Error::Binario);
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cp(o: &[PathBuf], d: &Path) -> Resultado<Vec<Par>> {
        let mut h = Vec::new();
        copiar(o, d, &Control::new(), &|_| {}, &mut h).map(|_| h)
    }

    fn mv(o: &[PathBuf], d: &Path) -> Resultado<Vec<Par>> {
        let mut h = Vec::new();
        mover(o, d, &Control::new(), &|_| {}, &mut h).map(|_| h)
    }

    fn tmp(nombre: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("expl_{nombre}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn copia_sin_sobrescribir() {
        let d = tmp("copia");
        fs::write(d.join("a.txt"), "x").unwrap();
        let h = cp(&[d.join("a.txt")], &d).unwrap();
        assert_eq!(h, vec![(d.join("a.txt"), d.join("a (copia).txt"))]);
        assert!(d.join("a (copia).txt").exists());
    }

    #[test]
    fn rechaza_nombres_peligrosos() {
        for n in ["", " ", ".", "..", "a/b", "a\\b", "..\\x", "con", "NUL.txt", "a:b", "x.", "tab\t"] {
            assert!(validar_nombre(n).is_err(), "debería rechazar {n:?}");
        }
        for n in ["hola.txt", ".gitignore", "año 2026", "con-texto.md"] {
            assert!(validar_nombre(n).is_ok(), "debería aceptar {n:?}");
        }
    }

    #[test]
    fn renombra() {
        let d = tmp("ren");
        fs::write(d.join("hola.txt"), "x").unwrap();
        renombrar(d.join("hola.txt").to_str().unwrap(), "mundo.txt").unwrap();
        assert!(d.join("mundo.txt").exists() && !d.join("hola.txt").exists());
    }

    #[test]
    fn mueve_y_no_entra_en_si_misma() {
        let d = tmp("mover");
        fs::create_dir(d.join("c")).unwrap();
        fs::write(d.join("f"), "x").unwrap();
        mv(&[d.join("f")], &d.join("c")).unwrap();
        assert!(d.join("c/f").exists());
        assert!(mv(&[d.join("c")], &d.join("c")).is_err());
        // Mover a la misma carpeta no debe duplicar nada.
        assert!(mv(&[d.join("c/f")], &d.join("c")).unwrap().is_empty());
        assert_eq!(fs::read_dir(d.join("c")).unwrap().count(), 1);
    }

    #[test]
    fn copia_grande_con_progreso_y_cancelacion() {
        let d = tmp("grande");
        let datos: Vec<u8> = (0..(COPIA_DIRECTA as usize + 3 * BLOQUE + 17)).map(|i| (i % 251) as u8).collect();
        fs::write(d.join("g.bin"), &datos).unwrap();
        fs::create_dir(d.join("dest")).unwrap();
        let ultimo = parking_lot::Mutex::new(Avance::default());
        let mut h = Vec::new();
        copiar(&[d.join("g.bin")], &d.join("dest"), &Control::new(), &|a| *ultimo.lock() = a.clone(), &mut h).unwrap();
        assert_eq!(fs::read(d.join("dest/g.bin")).unwrap(), datos);
        let a = ultimo.lock().clone();
        assert_eq!((a.hechos, a.total), (datos.len() as u64, datos.len() as u64));

        // Cancelada antes de empezar: no deja archivo a medias.
        let ctl = Control::new();
        ctl.cancelar();
        let mut h = Vec::new();
        let r = copiar(&[d.join("g.bin")], &d.join("dest"), &ctl, &|_| {}, &mut h);
        assert!(matches!(r, Err(Error::Cancelado)));
        assert!(!d.join("dest/g (copia).bin").exists());
    }

    #[test]
    fn lee_texto_y_rechaza_binario() {
        let d = tmp("texto");
        fs::write(d.join("t.txt"), "hola mundo").unwrap();
        fs::write(d.join("b.bin"), [0u8, 1, 2]).unwrap();
        assert_eq!(leer_texto(d.join("t.txt").to_str().unwrap(), 4).unwrap(), "hola");
        assert!(leer_texto(d.join("b.bin").to_str().unwrap(), 10).is_err());
    }
}
