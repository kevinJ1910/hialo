//! Tipos compartidos entre los módulos del núcleo y la interfaz.

use serde::Serialize;
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

/// Un archivo o carpeta tal como lo ve la interfaz.
#[derive(Serialize, Clone, Debug)]
pub struct Entrada {
    pub nombre: String,
    pub ruta: String,
    pub es_dir: bool,
    /// Bytes. En carpetas es `None` hasta que se calcula su tamaño.
    pub tamano: Option<u64>,
    /// Milisegundos desde epoch (0 si no está disponible).
    pub modificado: u64,
    pub extension: String,
    pub tipo: Tipo,
    pub oculto: bool,
    /// Nombre en minúsculas, precalculado para ordenar y filtrar rápido.
    #[serde(skip)]
    pub clave: String,
    /// En resultados de búsqueda: posiciones del nombre que coinciden, para resaltarlas.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coincide: Option<Vec<u32>>,
    /// En búsquedas por contenido: el texto donde aparece.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fragmento: Option<Fragmento>,
}

/// Fragmento de texto con las partes que coinciden (rangos en caracteres, no en bytes).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Fragmento {
    pub texto: String,
    pub resaltado: Vec<(u32, u32)>,
}

impl Fragmento {
    /// Crea el fragmento convirtiendo rangos en bytes a rangos en caracteres.
    pub fn desde_bytes(texto: String, rangos: &[(usize, usize)]) -> Self {
        let car = |b: usize| texto.get(..b).map(|p| p.chars().count() as u32).unwrap_or(0);
        let resaltado = rangos.iter().map(|&(a, b)| (car(a), car(b))).collect();
        Self { texto, resaltado }
    }
}

#[derive(Serialize, serde::Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Tipo {
    Carpeta,
    Imagen,
    Video,
    Audio,
    Documento,
    Comprimido,
    Codigo,
    Ejecutable,
    Otro,
}

pub fn tipo_de_extension(ext: &str) -> Tipo {
    match ext {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" | "avif" | "heic" | "tif" | "tiff" | "raw" => Tipo::Imagen,
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "flv" | "m4v" => Tipo::Video,
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "wma" | "opus" => Tipo::Audio,
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp" | "txt" | "md" | "rtf" | "csv" | "epub" => {
            Tipo::Documento
        }
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "iso" | "cab" => Tipo::Comprimido,
        "rs" | "js" | "ts" | "tsx" | "jsx" | "py" | "java" | "c" | "h" | "cpp" | "hpp" | "cs" | "go" | "rb" | "php" | "html" | "css"
        | "scss" | "json" | "toml" | "yaml" | "yml" | "xml" | "sh" | "ps1" | "bat" | "sql" | "kt" | "swift" | "vue" => Tipo::Codigo,
        "exe" | "msi" | "appx" | "msix" | "dll" | "com" | "lnk" => Tipo::Ejecutable,
        _ => Tipo::Otro,
    }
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
        path.file_name().map(|n| n.to_string_lossy().starts_with('.')).unwrap_or(false)
    }
}

pub fn ms(t: std::io::Result<std::time::SystemTime>) -> u64 {
    t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Construye la entrada a partir de metadatos ya leídos (evita una llamada extra al sistema).
pub fn entrada_con_meta(path: &Path, meta: &fs::Metadata) -> Entrada {
    let nombre = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned());
    let es_dir = meta.is_dir();
    let extension = if es_dir { String::new() } else { path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() };
    Entrada {
        tipo: if es_dir { Tipo::Carpeta } else { tipo_de_extension(&extension) },
        oculto: es_oculto(path, meta),
        tamano: if es_dir { None } else { Some(meta.len()) },
        modificado: ms(meta.modified()),
        clave: nombre.to_lowercase(),
        ruta: path.to_string_lossy().into_owned(),
        nombre,
        es_dir,
        extension,
        coincide: None,
        fragmento: None,
    }
}

pub fn entrada_desde(path: &Path) -> Option<Entrada> {
    let meta = fs::metadata(path).or_else(|_| fs::symlink_metadata(path)).ok()?;
    Some(entrada_con_meta(path, &meta))
}

/// Comparación "natural": "img2" va antes que "img10".
pub fn cmp_natural(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    let (mut a, mut b) = (a.as_bytes(), b.as_bytes());
    loop {
        match (a.first(), b.first()) {
            (None, None) => return Equal,
            (None, _) => return Less,
            (_, None) => return Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let na = a.iter().take_while(|c| c.is_ascii_digit()).count();
                let nb = b.iter().take_while(|c| c.is_ascii_digit()).count();
                let (da, db) = (&a[..na], &b[..nb]);
                let ta = da.iter().skip_while(|&&c| c == b'0').count();
                let tb = db.iter().skip_while(|&&c| c == b'0').count();
                let o = ta.cmp(&tb).then_with(|| da[na - ta..].cmp(&db[nb - tb..]));
                if o != Equal {
                    return o;
                }
                a = &a[na..];
                b = &b[nb..];
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(y);
                }
                a = &a[1..];
                b = &b[1..];
            }
        }
    }
}
