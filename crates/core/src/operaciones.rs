//! Operaciones sobre archivos: copiar, mover, renombrar, crear carpetas y leer texto.
//!
//! Eliminar no está aquí: siempre se envía a la papelera del sistema, que es cosa de `hialo-platform`.

use crate::{Error, Resultado};
use std::fs;
use std::path::{Path, PathBuf};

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

fn copiar_recursivo(origen: &Path, destino: &Path) -> Resultado<()> {
    if origen.is_dir() {
        fs::create_dir_all(destino)?;
        for e in fs::read_dir(origen)? {
            let e = e?;
            copiar_recursivo(&e.path(), &destino.join(e.file_name()))?;
        }
    } else {
        fs::copy(origen, destino)?;
    }
    Ok(())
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

pub fn copiar(origenes: &[String], destino: &str) -> Resultado<()> {
    let dir = Path::new(destino);
    for o in origenes {
        let o = Path::new(o);
        let nombre = o.file_name().ok_or_else(|| Error::RutaInvalida(o.display().to_string()))?;
        if o.is_dir() && dir.starts_with(o) {
            return Err(Error::DentroDeSiMisma("copiar"));
        }
        copiar_recursivo(o, &destino_libre(dir, nombre))?;
    }
    Ok(())
}

pub fn mover(origenes: &[String], destino: &str) -> Resultado<()> {
    let dir = Path::new(destino);
    for o in origenes {
        let o = Path::new(o);
        let nombre = o.file_name().ok_or_else(|| Error::RutaInvalida(o.display().to_string()))?;
        if o.is_dir() && dir.starts_with(o) {
            return Err(Error::DentroDeSiMisma("mover"));
        }
        if o.parent() == Some(dir) {
            continue; // ya está en el destino
        }
        let dest = destino_libre(dir, nombre);
        if fs::rename(o, &dest).is_err() {
            // Otra unidad: copiar y borrar.
            copiar_recursivo(o, &dest)?;
            if o.is_dir() {
                fs::remove_dir_all(o)?
            } else {
                fs::remove_file(o)?
            }
        }
    }
    Ok(())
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
    use std::io::Read;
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
        copiar(&[d.join("a.txt").to_string_lossy().into()], d.to_str().unwrap()).unwrap();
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
        mover(&[d.join("f").to_string_lossy().into()], d.join("c").to_str().unwrap()).unwrap();
        assert!(d.join("c/f").exists());
        assert!(mover(&[d.join("c").to_string_lossy().into()], d.join("c").to_str().unwrap()).is_err());
        // Mover a la misma carpeta no debe duplicar nada.
        mover(&[d.join("c/f").to_string_lossy().into()], d.join("c").to_str().unwrap()).unwrap();
        assert_eq!(fs::read_dir(d.join("c")).unwrap().count(), 1);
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
