//! Comprimir en `.zip` y extraer archivos `.zip`.
//!
//! Las dos operaciones crean algo nuevo y nunca tocan los originales: comprimir escribe un `.zip`
//! junto a lo seleccionado y extraer crea una carpeta nueva junto al `.zip`. Si el nombre ya existe
//! se añade « (2)», « (3)»… en lugar de sobrescribir. Se escribe primero en un archivo o carpeta
//! temporal y solo al terminar se le da el nombre final: un trabajo cancelado o fallido no deja
//! a medias nada con un nombre que parezca bueno.

use crate::control::Control;
use crate::operaciones::{tamano_total, Avance, Aviso};
use crate::{Error, Resultado};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

/// Bloque de lectura y escritura: permite pausar y cancelar a mitad de un archivo grande.
const BLOQUE: usize = 1 << 20;

/// `true` si la ruta parece un `.zip` (por extensión).
pub fn es_zip(ruta: &Path) -> bool {
    ruta.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

/// Primer `dir/base{ext}`, `dir/base (2){ext}`… que no exista.
fn libre(dir: &Path, base: &str, ext: &str) -> PathBuf {
    let mut n = 1;
    loop {
        let nombre = if n == 1 { format!("{base}{ext}") } else { format!("{base} ({n}){ext}") };
        let c = dir.join(nombre);
        if !c.exists() {
            return c;
        }
        n += 1;
    }
}

/// Dónde se guardará el `.zip` de `origenes`: junto al primero, con su nombre si es uno solo y
/// con el de la carpeta que los contiene si son varios.
pub fn destino_zip(origenes: &[PathBuf]) -> Resultado<PathBuf> {
    let primero = origenes.first().ok_or(Error::NombreInvalido)?;
    let dir = primero.parent().ok_or_else(|| Error::RutaInvalida(primero.display().to_string()))?;
    let base = if origenes.len() == 1 {
        // «informe.pdf» → «informe.zip»; «Fotos» → «Fotos.zip».
        let p = if primero.is_dir() { primero.file_name() } else { primero.file_stem() };
        p.map(|s| s.to_string_lossy().into_owned())
    } else {
        dir.file_name().map(|s| s.to_string_lossy().into_owned())
    }
    .filter(|s| !s.is_empty())
    .unwrap_or_else(|| "Archivos".to_string());
    Ok(libre(dir, &base, ".zip"))
}

/// Carpeta en la que se extraerá `zip`: junto a él y con su nombre sin extensión.
pub fn destino_extraccion(zip: &Path) -> Resultado<PathBuf> {
    let dir = zip.parent().ok_or_else(|| Error::RutaInvalida(zip.display().to_string()))?;
    let base = zip.file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| "Extraído".into());
    Ok(libre(dir, &base, ""))
}

/// Ruta temporal oculta junto a `destino`, para escribir antes de darle el nombre final.
fn temporal(destino: &Path) -> PathBuf {
    let nombre = destino.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    destino.with_file_name(format!(".{nombre}.hialo-parcial"))
}

/// Fecha de modificación de un archivo en el formato de ZIP (hora local, como el Explorador).
fn fecha(m: &fs::Metadata) -> Option<DateTime> {
    let t = time::OffsetDateTime::from(m.modified().ok()?);
    let local = time::UtcOffset::current_local_offset().map(|o| t.to_offset(o)).unwrap_or(t);
    DateTime::try_from(time::PrimitiveDateTime::new(local.date(), local.time())).ok()
}

struct Avanzar<'a> {
    control: &'a Control,
    aviso: Aviso<'a>,
    avance: Avance,
}

impl Avanzar<'_> {
    /// Copia de `r` a `w` por bloques, comprobando pausa y cancelación entre bloque y bloque.
    fn volcar(&mut self, r: &mut impl Read, w: &mut impl Write) -> Resultado<()> {
        let mut buf = vec![0u8; BLOQUE];
        loop {
            self.control.punto()?;
            let n = r.read(&mut buf)?;
            if n == 0 {
                return Ok(());
            }
            w.write_all(&buf[..n])?;
            self.avance.hechos += n as u64;
            (self.aviso)(&self.avance);
        }
    }
}

/// Comprime `origenes` (archivos y carpetas, de forma recursiva) en el `.zip` `destino`.
pub fn comprimir(origenes: &[PathBuf], destino: &Path, control: &Control, aviso: Aviso) -> Resultado<()> {
    let tmp = temporal(destino);
    let r = comprimir_en(origenes, &tmp, control, aviso).and_then(|_| {
        if destino.exists() {
            return Err(Error::YaExiste);
        }
        Ok(fs::rename(&tmp, destino)?)
    });
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r
}

fn comprimir_en(origenes: &[PathBuf], zip: &Path, control: &Control, aviso: Aviso) -> Resultado<()> {
    let mut a = Avanzar { control, aviso, avance: Avance { total: tamano_total(origenes), ..Default::default() } };
    let mut w = ZipWriter::new(BufWriter::new(File::create(zip)?));
    for o in origenes {
        let nombre = o.file_name().ok_or_else(|| Error::RutaInvalida(o.display().to_string()))?;
        agregar(&mut w, o, &nombre.to_string_lossy(), zip, &mut a)?;
    }
    let mut f = w.finish().map_err(zip_a_error)?;
    f.flush()?;
    Ok(())
}

/// Añade `ruta` al zip con el nombre interno `dentro` (con «/» como separador).
fn agregar<W: Write + io::Seek>(w: &mut ZipWriter<W>, ruta: &Path, dentro: &str, zip: &Path, a: &mut Avanzar) -> Resultado<()> {
    a.control.punto()?;
    let m = fs::symlink_metadata(ruta)?;
    // Los enlaces no se siguen: evitan bucles y meter dos veces lo mismo.
    if m.file_type().is_symlink() || ruta == zip {
        return Ok(());
    }
    let mut opciones = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).large_file(m.len() >= u32::MAX as u64);
    if let Some(f) = fecha(&m) {
        opciones = opciones.last_modified_time(f);
    }
    if m.is_dir() {
        w.add_directory(format!("{dentro}/"), opciones).map_err(zip_a_error)?;
        let mut hijos: Vec<_> = fs::read_dir(ruta)?.flatten().map(|e| e.path()).collect();
        hijos.sort();
        for h in hijos {
            let n = h.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            agregar(w, &h, &format!("{dentro}/{n}"), zip, a)?;
        }
    } else {
        a.avance.actual = dentro.to_string();
        // Lo que ya va comprimido (fotos, vídeo, otros archivos) solo se guarda: comprimirlo
        // otra vez apenas ahorra espacio y tarda mucho más.
        if ya_comprimido(ruta) {
            opciones = opciones.compression_method(CompressionMethod::Stored);
        }
        w.start_file(dentro, opciones).map_err(zip_a_error)?;
        a.volcar(&mut BufReader::new(File::open(ruta)?), w)?;
    }
    Ok(())
}

fn ya_comprimido(ruta: &Path) -> bool {
    const EXT: &[&str] = &[
        "zip", "7z", "rar", "gz", "xz", "bz2", "zst", "jpg", "jpeg", "png", "webp", "heic", "avif", "gif", "mp4", "mkv", "mov", "webm",
        "avi", "mp3", "m4a", "aac", "ogg", "opus", "flac", "docx", "xlsx", "pptx", "jar", "apk",
    ];
    ruta.extension().map(|e| e.to_string_lossy().to_lowercase()).is_some_and(|e| EXT.contains(&e.as_str()))
}

/// Extrae `zip` en la carpeta nueva `destino` (no debe existir).
pub fn extraer(zip: &Path, destino: &Path, control: &Control, aviso: Aviso) -> Resultado<()> {
    if destino.exists() {
        return Err(Error::YaExiste);
    }
    let tmp = temporal(destino);
    let _ = fs::remove_dir_all(&tmp);
    let r = extraer_en(zip, &tmp, control, aviso).and_then(|_| Ok(fs::rename(&tmp, destino)?));
    if r.is_err() {
        let _ = fs::remove_dir_all(&tmp);
    }
    r
}

fn extraer_en(zip: &Path, dir: &Path, control: &Control, aviso: Aviso) -> Resultado<()> {
    let mut archivo = ZipArchive::new(BufReader::new(File::open(zip)?)).map_err(zip_a_error)?;
    let total = (0..archivo.len()).filter_map(|i| archivo.by_index_raw(i).ok().map(|f| f.size())).sum();
    let mut a = Avanzar { control, aviso, avance: Avance { total, ..Default::default() } };
    fs::create_dir_all(dir)?;
    for i in 0..archivo.len() {
        control.punto()?;
        let mut f = archivo.by_index(i).map_err(zip_a_error)?;
        // `enclosed_name` descarta rutas absolutas y con «..»: un zip malicioso no puede escribir
        // fuera de la carpeta de destino.
        let Some(relativa) = f.enclosed_name().filter(|p| p.components().all(|c| matches!(c, Component::Normal(_)))) else {
            tracing::warn!(nombre = %f.name().unwrap_or_default(), "entrada de zip con ruta no válida; se omite");
            continue;
        };
        let ruta = dir.join(&relativa);
        if f.is_dir() {
            fs::create_dir_all(&ruta)?;
            continue;
        }
        if let Some(p) = ruta.parent() {
            fs::create_dir_all(p)?;
        }
        a.avance.actual = relativa.to_string_lossy().into_owned();
        let mut salida = BufWriter::new(File::create(&ruta)?);
        a.volcar(&mut f, &mut salida)?;
        salida.flush()?;
        drop(salida);
        if let Some(t) = f.last_modified().and_then(|d| time::PrimitiveDateTime::try_from(d).ok()) {
            let local = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
            let _ = File::options().write(true).open(&ruta).and_then(|h| h.set_modified(t.assume_offset(local).into()));
        }
    }
    Ok(())
}

fn zip_a_error(e: zip::result::ZipError) -> Error {
    match e {
        zip::result::ZipError::Io(e) => Error::Io(e),
        zip::result::ZipError::UnsupportedArchive(m) => Error::Zip(format!("formato no admitido ({m})")),
        otro => Error::Zip(otro.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sin_aviso() -> impl Fn(&Avance) + Sync {
        |_| {}
    }

    #[test]
    fn comprime_y_extrae_ida_y_vuelta() {
        let d = tempfile::tempdir().unwrap();
        let fotos = d.path().join("Fotos");
        fs::create_dir_all(fotos.join("viaje/vacía")).unwrap();
        fs::write(fotos.join("a.txt"), b"hola").unwrap();
        fs::write(fotos.join("viaje/b.bin"), vec![7u8; 3 * BLOQUE + 5]).unwrap();
        fs::write(d.path().join("suelto.txt"), b"x").unwrap();

        let zip = destino_zip(std::slice::from_ref(&fotos)).unwrap();
        assert_eq!(zip, d.path().join("Fotos.zip"));
        let aviso = sin_aviso();
        comprimir(&[fotos.clone(), d.path().join("suelto.txt")], &zip, &Control::new(), &aviso).unwrap();
        assert!(zip.is_file());
        assert!(!temporal(&zip).exists());

        let dest = destino_extraccion(&zip).unwrap();
        assert_eq!(dest, d.path().join("Fotos (2)"));
        extraer(&zip, &dest, &Control::new(), &aviso).unwrap();
        assert_eq!(fs::read(dest.join("Fotos/a.txt")).unwrap(), b"hola");
        assert_eq!(fs::read(dest.join("Fotos/viaje/b.bin")).unwrap().len(), 3 * BLOQUE + 5);
        assert!(dest.join("Fotos/viaje/vacía").is_dir());
        assert_eq!(fs::read(dest.join("suelto.txt")).unwrap(), b"x");
    }

    #[test]
    fn nombres_libres() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("informe.pdf");
        fs::write(&f, b"").unwrap();
        assert_eq!(destino_zip(std::slice::from_ref(&f)).unwrap(), d.path().join("informe.zip"));
        fs::write(d.path().join("informe.zip"), b"").unwrap();
        assert_eq!(destino_zip(&[f]).unwrap(), d.path().join("informe (2).zip"));
    }

    #[test]
    fn cancelar_no_deja_restos() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a.bin");
        fs::write(&a, vec![1u8; 2 * BLOQUE]).unwrap();
        let zip = d.path().join("a.zip");
        let c = Control::new();
        c.cancelar();
        let aviso = sin_aviso();
        assert!(matches!(comprimir(&[a], &zip, &c, &aviso), Err(Error::Cancelado)));
        assert!(!zip.exists());
        assert!(!temporal(&zip).exists());
    }

    #[test]
    fn no_escribe_fuera_del_destino() {
        let d = tempfile::tempdir().unwrap();
        let zip = d.path().join("malo.zip");
        {
            let mut w = ZipWriter::new(File::create(&zip).unwrap());
            w.start_file("../fuera.txt", SimpleFileOptions::default()).unwrap();
            w.write_all(b"mal").unwrap();
            w.start_file("bien.txt", SimpleFileOptions::default()).unwrap();
            w.write_all(b"bien").unwrap();
            w.finish().unwrap();
        }
        let dest = d.path().join("sub").join("malo");
        fs::create_dir_all(d.path().join("sub")).unwrap();
        let aviso = sin_aviso();
        extraer(&zip, &dest, &Control::new(), &aviso).unwrap();
        assert!(dest.join("bien.txt").is_file());
        assert!(!d.path().join("sub").join("fuera.txt").exists());
    }

    #[test]
    fn zip_no_valido_da_error_y_no_deja_carpeta() {
        let d = tempfile::tempdir().unwrap();
        let zip = d.path().join("roto.zip");
        fs::write(&zip, b"esto no es un zip").unwrap();
        let dest = destino_extraccion(&zip).unwrap();
        let aviso = sin_aviso();
        assert!(extraer(&zip, &dest, &Control::new(), &aviso).is_err());
        assert!(!dest.exists());
        assert!(!temporal(&dest).exists());
    }
}
