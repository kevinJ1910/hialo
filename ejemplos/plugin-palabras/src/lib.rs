//! Plugin de ejemplo para Hialo.
//!
//! Exporta `hialo_reservar` y `hialo_ejecutar` (ver `crates/plugins/src/lib.rs`). No importa nada:
//! todo lo que sabe del disco llega en el JSON de entrada y todo lo que hace sale en el de salida.
//!
//! Compilar: `cargo build --release --target wasm32-unknown-unknown` y copiar
//! `target/wasm32-unknown-unknown/release/hialo_plugin_palabras.wasm` como `plugin.wasm` junto a
//! `hialo-plugin.toml`.

use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct Entrada {
    accion: String,
    elementos: Vec<Elemento>,
}

#[derive(Deserialize)]
struct Elemento {
    ruta: String,
    nombre: String,
    es_dir: bool,
    texto: Option<String>,
}

#[derive(Serialize, Default)]
struct Salida {
    #[serde(skip_serializing_if = "Option::is_none")]
    mensaje: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    texto: Option<Texto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    renombrar: Vec<Cambio>,
}

#[derive(Serialize)]
struct Texto {
    titulo: String,
    contenido: String,
}

#[derive(Serialize)]
struct Cambio {
    ruta: String,
    nuevo: String,
}

fn contar(e: &[Elemento]) -> Salida {
    let mut lineas = Vec::new();
    let (mut tp, mut tl) = (0usize, 0usize);
    for x in e {
        match &x.texto {
            Some(t) => {
                let p = t.split_whitespace().count();
                let l = t.lines().count();
                tp += p;
                tl += l;
                lineas.push(format!("{:>8} palabras  {:>6} líneas  {:>8} caracteres  {}", p, l, t.chars().count(), x.nombre));
            }
            None => lineas.push(format!("{:>8}  (no es texto o es demasiado grande)  {}", "—", x.nombre)),
        }
    }
    if e.len() > 1 {
        lineas.push(format!("{:>8} palabras  {:>6} líneas  en total", tp, tl));
    }
    Salida { texto: Some(Texto { titulo: "Palabras".into(), contenido: lineas.join("\n") }), ..Default::default() }
}

fn limpio(nombre: &str, es_dir: bool) -> String {
    let (base, ext) = match nombre.rfind('.') {
        Some(i) if i > 0 && !es_dir => (&nombre[..i], &nombre[i..]),
        _ => (nombre, ""),
    };
    let mut s = String::new();
    for c in base.trim().chars().flat_map(char::to_lowercase) {
        if c.is_whitespace() || c == '_' {
            if !s.ends_with('-') {
                s.push('-');
            }
        } else {
            s.push(c);
        }
    }
    format!("{}{}", s.trim_matches('-'), ext.to_lowercase())
}

fn procesar(entrada: &[u8]) -> Salida {
    let e: Entrada = match serde_json::from_slice(entrada) {
        Ok(e) => e,
        Err(err) => return Salida { mensaje: Some(format!("entrada no válida: {err}")), ..Default::default() },
    };
    match e.accion.as_str() {
        "contar" => contar(&e.elementos),
        "limpiar-nombres" => {
            let renombrar: Vec<Cambio> = e
                .elementos
                .iter()
                .map(|x| Cambio { ruta: x.ruta.clone(), nuevo: limpio(&x.nombre, x.es_dir) })
                .filter(|c| !c.nuevo.is_empty())
                .collect();
            Salida { renombrar, ..Default::default() }
        }
        otra => Salida { mensaje: Some(format!("acción desconocida: {otra}")), ..Default::default() },
    }
}

// La salida se queda viva hasta la siguiente llamada; Hialo usa una instancia nueva cada vez.
static mut SALIDA: Vec<u8> = Vec::new();

#[no_mangle]
pub extern "C" fn hialo_reservar(tamano: i32) -> i32 {
    let mut v = vec![0u8; tamano.max(0) as usize];
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p as i32
}

#[no_mangle]
pub extern "C" fn hialo_ejecutar(ptr: i32, tamano: i32) -> i64 {
    // SAFETY: Hialo escribió `tamano` bytes en la memoria que devolvió `hialo_reservar`.
    let entrada = unsafe { std::slice::from_raw_parts(ptr as *const u8, tamano.max(0) as usize) };
    let json = serde_json::to_vec(&procesar(entrada)).unwrap_or_default();
    // SAFETY: el módulo es de un solo hilo y SALIDA solo se toca aquí.
    unsafe {
        SALIDA = json;
        let s = &*std::ptr::addr_of!(SALIDA);
        ((s.as_ptr() as i64) << 32) | s.len() as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombres_limpios() {
        assert_eq!(limpio("Mi Foto  Final.JPG", false), "mi-foto-final.jpg");
        assert_eq!(limpio("Carpeta De_Trabajo", true), "carpeta-de-trabajo");
        assert_eq!(limpio(".oculto", false), ".oculto");
    }
}
