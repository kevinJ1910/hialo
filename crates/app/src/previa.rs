//! Vista previa de documentos: Markdown convertido a HTML seguro y código con resaltado de sintaxis.
//!
//! Todo el HTML se genera aquí, en Rust, y nunca incluye HTML del archivo: el Markdown con HTML
//! incrustado se muestra como texto y los enlaces solo admiten `http`, `https` y `mailto`.
//! Así un archivo malicioso no puede ejecutar código en la ventana.

use hialo_core::operaciones;
use pulldown_cmark::{html, CowStr, Event, LinkType, Options, Parser, Tag};
use serde::Serialize;
use std::path::Path;
use std::sync::LazyLock;
use syntect::html::{ClassStyle, ClassedHTMLGenerator};
use syntect::parsing::{SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

/// Bytes que se leen para la vista previa.
pub const MAX_BYTES: usize = 256 * 1024;
/// Más allá de este tamaño el código se muestra sin colores: resaltar es lento.
const MAX_RESALTAR: usize = 128 * 1024;

static SINTAXIS: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Tipo {
    Markdown,
    Codigo,
    Texto,
    /// Documento de Word, como HTML de texto con formato.
    Word,
    /// Libro de Excel, una tabla por hoja.
    Hoja,
}

#[derive(Debug, Serialize)]
pub struct Previa {
    pub tipo: Tipo,
    /// HTML seguro, listo para insertar.
    pub html: String,
    /// Nombre del lenguaje detectado (para mostrarlo en la cabecera).
    pub lenguaje: Option<String>,
    /// El archivo era más grande que lo leído.
    pub truncado: bool,
}

pub fn generar(ruta: &Path) -> Result<Previa, String> {
    let ext = ruta.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if matches!(ext.as_str(), "docx" | "xlsx" | "xlsm") {
        let (tipo, d) = if ext == "docx" { (Tipo::Word, crate::office::docx(ruta)?) } else { (Tipo::Hoja, crate::office::xlsx(ruta)?) };
        return Ok(Previa { tipo, html: d.html, lenguaje: Some(d.descripcion), truncado: d.truncado });
    }
    let texto = operaciones::leer_texto(&ruta.to_string_lossy(), MAX_BYTES).map_err(|e| e.to_string())?;
    let truncado = std::fs::metadata(ruta).map(|m| m.len() as usize > MAX_BYTES).unwrap_or(false);
    if matches!(ext.as_str(), "md" | "markdown" | "mdx") {
        return Ok(Previa { tipo: Tipo::Markdown, html: markdown(&texto), lenguaje: Some("Markdown".into()), truncado });
    }
    match sintaxis(&ext, &texto) {
        Some(s) if texto.len() <= MAX_RESALTAR => {
            Ok(Previa { tipo: Tipo::Codigo, html: resaltar(&texto, s), lenguaje: Some(s.name.clone()), truncado })
        }
        _ => Ok(Previa { tipo: Tipo::Texto, html: escapar(&texto), lenguaje: None, truncado }),
    }
}

/// Markdown → HTML sin HTML crudo y con enlaces e imágenes filtrados.
pub fn markdown(texto: &str) -> String {
    let opciones = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let eventos = Parser::new_ext(texto, opciones).map(|ev| match ev {
        // El HTML del documento se muestra como texto, nunca se interpreta.
        Event::Html(h) | Event::InlineHtml(h) => Event::Text(h),
        Event::Start(Tag::Link { link_type, dest_url, title, id }) => {
            Event::Start(Tag::Link { link_type, dest_url: url_segura(dest_url), title, id })
        }
        // Las imágenes remotas filtrarían que se abrió el archivo; se muestra su texto alternativo como enlace.
        Event::Start(Tag::Image { dest_url, title, id, .. }) => {
            Event::Start(Tag::Link { link_type: LinkType::Inline, dest_url: url_segura(dest_url), title, id })
        }
        Event::End(pulldown_cmark::TagEnd::Image) => Event::End(pulldown_cmark::TagEnd::Link),
        otro => otro,
    });
    let mut out = String::with_capacity(texto.len() * 3 / 2);
    html::push_html(&mut out, eventos);
    out
}

fn url_segura(url: CowStr<'_>) -> CowStr<'_> {
    let u = url.trim().to_ascii_lowercase();
    if u.starts_with("http://") || u.starts_with("https://") || u.starts_with("mailto:") || u.starts_with('#') {
        url
    } else {
        CowStr::Borrowed("#")
    }
}

fn sintaxis<'a>(ext: &str, texto: &str) -> Option<&'a SyntaxReference> {
    let ss = &*SINTAXIS;
    // Equivalencias para extensiones que el paquete por defecto no conoce.
    let ext = match ext {
        "ts" | "tsx" | "jsx" | "mjs" | "cjs" | "vue" => "js",
        "toml" | "ini" | "cfg" | "conf" => "ini",
        "kt" | "kts" => "java",
        "ps1" | "psm1" => "sh",
        "txt" | "log" | "csv" | "" => return None,
        e => e,
    };
    ss.find_syntax_by_extension(ext)
        .or_else(|| texto.lines().next().and_then(|l| ss.find_syntax_by_first_line(l)))
        .filter(|s| s.name != "Plain Text")
}

fn resaltar(texto: &str, s: &SyntaxReference) -> String {
    let mut g = ClassedHTMLGenerator::new_with_class_style(s, &SINTAXIS, ClassStyle::SpacedPrefixed { prefix: "s-" });
    for linea in LinesWithEndings::from(texto) {
        if g.parse_html_for_line_which_includes_newline(linea).is_err() {
            return escapar(texto);
        }
    }
    g.finalize()
}

fn escapar(t: &str) -> String {
    let mut s = String::with_capacity(t.len() + 16);
    for c in t.chars() {
        match c {
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '&' => s.push_str("&amp;"),
            '"' => s.push_str("&quot;"),
            c => s.push(c),
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_sin_html_ni_scripts() {
        let h = markdown("# Hola\n\n<script>alert(1)</script>\n\n[x](javascript:alert(1)) [y](https://a.b) ![i](http://t.co/p.png)\n\n<img src=x onerror=alert(1)>");
        assert!(h.contains("<h1>Hola</h1>"));
        assert!(!h.contains("<script"), "{h}");
        assert!(!h.contains("<img"), "{h}");
        assert!(!h.contains("javascript:"), "{h}");
        assert!(h.contains("href=\"https://a.b\""));
        assert!(h.contains("&lt;script&gt;"));
    }

    #[test]
    fn markdown_tablas_y_tareas() {
        let h = markdown("| a | b |\n|---|---|\n| 1 | 2 |\n\n- [x] hecho");
        assert!(h.contains("<table>") && h.contains("checkbox"));
    }

    #[test]
    fn resalta_codigo_y_detecta_lenguaje() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path().join("a.rs");
        std::fs::write(&r, "fn main() { let x = \"<hola>\"; }\n").unwrap();
        let p = generar(&r).unwrap();
        assert_eq!(p.tipo, Tipo::Codigo);
        assert_eq!(p.lenguaje.as_deref(), Some("Rust"));
        assert!(p.html.contains("s-keyword") || p.html.contains("s-storage"), "{}", p.html);
        assert!(p.html.contains("&lt;hola&gt;") && !p.html.contains("<hola>"));

        let t = d.path().join("ts.ts");
        std::fs::write(&t, "const a: number = 1;\n").unwrap();
        assert_eq!(generar(&t).unwrap().tipo, Tipo::Codigo);

        let txt = d.path().join("n.txt");
        std::fs::write(&txt, "a < b").unwrap();
        let p = generar(&txt).unwrap();
        assert_eq!((p.tipo, p.html.as_str()), (Tipo::Texto, "a &lt; b"));
    }
}
