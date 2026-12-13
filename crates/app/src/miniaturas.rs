//! Miniaturas de imágenes generadas en Rust y guardadas en disco.
//! Se sirven por el protocolo `miniatura://` para no cargar fotos enteras en la interfaz.

use image::{imageops::FilterType, DynamicImage, ImageFormat};
use std::hash::{Hash, Hasher};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const LADO: u32 = 256;
static DIR_CACHE: OnceLock<PathBuf> = OnceLock::new();

pub fn configurar(dir: PathBuf) {
    let _ = std::fs::create_dir_all(&dir);
    let _ = DIR_CACHE.set(dir);
}

/// Devuelve (bytes, tipo MIME) de la miniatura, generándola si hace falta.
pub fn obtener(ruta: &Path) -> Result<(Vec<u8>, &'static str), String> {
    let meta = std::fs::metadata(ruta).map_err(|e| e.to_string())?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (ruta, meta.len(), hialo_core::modelo::ms(meta.modified())).hash(&mut h);
    let clave = format!("{:016x}", h.finish());

    if let Some(dir) = DIR_CACHE.get() {
        for (ext, mime) in [("jpg", "image/jpeg"), ("png", "image/png")] {
            if let Ok(b) = std::fs::read(dir.join(format!("{clave}.{ext}"))) {
                return Ok((b, mime));
            }
        }
    }
    let img = image::ImageReader::open(ruta)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;
    let (bytes, ext, mime) = codificar(&img)?;
    if let Some(dir) = DIR_CACHE.get() {
        let _ = std::fs::write(dir.join(format!("{clave}.{ext}")), &bytes);
    }
    Ok((bytes, mime))
}

fn codificar(img: &DynamicImage) -> Result<(Vec<u8>, &'static str, &'static str), String> {
    let mini = if img.width() > LADO || img.height() > LADO {
        // `thumbnail` es mucho más rápido que `resize` para reducciones grandes.
        img.thumbnail(LADO, LADO)
    } else {
        img.resize(img.width(), img.height(), FilterType::Nearest)
    };
    let mut out = Cursor::new(Vec::new());
    if mini.color().has_alpha() {
        mini.write_to(&mut out, ImageFormat::Png).map_err(|e| e.to_string())?;
        Ok((out.into_inner(), "png", "image/png"))
    } else {
        mini.to_rgb8().write_to(&mut out, ImageFormat::Jpeg).map_err(|e| e.to_string())?;
        Ok((out.into_inner(), "jpg", "image/jpeg"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduce_imagen_grande() {
        let d = std::env::temp_dir().join(format!("hialo_mini_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        configurar(d.join("cache"));
        let ruta = d.join("foto.png");
        image::RgbImage::from_pixel(1200, 600, image::Rgb([200, 30, 30])).save(&ruta).unwrap();
        let (b, mime) = obtener(&ruta).unwrap();
        assert_eq!(mime, "image/jpeg");
        let m = image::load_from_memory(&b).unwrap();
        assert_eq!((m.width(), m.height()), (256, 128));
        // Segunda vez sale de la caché en disco.
        assert_eq!(obtener(&ruta).unwrap().0, b);
    }
}
