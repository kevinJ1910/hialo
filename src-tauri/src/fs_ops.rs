//! Núcleo del explorador: listado, operaciones y búsqueda de archivos.

use serde::Serialize;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

#[derive(Serialize, Clone)]
pub struct Entrada {
    pub nombre: String,
    pub ruta: String,
    pub es_dir: bool,
    pub tamano: u64,
    /// Milisegundos desde epoch (0 si no está disponible).
    pub modificado: u64,
    pub extension: String,
    pub oculto: bool,
}

#[derive(Serialize)]
pub struct Unidad {
    pub nombre: String,
    pub punto_montaje: String,
    pub total: u64,
    pub libre: u64,
}

#[derive(Serialize)]
pub struct Acceso {
    pub nombre: String,
    pub ruta: String,
    pub icono: String,
}

fn es_oculto(path: &Path, meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let _ = path;
        meta.file_attributes() & 0x2 != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        path.file_name()
            .map(|n| n.to_string_lossy().starts_with('.'))
            .unwrap_or(false)
    }
}

fn entrada_desde(path: &Path) -> Option<Entrada> {
    let meta = fs::metadata(path).or_else(|_| fs::symlink_metadata(path)).ok()?;
    let nombre = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let modificado = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let es_dir = meta.is_dir();
    Some(Entrada {
        extension: if es_dir {
            String::new()
        } else {
            path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
        },
        oculto: es_oculto(path, &meta),
        tamano: if es_dir { 0 } else { meta.len() },
        nombre,
        ruta: path.to_string_lossy().into_owned(),
        es_dir,
        modificado,
    })
}

pub fn listar(ruta: &str) -> io::Result<Vec<Entrada>> {
    let mut v: Vec<Entrada> = fs::read_dir(ruta)?
        .filter_map(|e| e.ok())
        .filter_map(|e| entrada_desde(&e.path()))
        .collect();
    // Carpetas primero, luego orden alfabético sin distinguir mayúsculas.
    v.sort_by(|a, b| {
        b.es_dir
            .cmp(&a.es_dir)
            .then_with(|| a.nombre.to_lowercase().cmp(&b.nombre.to_lowercase()))
    });
    Ok(v)
}

pub fn buscar(raiz: &str, consulta: &str, limite: usize) -> Vec<Entrada> {
    let q = consulta.to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    WalkDir::new(raiz)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.depth() > 0 && e.file_name().to_string_lossy().to_lowercase().contains(&q))
        .filter_map(|e| entrada_desde(e.path()))
        .take(limite)
        .collect()
}

pub fn unidades() -> Vec<Unidad> {
    let discos = sysinfo::Disks::new_with_refreshed_list();
    discos
        .iter()
        .map(|d| Unidad {
            nombre: {
                let n = d.name().to_string_lossy().into_owned();
                if n.is_empty() { d.mount_point().to_string_lossy().into_owned() } else { n }
            },
            punto_montaje: d.mount_point().to_string_lossy().into_owned(),
            total: d.total_space(),
            libre: d.available_space(),
        })
        .collect()
}

pub fn accesos_rapidos() -> Vec<Acceso> {
    let candidatos: [(&str, Option<PathBuf>, &str); 7] = [
        ("Inicio", dirs::home_dir(), "home"),
        ("Escritorio", dirs::desktop_dir(), "desktop"),
        ("Descargas", dirs::download_dir(), "download"),
        ("Documentos", dirs::document_dir(), "document"),
        ("Imágenes", dirs::picture_dir(), "image"),
        ("Música", dirs::audio_dir(), "music"),
        ("Vídeos", dirs::video_dir(), "video"),
    ];
    candidatos
        .into_iter()
        .filter_map(|(n, p, i)| {
            p.filter(|p| p.exists()).map(|p| Acceso {
                nombre: n.into(),
                ruta: p.to_string_lossy().into_owned(),
                icono: i.into(),
            })
        })
        .collect()
}

fn copiar_recursivo(origen: &Path, destino: &Path) -> io::Result<()> {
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

pub fn copiar(origenes: &[String], destino: &str) -> io::Result<()> {
    let dir = Path::new(destino);
    for o in origenes {
        let o = Path::new(o);
        let nombre = o.file_name().ok_or_else(|| io::Error::other("ruta inválida"))?;
        if o.is_dir() && dir.starts_with(o) {
            return Err(io::Error::other("No se puede copiar una carpeta dentro de sí misma"));
        }
        copiar_recursivo(o, &destino_libre(dir, nombre))?;
    }
    Ok(())
}

pub fn mover(origenes: &[String], destino: &str) -> io::Result<()> {
    let dir = Path::new(destino);
    for o in origenes {
        let o = Path::new(o);
        let nombre = o.file_name().ok_or_else(|| io::Error::other("ruta inválida"))?;
        if o.is_dir() && dir.starts_with(o) {
            return Err(io::Error::other("No se puede mover una carpeta dentro de sí misma"));
        }
        if o.parent() == Some(dir) {
            continue; // ya está en el destino
        }
        let dest = destino_libre(dir, nombre);
        if fs::rename(o, &dest).is_err() {
            // Otra unidad: copiar y borrar.
            copiar_recursivo(o, &dest)?;
            if o.is_dir() { fs::remove_dir_all(o)? } else { fs::remove_file(o)? }
        }
    }
    Ok(())
}

pub fn renombrar(ruta: &str, nuevo: &str) -> io::Result<String> {
    if nuevo.is_empty() || nuevo.contains(['/', '\\']) {
        return Err(io::Error::other("Nombre no válido"));
    }
    let p = Path::new(ruta);
    let dest = p.parent().ok_or_else(|| io::Error::other("ruta inválida"))?.join(nuevo);
    if dest.exists() {
        return Err(io::Error::other("Ya existe un elemento con ese nombre"));
    }
    fs::rename(p, &dest)?;
    Ok(dest.to_string_lossy().into_owned())
}

pub fn crear_carpeta(dir: &str, nombre: &str) -> io::Result<String> {
    if nombre.is_empty() || nombre.contains(['/', '\\']) {
        return Err(io::Error::other("Nombre no válido"));
    }
    let dest = Path::new(dir).join(nombre);
    fs::create_dir(&dest)?;
    Ok(dest.to_string_lossy().into_owned())
}

/// Lee el inicio de un archivo de texto para la vista previa (máx. `max` bytes).
pub fn leer_texto(ruta: &str, max: usize) -> io::Result<String> {
    use std::io::Read;
    let mut buf = Vec::with_capacity(max.min(64 * 1024));
    fs::File::open(ruta)?.take(max as u64).read_to_end(&mut buf)?;
    if buf.iter().take(4096).any(|&b| b == 0) {
        return Err(io::Error::other("Archivo binario"));
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

pub fn a_papelera(rutas: &[String]) -> Result<(), String> {
    trash::delete_all(rutas).map_err(|e| e.to_string())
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
    fn lista_carpetas_primero() {
        let d = tmp("lista");
        fs::write(d.join("a.txt"), "x").unwrap();
        fs::create_dir(d.join("zeta")).unwrap();
        let v = listar(d.to_str().unwrap()).unwrap();
        assert!(v[0].es_dir && v[0].nombre == "zeta");
        assert_eq!(v[1].extension, "txt");
    }

    #[test]
    fn copia_sin_sobrescribir() {
        let d = tmp("copia");
        fs::write(d.join("a.txt"), "x").unwrap();
        copiar(&[d.join("a.txt").to_string_lossy().into()], d.to_str().unwrap()).unwrap();
        assert!(d.join("a (copia).txt").exists());
    }

    #[test]
    fn renombra_y_busca() {
        let d = tmp("ren");
        fs::write(d.join("hola.txt"), "x").unwrap();
        renombrar(d.join("hola.txt").to_str().unwrap(), "mundo.txt").unwrap();
        let r = buscar(d.to_str().unwrap(), "MUN", 10);
        assert_eq!(r.len(), 1);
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
