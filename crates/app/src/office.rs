//! Vista previa de documentos de Office: Word (`.docx`) y Excel (`.xlsx`).
//!
//! Ambos son un `.zip` con XML dentro. Se lee solo el texto y la estructura (títulos, negritas,
//! listas, tablas y celdas) y se genera HTML propio con todo el texto escapado, igual que en
//! `previa.rs`: nada del archivo llega a la ventana como HTML. Los límites de lectura protegen
//! frente a archivos enormes o comprimidos de forma maliciosa.

use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::Reader;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

/// Lo más que se descomprime de cada parte del documento.
const MAX_PARTE: u64 = 24 * 1024 * 1024;
/// Tamaño del HTML a partir del cual se corta la vista previa.
const MAX_HTML: usize = 512 * 1024;
/// Hojas, filas y columnas que se muestran de un libro de Excel.
const MAX_HOJAS: usize = 8;
const MAX_FILAS: usize = 300;
const MAX_COLUMNAS: usize = 40;

/// Resultado de una vista previa de Office.
pub struct Documento {
    pub html: String,
    /// Texto corto para la cabecera («Word», «Excel · 3 hojas»).
    pub descripcion: String,
    pub truncado: bool,
}

type Zip = ZipArchive<File>;

fn abrir(ruta: &Path) -> Result<Zip, String> {
    let f = File::open(ruta).map_err(|e| e.to_string())?;
    ZipArchive::new(f).map_err(|_| "El archivo está dañado o no es un documento de Office".to_string())
}

/// Lee una parte del `.zip` como texto, sin pasar de [`MAX_PARTE`].
fn parte(zip: &mut Zip, nombre: &str) -> Result<Option<String>, String> {
    let entrada = match zip.by_name(nombre) {
        Ok(e) => e,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut texto = String::new();
    entrada.take(MAX_PARTE).read_to_string(&mut texto).map_err(|_| format!("No se pudo leer «{nombre}»"))?;
    Ok(Some(texto))
}

fn escapar(s: &str, html: &mut String) {
    for c in s.chars() {
        match c {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            _ => html.push(c),
        }
    }
}

/// Texto de una referencia (`&amp;`, `&#233;`).
fn referencia(r: &BytesRef) -> Option<char> {
    if let Ok(Some(c)) = r.resolve_char_ref() {
        return Some(c);
    }
    match r.xml10_content().as_ref() {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => None,
    }
}

/// Valor de un atributo por su nombre local (`w:val` → `val`).
fn atributo(e: &BytesStart, nombre: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.local_name().into_inner() == nombre)
        .and_then(|a| a.normalized_value(quick_xml::XmlVersion::Implicit1_0).ok().map(|v| v.into_owned()))
}

// ---------- Word ----------

/// Párrafo en construcción.
#[derive(Default)]
struct Parrafo {
    estilo: String,
    lista: bool,
    html: String,
    negrita: bool,
    cursiva: bool,
    subrayado: bool,
    tachado: bool,
}

impl Parrafo {
    fn texto(&mut self, t: &str) {
        if t.is_empty() {
            return;
        }
        let marcas: [(bool, &str); 4] = [(self.negrita, "strong"), (self.cursiva, "em"), (self.subrayado, "u"), (self.tachado, "s")];
        for (on, m) in marcas {
            if on {
                self.html.push('<');
                self.html.push_str(m);
                self.html.push('>');
            }
        }
        escapar(t, &mut self.html);
        for (on, m) in marcas.iter().rev() {
            if *on {
                self.html.push_str("</");
                self.html.push_str(m);
                self.html.push('>');
            }
        }
    }

    /// Etiqueta HTML según el estilo de Word (`Heading1`, `Título 2`, `Title`…).
    fn etiqueta(&self) -> &'static str {
        let e = self.estilo.to_lowercase();
        if e == "title" || e == "titulo" || e == "título" {
            return "h1";
        }
        let nivel = e.trim_start_matches(|c: char| !c.is_ascii_digit());
        let es_titulo = e.starts_with("heading") || e.starts_with("ttulo") || e.starts_with("titulo") || e.starts_with("título");
        match (es_titulo, nivel) {
            (true, "1") => "h1",
            (true, "2") => "h2",
            (true, "3") => "h3",
            (true, _) => "h4",
            _ => "p",
        }
    }
}

pub fn docx(ruta: &Path) -> Result<Documento, String> {
    let mut zip = abrir(ruta)?;
    let xml = parte(&mut zip, "word/document.xml")?.ok_or("No es un documento de Word")?;
    let (html, truncado) = docx_html(&xml)?;
    Ok(Documento { html, descripcion: "Word".into(), truncado })
}

fn docx_html(xml: &str) -> Result<(String, bool), String> {
    let mut r = Reader::from_str(xml);
    let mut html = String::new();
    let mut p: Option<Parrafo> = None;
    let mut en_lista = false;
    // Profundidad de tablas y si la celda actual ya tiene un párrafo (para separarlos con <br>).
    let mut tablas = 0usize;
    let mut celda_con_texto = false;
    let mut en_texto = false;
    let mut en_propiedades_run = false;
    // Dentro de las propiedades del párrafo, `w:tab` es una tabulación definida, no un salto.
    let mut en_propiedades_parrafo = false;
    let mut truncado = false;

    loop {
        let ev = r.read_event().map_err(|_| "El documento de Word está dañado".to_string())?;
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let vacio = matches!(ev, Event::Empty(_));
                match e.local_name().into_inner() {
                    "p" => p = Some(Parrafo::default()),
                    "pStyle" => {
                        if let (Some(p), Some(v)) = (p.as_mut(), atributo(e, "val")) {
                            p.estilo = v;
                        }
                    }
                    "numPr" => {
                        if let Some(p) = p.as_mut() {
                            p.lista = true;
                        }
                    }
                    "rPr" if !vacio => en_propiedades_run = true,
                    "pPr" if !vacio => en_propiedades_parrafo = true,
                    "r" => {
                        if let Some(p) = p.as_mut() {
                            p.negrita = false;
                            p.cursiva = false;
                            p.subrayado = false;
                            p.tachado = false;
                        }
                    }
                    marca @ ("b" | "i" | "u" | "strike") if en_propiedades_run => {
                        let val = atributo(e, "val").unwrap_or_default();
                        let on = !matches!(val.as_str(), "0" | "false" | "none");
                        if let Some(p) = p.as_mut() {
                            match marca {
                                "b" => p.negrita = on,
                                "i" => p.cursiva = on,
                                "u" => p.subrayado = on,
                                _ => p.tachado = on,
                            }
                        }
                    }
                    "t" if !vacio => en_texto = true,
                    "tab" if !en_propiedades_run && !en_propiedades_parrafo => {
                        if let Some(p) = p.as_mut() {
                            p.html.push_str("&emsp;");
                        }
                    }
                    "br" | "cr" => {
                        if let Some(p) = p.as_mut() {
                            p.html.push_str("<br>");
                        }
                    }
                    "tbl" if !vacio => {
                        if en_lista {
                            html.push_str("</ul>");
                            en_lista = false;
                        }
                        tablas += 1;
                        html.push_str("<table>");
                    }
                    "tr" if !vacio && tablas > 0 => html.push_str("<tr>"),
                    "tc" if !vacio && tablas > 0 => {
                        html.push_str("<td>");
                        celda_con_texto = false;
                    }
                    _ => {}
                }
            }
            Event::Text(t) if en_texto => {
                if let Some(p) = p.as_mut() {
                    p.texto(&t.xml10_content());
                }
            }
            Event::GeneralRef(ref g) if en_texto => {
                if let (Some(p), Some(c)) = (p.as_mut(), referencia(g)) {
                    p.texto(c.encode_utf8(&mut [0; 4]));
                }
            }
            Event::End(e) => match e.local_name().into_inner() {
                "t" => en_texto = false,
                "rPr" => en_propiedades_run = false,
                "pPr" => en_propiedades_parrafo = false,
                "p" => {
                    let Some(par) = p.take() else { continue };
                    if tablas > 0 {
                        if celda_con_texto && !par.html.is_empty() {
                            html.push_str("<br>");
                        }
                        celda_con_texto |= !par.html.is_empty();
                        html.push_str(&par.html);
                    } else if par.lista {
                        if !en_lista {
                            html.push_str("<ul>");
                            en_lista = true;
                        }
                        html.push_str("<li>");
                        html.push_str(&par.html);
                        html.push_str("</li>");
                    } else {
                        if en_lista {
                            html.push_str("</ul>");
                            en_lista = false;
                        }
                        let tag = par.etiqueta();
                        // Un párrafo vacío es el «Intro» de más que deja espacio: se omite.
                        if !par.html.is_empty() {
                            html.push('<');
                            html.push_str(tag);
                            html.push('>');
                            html.push_str(&par.html);
                            html.push_str("</");
                            html.push_str(tag);
                            html.push('>');
                        }
                    }
                    if html.len() > MAX_HTML {
                        truncado = true;
                        break;
                    }
                }
                "tc" if tablas > 0 => html.push_str("</td>"),
                "tr" if tablas > 0 => html.push_str("</tr>"),
                "tbl" if tablas > 0 => {
                    tablas -= 1;
                    html.push_str("</table>");
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    if en_lista {
        html.push_str("</ul>");
    }
    for _ in 0..tablas {
        html.push_str("</table>");
    }
    if html.is_empty() {
        html.push_str("<p><em>El documento está vacío.</em></p>");
    }
    Ok((html, truncado))
}

// ---------- Excel ----------

pub fn xlsx(ruta: &Path) -> Result<Documento, String> {
    let mut zip = abrir(ruta)?;
    let libro = parte(&mut zip, "xl/workbook.xml")?.ok_or("No es un libro de Excel")?;
    let relaciones = parte(&mut zip, "xl/_rels/workbook.xml.rels")?.unwrap_or_default();
    let compartidas = match parte(&mut zip, "xl/sharedStrings.xml")? {
        Some(x) => cadenas_compartidas(&x)?,
        None => Vec::new(),
    };
    let hojas = hojas(&libro, &relaciones)?;

    let mut html = String::new();
    let mut truncado = hojas.len() > MAX_HOJAS;
    for (nombre, destino) in hojas.iter().take(MAX_HOJAS) {
        html.push_str("<section class=\"hoja\"><h4>");
        escapar(nombre, &mut html);
        html.push_str("</h4>");
        match parte(&mut zip, destino)? {
            Some(xml) => truncado |= hoja_html(&xml, &compartidas, &mut html)?,
            None => html.push_str("<p><em>No se encontró esta hoja.</em></p>"),
        }
        html.push_str("</section>");
    }
    let n = hojas.len();
    let descripcion = if n == 1 { "Excel · 1 hoja".to_string() } else { format!("Excel · {n} hojas") };
    Ok(Documento { html, descripcion, truncado })
}

/// Nombres de las hojas, en orden, con la parte del `.zip` que tiene sus celdas.
fn hojas(libro: &str, relaciones: &str) -> Result<Vec<(String, String)>, String> {
    let mut destinos = HashMap::new();
    let mut r = Reader::from_str(relaciones);
    loop {
        match r.read_event().map_err(|_| "El libro de Excel está dañado".to_string())? {
            Event::Start(e) | Event::Empty(e) if e.local_name().into_inner() == "Relationship" => {
                if let (Some(id), Some(t)) = (atributo(&e, "Id"), atributo(&e, "Target")) {
                    // Rutas relativas a «xl/» o absolutas desde la raíz del paquete.
                    let t = t.strip_prefix('/').map(str::to_string).unwrap_or_else(|| format!("xl/{t}"));
                    destinos.insert(id, t);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let mut hojas = Vec::new();
    let mut r = Reader::from_str(libro);
    loop {
        match r.read_event().map_err(|_| "El libro de Excel está dañado".to_string())? {
            Event::Start(e) | Event::Empty(e) if e.local_name().into_inner() == "sheet" => {
                let nombre = atributo(&e, "name").unwrap_or_else(|| format!("Hoja {}", hojas.len() + 1));
                let destino = atributo(&e, "id")
                    .and_then(|id| destinos.get(&id).cloned())
                    .unwrap_or_else(|| format!("xl/worksheets/sheet{}.xml", hojas.len() + 1));
                hojas.push((nombre, destino));
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(hojas)
}

/// Tabla de textos compartidos (`sharedStrings.xml`): cada `<si>` es un texto.
fn cadenas_compartidas(xml: &str) -> Result<Vec<String>, String> {
    let mut r = Reader::from_str(xml);
    let mut v = Vec::new();
    let mut actual = String::new();
    let mut en_t = false;
    // Las anotaciones fonéticas (`rPh`) no forman parte del texto.
    let mut en_fonetica = false;
    loop {
        match r.read_event().map_err(|_| "Los textos del libro están dañados".to_string())? {
            Event::Start(e) => match e.local_name().into_inner() {
                "si" => actual.clear(),
                "t" => en_t = true,
                "rPh" => en_fonetica = true,
                _ => {}
            },
            Event::Text(t) if en_t && !en_fonetica => actual.push_str(&t.xml10_content()),
            Event::GeneralRef(g) if en_t && !en_fonetica => actual.extend(referencia(&g)),
            Event::End(e) => match e.local_name().into_inner() {
                "si" => v.push(std::mem::take(&mut actual)),
                "t" => en_t = false,
                "rPh" => en_fonetica = false,
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(v)
}

/// «C12» → columna 2 (desde 0). Sin referencia, `None`.
fn columna(referencia: &str) -> Option<usize> {
    let letras: Vec<u8> = referencia.bytes().take_while(u8::is_ascii_alphabetic).collect();
    if letras.is_empty() || letras.len() > 3 {
        return None;
    }
    Some(letras.iter().fold(0usize, |n, c| n * 26 + usize::from(c.to_ascii_uppercase() - b'A') + 1) - 1)
}

/// Letra de una columna: 0 → «A», 27 → «AB».
fn letra(mut n: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (n % 26) as u8);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    s.reverse();
    String::from_utf8_lossy(&s).into_owned()
}

/// Pinta una hoja como tabla. Devuelve si se cortó.
fn hoja_html(xml: &str, compartidas: &[String], html: &mut String) -> Result<bool, String> {
    let mut r = Reader::from_str(xml);
    let mut filas: Vec<(usize, Vec<(usize, String)>)> = Vec::new();
    let mut fila: Vec<(usize, String)> = Vec::new();
    let mut num_fila = 0usize;
    let mut col = 0usize;
    let mut tipo = String::new();
    let mut valor = String::new();
    let mut en_valor = false;
    let mut cortada = false;
    let mut max_col = 0usize;

    loop {
        match r.read_event().map_err(|_| "Una hoja del libro está dañada".to_string())? {
            Event::Start(e) | Event::Empty(e) => match e.local_name().into_inner() {
                "row" => {
                    num_fila = atributo(&e, "r").and_then(|n| n.parse().ok()).unwrap_or(num_fila + 1);
                    fila.clear();
                    col = 0;
                }
                "c" => {
                    col = atributo(&e, "r").and_then(|r| columna(&r)).unwrap_or(col);
                    tipo = atributo(&e, "t").unwrap_or_default();
                    valor.clear();
                }
                "v" | "t" => en_valor = true,
                _ => {}
            },
            Event::Text(t) if en_valor => valor.push_str(&t.xml10_content()),
            Event::GeneralRef(g) if en_valor => valor.extend(referencia(&g)),
            Event::End(e) => match e.local_name().into_inner() {
                "v" | "t" => en_valor = false,
                "c" => {
                    if col < MAX_COLUMNAS && !valor.is_empty() {
                        let texto = match tipo.as_str() {
                            "s" => valor.trim().parse::<usize>().ok().and_then(|i| compartidas.get(i).cloned()).unwrap_or_default(),
                            "b" => if valor.trim() == "1" { "VERDADERO" } else { "FALSO" }.to_string(),
                            _ => valor.clone(),
                        };
                        max_col = max_col.max(col + 1);
                        fila.push((col, texto));
                    } else if col >= MAX_COLUMNAS {
                        cortada = true;
                    }
                    col += 1;
                }
                "row" => {
                    if !fila.is_empty() {
                        filas.push((num_fila, std::mem::take(&mut fila)));
                    }
                    if filas.len() >= MAX_FILAS {
                        cortada = true;
                        break;
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }

    if filas.is_empty() {
        html.push_str("<p><em>Hoja vacía.</em></p>");
        return Ok(cortada);
    }
    html.push_str("<div class=\"tabla-hoja\"><table><thead><tr><th></th>");
    for c in 0..max_col {
        html.push_str("<th>");
        html.push_str(&letra(c));
        html.push_str("</th>");
    }
    html.push_str("</tr></thead><tbody>");
    for (n, celdas) in &filas {
        html.push_str("<tr><th>");
        html.push_str(&n.to_string());
        html.push_str("</th>");
        let mut i = 0;
        for c in 0..max_col {
            html.push_str(if celdas.get(i).is_some_and(|(cc, t)| *cc == c && es_numero(t)) { "<td class=\"num\">" } else { "<td>" });
            if let Some((cc, t)) = celdas.get(i) {
                if *cc == c {
                    escapar(t, html);
                    i += 1;
                }
            }
            html.push_str("</td>");
        }
        html.push_str("</tr>");
    }
    html.push_str("</tbody></table></div>");
    Ok(cortada)
}

fn es_numero(t: &str) -> bool {
    !t.is_empty() && t.parse::<f64>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_con_titulos_listas_y_tablas() {
        let xml = r#"<w:document xmlns:w="w"><w:body>
            <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Informe &amp; datos</w:t></w:r></w:p>
            <w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Hola</w:t></w:r><w:r><w:t xml:space="preserve"> mundo &lt;script&gt;</w:t></w:r></w:p>
            <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/></w:numPr></w:pPr><w:r><w:t>Uno</w:t></w:r></w:p>
            <w:p><w:pPr><w:numPr/></w:pPr><w:r><w:t>Dos</w:t></w:r></w:p>
            <w:tbl><w:tr><w:tc><w:p><w:r><w:t>A1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>B1</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
            </w:body></w:document>"#;
        let (html, truncado) = docx_html(xml).unwrap();
        assert!(!truncado);
        assert_eq!(
            html,
            "<h1>Informe &amp; datos</h1><p><strong>Hola</strong> mundo &lt;script&gt;</p><ul><li>Uno</li><li>Dos</li></ul><table><tr><td>A1</td><td>B1</td></tr></table>"
        );
    }

    #[test]
    fn excel_lee_textos_numeros_y_columnas() {
        let compartidas = cadenas_compartidas(r#"<sst><si><t>Nombre</t></si><si><r><t>Pre</t></r><r><t>cio</t></r></si></sst>"#).unwrap();
        assert_eq!(compartidas, ["Nombre", "Precio"]);
        let xml = r#"<worksheet><sheetData>
            <row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1" t="s"><v>1</v></c></row>
            <row r="3"><c r="A3" t="inlineStr"><is><t>Café</t></is></c><c r="C3"><v>4.5</v></c></row>
            </sheetData></worksheet>"#;
        let mut html = String::new();
        let cortada = hoja_html(xml, &compartidas, &mut html).unwrap();
        assert!(!cortada);
        assert!(html.contains("<th>A</th><th>B</th><th>C</th>"));
        assert!(html.contains("<tr><th>1</th><td>Nombre</td><td></td><td>Precio</td></tr>"));
        assert!(html.contains("<tr><th>3</th><td>Café</td><td></td><td class=\"num\">4.5</td></tr>"));
    }

    /// Crea un `.zip` con las partes dadas en una carpeta temporal propia.
    fn paquete(nombre: &str, partes: &[(&str, &str)]) -> std::path::PathBuf {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("hialo-office-{}-{nombre}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ruta = dir.join(nombre);
        let mut z = zip::ZipWriter::new(File::create(&ruta).unwrap());
        for (n, c) in partes {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(c.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        ruta
    }

    #[test]
    fn abre_archivos_reales() {
        let d = paquete(
            "informe.docx",
            &[("word/document.xml", "<w:document><w:body><w:p><w:r><w:t>Hola</w:t></w:r></w:p></w:body></w:document>")],
        );
        assert_eq!(docx(&d).unwrap().html, "<p>Hola</p>");
        let x = paquete(
            "libro.xlsx",
            &[
                ("xl/workbook.xml", r#"<workbook><sheets><sheet name="Datos" r:id="rId1"/></sheets></workbook>"#),
                (
                    "xl/_rels/workbook.xml.rels",
                    r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/></Relationships>"#,
                ),
                ("xl/worksheets/sheet1.xml", r#"<worksheet><sheetData><row r="1"><c r="A1"><v>7</v></c></row></sheetData></worksheet>"#),
            ],
        );
        let l = xlsx(&x).unwrap();
        assert_eq!(l.descripcion, "Excel · 1 hoja");
        assert!(l.html.contains("<h4>Datos</h4>") && l.html.contains("<td class=\"num\">7</td>"));
        assert!(docx(&x).is_err(), "un libro de Excel no es un Word");
        for r in [d, x] {
            let _ = std::fs::remove_dir_all(r.parent().unwrap());
        }
    }

    #[test]
    fn letras_de_columna() {
        assert_eq!(columna("A1"), Some(0));
        assert_eq!(columna("AB12"), Some(27));
        assert_eq!(letra(0), "A");
        assert_eq!(letra(27), "AB");
        assert_eq!(letra(701), "ZZ");
    }

    #[test]
    fn hojas_en_orden_con_sus_partes() {
        let libro = r#"<workbook><sheets><sheet name="Ventas" sheetId="1" r:id="rId2"/><sheet name="Notas" sheetId="2" r:id="rId1"/></sheets></workbook>"#;
        let rels = r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet2.xml"/><Relationship Id="rId2" Target="/xl/worksheets/sheet1.xml"/></Relationships>"#;
        let h = hojas(libro, rels).unwrap();
        assert_eq!(h, [("Ventas".into(), "xl/worksheets/sheet1.xml".into()), ("Notas".into(), "xl/worksheets/sheet2.xml".into())]);
    }
}
