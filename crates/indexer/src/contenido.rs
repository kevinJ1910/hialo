//! Búsqueda dentro del contenido de archivos de texto, código y PDF con `tantivy`.
//!
//! Se indexa en segundo plano y con baja prioridad (pausas cortas entre archivos para no competir
//! con el usuario). Solo se lee lo necesario: archivos de texto de hasta 4 MB y PDF de hasta 40 MB.
//! Un archivo ya indexado con la misma fecha de modificación no se vuelve a leer.

use parking_lot::Mutex;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};
use tantivy::collector::TopDocs;
use tantivy::query::QueryParser;
use tantivy::schema::{Field, Schema, Value, FAST, INDEXED, STORED, STRING, TEXT};
use tantivy::snippet::SnippetGenerator;
use tantivy::{doc, Index, IndexReader, IndexWriter, ReloadPolicy, TantivyDocument, Term};

/// Extensiones cuyo contenido se indexa como texto.
pub const EXT_TEXTO: &[&str] = &[
    "txt", "md", "markdown", "log", "csv", "tsv", "json", "xml", "yml", "yaml", "toml", "ini", "cfg", "conf", "rs", "js", "mjs", "ts",
    "tsx", "jsx", "py", "java", "kt", "c", "h", "cpp", "hpp", "cs", "go", "rb", "php", "html", "htm", "css", "scss", "sh", "ps1", "bat",
    "sql", "vue", "svelte", "swift", "lua", "r", "tex",
];
const MAX_TEXTO: u64 = 4 << 20;
const MAX_PDF: u64 = 40 << 20;
/// Pausa entre archivos: mantiene el indexado en segundo plano sin acaparar el disco.
const PAUSA: Duration = Duration::from_millis(2);

/// Un resultado con el fragmento del texto donde aparece.
#[derive(Debug, Clone, Serialize)]
pub struct Coincidencia {
    pub ruta: String,
    pub puntos: f32,
    /// Fragmento en texto plano.
    pub fragmento: String,
    /// Rangos (en bytes del fragmento) que coinciden con la búsqueda.
    pub resaltado: Vec<(usize, usize)>,
}

#[derive(Debug, Clone, Copy)]
struct Campos {
    ruta: Field,
    texto: Field,
    modificado: Field,
}

/// Índice de contenido.
pub struct Contenido {
    indice: Index,
    lector: IndexReader,
    escritor: Mutex<IndexWriter>,
    campos: Campos,
    /// ruta → fecha de modificación indexada.
    conocidos: Mutex<HashMap<String, u64>>,
    pub indexados: AtomicUsize,
    pub trabajando: AtomicBool,
}

impl std::fmt::Debug for Contenido {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Contenido").field("indexados", &self.indexados).finish()
    }
}

fn ms(t: std::io::Result<std::time::SystemTime>) -> u64 {
    t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// ¿Se indexa el contenido de este archivo?
pub fn indexable(ruta: &Path, tamano: u64) -> bool {
    let ext = ruta.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    (ext == "pdf" && tamano <= MAX_PDF) || (EXT_TEXTO.contains(&ext.as_str()) && tamano <= MAX_TEXTO)
}

/// Extrae el texto de un archivo. `None` si es binario o no se puede leer.
pub fn extraer(ruta: &Path) -> Option<String> {
    let ext = ruta.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "pdf" {
        // pdf-extract puede entrar en pánico con PDF mal formados: se aísla.
        let bytes = std::fs::read(ruta).ok()?;
        return std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(&bytes).ok()).ok().flatten();
    }
    let bytes = std::fs::read(ruta).ok()?;
    if bytes.iter().take(8192).any(|&b| b == 0) {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

impl Contenido {
    /// Abre (o crea) el índice en `dir`.
    pub fn abrir(dir: &Path) -> tantivy::Result<Arc<Self>> {
        let mut sb = Schema::builder();
        let ruta = sb.add_text_field("ruta", STRING | STORED);
        let texto = sb.add_text_field("texto", TEXT | STORED);
        let modificado = sb.add_u64_field("modificado", INDEXED | STORED | FAST);
        let esquema = sb.build();
        std::fs::create_dir_all(dir)?;
        let indice = match Index::open_in_dir(dir) {
            Ok(i) if i.schema() == esquema => i,
            _ => {
                // Índice de otra versión o dañado: se rehace desde cero.
                let _ = std::fs::remove_dir_all(dir);
                std::fs::create_dir_all(dir)?;
                Index::create_in_dir(dir, esquema)?
            }
        };
        let escritor = indice.writer(32 << 20)?;
        let lector = indice.reader_builder().reload_policy(ReloadPolicy::OnCommitWithDelay).try_into()?;
        let campos = Campos { ruta, texto, modificado };

        // Qué hay ya indexado (para no releer archivos sin cambios).
        let mut conocidos = HashMap::new();
        let buscador = lector.searcher();
        for seg in buscador.segment_readers() {
            let almacen = seg.get_store_reader(64)?;
            for id in 0..seg.max_doc() {
                if seg.is_deleted(id) {
                    continue;
                }
                let d: TantivyDocument = almacen.get(id)?;
                if let (Some(r), Some(m)) = (d.get_first(ruta).and_then(|v| v.as_str()), d.get_first(modificado).and_then(|v| v.as_u64())) {
                    conocidos.insert(r.to_string(), m);
                }
            }
        }
        let n = conocidos.len();
        Ok(Arc::new(Self {
            indice,
            lector,
            escritor: Mutex::new(escritor),
            campos,
            conocidos: Mutex::new(conocidos),
            indexados: AtomicUsize::new(n),
            trabajando: AtomicBool::new(false),
        }))
    }

    /// Indexa (o reindexa) un archivo si cambió. Devuelve `true` si se escribió algo.
    pub fn actualizar(&self, ruta: &Path) -> bool {
        let clave = ruta.to_string_lossy().into_owned();
        let Ok(meta) = std::fs::metadata(ruta) else {
            self.quitar(ruta);
            return false;
        };
        if !meta.is_file() || !indexable(ruta, meta.len()) {
            return false;
        }
        let m = ms(meta.modified());
        if self.conocidos.lock().get(&clave) == Some(&m) {
            return false;
        }
        let Some(texto) = extraer(ruta) else { return false };
        let c = self.campos;
        let e = self.escritor.lock();
        e.delete_term(Term::from_field_text(c.ruta, &clave));
        if e.add_document(doc!(c.ruta => clave.clone(), c.texto => texto, c.modificado => m)).is_err() {
            return false;
        }
        if self.conocidos.lock().insert(clave, m).is_none() {
            self.indexados.fetch_add(1, Ordering::Relaxed);
        }
        true
    }

    /// Quita un archivo (o todo lo que había bajo una carpeta borrada).
    pub fn quitar(&self, ruta: &Path) {
        let clave = ruta.to_string_lossy().into_owned();
        let prefijo = format!("{clave}{}", std::path::MAIN_SEPARATOR);
        let quitar: Vec<String> = self.conocidos.lock().keys().filter(|k| **k == clave || k.starts_with(&prefijo)).cloned().collect();
        if quitar.is_empty() {
            return;
        }
        let e = self.escritor.lock();
        let mut conocidos = self.conocidos.lock();
        for k in quitar {
            e.delete_term(Term::from_field_text(self.campos.ruta, &k));
            conocidos.remove(&k);
            self.indexados.fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// Guarda en disco lo indexado hasta ahora.
    pub fn confirmar(&self) {
        if let Err(e) = self.escritor.lock().commit() {
            tracing::warn!(error = %e, "no se pudo confirmar el índice de contenido");
        }
    }

    /// Recorre las rutas dadas (archivos del índice de nombres) e indexa las que cambiaron.
    pub fn indexar_todo(&self, rutas: impl IntoIterator<Item = PathBuf>, cancelar: &AtomicBool) {
        self.trabajando.store(true, Ordering::Relaxed);
        let mut pendientes = 0;
        for r in rutas {
            if cancelar.load(Ordering::Relaxed) {
                break;
            }
            if self.actualizar(&r) {
                pendientes += 1;
                std::thread::sleep(PAUSA);
            }
            if pendientes >= 500 {
                self.confirmar();
                pendientes = 0;
            }
        }
        self.confirmar();
        self.trabajando.store(false, Ordering::Relaxed);
    }

    /// Busca `consulta` en el contenido. Con `dentro` solo devuelve archivos bajo esa carpeta.
    pub fn buscar(&self, consulta: &str, limite: usize, dentro: Option<&Path>) -> Vec<Coincidencia> {
        let consulta = consulta.trim();
        if consulta.is_empty() {
            return Vec::new();
        }
        let _ = self.lector.reload();
        let buscador = self.lector.searcher();
        let mut analizador = QueryParser::for_index(&self.indice, vec![self.campos.texto]);
        analizador.set_conjunction_by_default();
        // Modo tolerante: el texto del usuario nunca da error de sintaxis.
        let (q, _) = analizador.parse_query_lenient(consulta);
        // Se piden más para poder filtrar por carpeta después.
        let pedir = if dentro.is_some() { limite * 4 } else { limite };
        let Ok(top) = buscador.search(&q, &TopDocs::with_limit(pedir.max(1)).order_by_score()) else { return Vec::new() };
        let Ok(mut fragmentos) = SnippetGenerator::create(&buscador, &*q, self.campos.texto) else { return Vec::new() };
        fragmentos.set_max_num_chars(160);
        top.into_iter()
            .filter_map(|(puntos, dir)| {
                let d: TantivyDocument = buscador.doc(dir).ok()?;
                let ruta = d.get_first(self.campos.ruta)?.as_str()?.to_string();
                if dentro.is_some_and(|c| !Path::new(&ruta).starts_with(c)) {
                    return None;
                }
                let s = fragmentos.snippet_from_doc(&d);
                let resaltado = s.highlighted().iter().map(|r| (r.start, r.end)).collect();
                Some(Coincidencia { ruta, puntos, fragmento: s.fragment().replace(['\n', '\r', '\t'], " "), resaltado })
            })
            .take(limite)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn indexa_busca_y_reindexa() {
        let d = tempfile::tempdir().unwrap();
        let docs = d.path().join("docs");
        fs::create_dir(&docs).unwrap();
        fs::write(docs.join("acta.md"), "Reunión de septiembre: aprobado el presupuesto de marketing.").unwrap();
        fs::write(docs.join("codigo.rs"), "fn presupuesto_total() -> u64 { 42 }").unwrap();
        fs::write(docs.join("foto.jpg"), [0u8, 1, 2, 3]).unwrap();
        let c = Contenido::abrir(&d.path().join("ix")).unwrap();
        let rutas: Vec<PathBuf> = fs::read_dir(&docs).unwrap().flatten().map(|e| e.path()).collect();
        c.indexar_todo(rutas.clone(), &AtomicBool::new(false));
        assert_eq!(c.indexados.load(Ordering::Relaxed), 2);

        let r = c.buscar("presupuesto marketing", 10, None);
        assert_eq!(r.len(), 1);
        assert!(r[0].ruta.ends_with("acta.md"));
        assert!(r[0].fragmento.contains("presupuesto"));
        assert!(!r[0].resaltado.is_empty());
        assert!(c.buscar("presupuesto", 10, Some(&d.path().join("otra"))).is_empty());

        // Sin cambios no se relee; al cambiar, se reemplaza.
        assert!(!c.actualizar(&docs.join("acta.md")));
        std::thread::sleep(Duration::from_millis(20));
        fs::write(docs.join("acta.md"), "Ahora habla de vacaciones").unwrap();
        assert!(c.actualizar(&docs.join("acta.md")));
        c.confirmar();
        assert!(c.buscar("marketing", 10, None).is_empty());
        assert_eq!(c.buscar("vacaciones", 10, None).len(), 1);

        // Al reabrir recuerda lo indexado.
        drop(c);
        let c = Contenido::abrir(&d.path().join("ix")).unwrap();
        assert_eq!(c.indexados.load(Ordering::Relaxed), 2);
        fs::remove_file(docs.join("acta.md")).unwrap();
        c.quitar(&docs.join("acta.md"));
        c.confirmar();
        assert!(c.buscar("vacaciones", 10, None).is_empty());
    }
}
