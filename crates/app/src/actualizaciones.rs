//! Buscar e instalar actualizaciones de Hialo desde las Releases de GitHub.
//!
//! Se pregunta a la API de GitHub por la última versión publicada (las borradores y las de prueba
//! no cuentan). Si es más nueva que la que corre, se puede instalar sin salir de Hialo: se descarga el
//! instalador (`…_x64-setup.exe`) de esa release, se comprueba que su SHA-256 es el que GitHub
//! publica para ese archivo y se ejecuta en modo pasivo (`/P`), que muestra solo una barra de
//! progreso y vuelve a abrir Hialo al terminar (`/R`). Nada se descarga ni se ejecuta sin que el
//! usuario lo pida, y solo se aceptan descargas de las releases de este repositorio.

use crate::{bloqueante, Res};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tauri::ipc::Channel;
use tauri::AppHandle;

const API: &str = "https://api.github.com/repos/kevinJ1910/hialo/releases/latest";
/// Solo se descargan instaladores publicados en las releases de este repositorio.
const DESCARGAS: &str = "https://github.com/kevinJ1910/hialo/releases/download/";
const ACTUAL: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    html_url: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<Archivo>,
}

#[derive(Debug, Deserialize)]
struct Archivo {
    name: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
    browser_download_url: String,
}

/// Lo que ve la interfaz.
#[derive(Debug, Serialize)]
pub struct Actualizacion {
    /// Versión que está corriendo.
    actual: String,
    /// Última versión publicada.
    version: String,
    disponible: bool,
    /// Notas de la versión (Markdown tal como están en GitHub).
    notas: String,
    /// Página de la release, por si se prefiere descargar a mano.
    pagina: String,
    fecha: Option<String>,
    /// Tamaño del instalador en bytes (0 si la release no trae instalador).
    tamano: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProgresoDescarga {
    hechos: u64,
    total: u64,
}

fn agente(limite: Duration) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder()
        .timeout_global(Some(limite))
        .http_status_as_error(false)
        .tls_config(tls)
        .user_agent(concat!("Hialo/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn ultima() -> Res<Release> {
    let mut r = agente(Duration::from_secs(20))
        .get(API)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(|e| format!("No se pudo consultar GitHub: {e}"))?;
    let estado = r.status().as_u16();
    let texto =
        r.body_mut().with_config().limit(4 * 1024 * 1024).read_to_string().map_err(|e| format!("Respuesta de GitHub no válida: {e}"))?;
    match estado {
        200 => serde_json::from_str(&texto).map_err(|e| format!("Respuesta de GitHub no válida: {e}")),
        404 => Err("Todavía no hay versiones publicadas.".into()),
        403 | 429 => Err("GitHub limita las consultas por ahora. Inténtalo dentro de un rato.".into()),
        otro => Err(format!("GitHub respondió con el código {otro}.")),
    }
}

fn version_de(etiqueta: &str) -> Option<semver::Version> {
    semver::Version::parse(etiqueta.trim().trim_start_matches(['v', 'V'])).ok()
}

/// `true` si `etiqueta` es una versión posterior a `actual`.
fn es_mas_nueva(etiqueta: &str, actual: &str) -> bool {
    matches!((version_de(etiqueta), version_de(actual)), (Some(n), Some(a)) if n > a)
}

fn instalador(r: &Release) -> Option<&Archivo> {
    r.assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with("x64-setup.exe"))
}

/// El SHA-256 que GitHub publica para el archivo («sha256:…» en hexadecimal).
fn sha256_publicado(a: &Archivo) -> Option<[u8; 32]> {
    let hex = a.digest.as_deref()?.strip_prefix("sha256:")?;
    if hex.len() != 64 {
        return None;
    }
    let mut v = [0u8; 32];
    for (i, b) in v.iter_mut().enumerate() {
        *b = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(v)
}

#[tauri::command]
pub async fn buscar_actualizacion() -> Res<Actualizacion> {
    bloqueante(|| {
        let r = ultima()?;
        let version = r.tag_name.trim_start_matches(['v', 'V']).to_string();
        Ok(Actualizacion {
            actual: ACTUAL.into(),
            disponible: es_mas_nueva(&r.tag_name, ACTUAL),
            notas: r.body.clone().unwrap_or_default(),
            pagina: r.html_url.clone(),
            fecha: r.published_at.clone(),
            tamano: instalador(&r).map(|a| a.size).unwrap_or(0),
            version,
        })
    })
    .await
}

/// Descarga el instalador de la última versión, comprueba su SHA-256, lo lanza y cierra Hialo.
#[tauri::command]
pub async fn instalar_actualizacion(app: AppHandle, progreso: Channel<ProgresoDescarga>) -> Res<()> {
    if !cfg!(windows) {
        return Err("La instalación automática solo está disponible en Windows.".into());
    }
    let ruta = bloqueante(move || descargar(&progreso)).await?;
    tracing::info!(ruta = %ruta.display(), "lanzando el instalador de la actualización");
    std::process::Command::new(&ruta).args(["/P", "/R"]).spawn().map_err(|e| format!("No se pudo abrir el instalador: {e}"))?;
    // Hialo se cierra para que el instalador pueda reemplazar sus archivos; al terminar lo vuelve
    // a abrir. Un momento de espera deja que la interfaz muestre el último aviso.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(600));
        app.exit(0);
    });
    Ok(())
}

fn descargar(progreso: &Channel<ProgresoDescarga>) -> Res<PathBuf> {
    let r = ultima()?;
    if !es_mas_nueva(&r.tag_name, ACTUAL) {
        return Err("Ya tienes la última versión.".into());
    }
    let a = instalador(&r).ok_or("Esta versión no trae instalador para Windows. Descárgala desde la página de la versión.")?;
    if !a.browser_download_url.starts_with(DESCARGAS) {
        return Err("La dirección de descarga no es la de las versiones de Hialo.".into());
    }
    let esperado =
        sha256_publicado(a).ok_or("GitHub no publica la huella SHA-256 del instalador: no se puede comprobar, así que no se instala.")?;
    let version = r.tag_name.trim_start_matches(['v', 'V']);
    let dir = std::env::temp_dir().join("hialo-actualizacion");
    std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo preparar la descarga: {e}"))?;
    // Nombre propio: nunca se usa el nombre que venga de la red como ruta.
    let ruta = dir.join(format!("Hialo-{}-setup.exe", version.replace(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-', "")));

    let mut resp =
        agente(Duration::from_secs(30 * 60)).get(&a.browser_download_url).call().map_err(|e| format!("No se pudo descargar: {e}"))?;
    let estado = resp.status().as_u16();
    if estado != 200 {
        return Err(format!("La descarga falló (código {estado})."));
    }
    let mut lector = resp.body_mut().with_config().limit(a.size + 1).reader();
    let mut archivo = std::fs::File::create(&ruta).map_err(|e| format!("No se pudo guardar la descarga: {e}"))?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let (mut hechos, mut ultimo) = (0u64, Instant::now());
    let resultado: Res<()> = (|| {
        loop {
            let n = lector.read(&mut buf).map_err(|e| format!("La descarga se interrumpió: {e}"))?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
            archivo.write_all(&buf[..n]).map_err(|e| format!("No se pudo guardar la descarga: {e}"))?;
            hechos += n as u64;
            if ultimo.elapsed() >= Duration::from_millis(100) {
                ultimo = Instant::now();
                let _ = progreso.send(ProgresoDescarga { hechos, total: a.size });
            }
        }
        archivo.flush().map_err(|e| format!("No se pudo guardar la descarga: {e}"))?;
        if hechos != a.size {
            return Err("La descarga quedó incompleta.".into());
        }
        if hash.finalize().as_slice() != esperado {
            return Err("El instalador descargado no coincide con el publicado (SHA-256 distinto). No se instala.".into());
        }
        Ok(())
    })();
    drop(archivo);
    if let Err(e) = resultado {
        let _ = std::fs::remove_file(&ruta);
        return Err(e);
    }
    let _ = progreso.send(ProgresoDescarga { hechos, total: a.size });
    Ok(ruta)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compara_versiones() {
        assert!(es_mas_nueva("v0.6.0", "0.5.0"));
        assert!(es_mas_nueva("v0.5.1", "0.5.0"));
        assert!(es_mas_nueva("1.0.0", "0.9.9"));
        assert!(!es_mas_nueva("v0.5.0", "0.5.0"));
        assert!(!es_mas_nueva("v0.4.0", "0.5.0"));
        assert!(!es_mas_nueva("nocturna", "0.5.0"));
    }

    #[test]
    fn lee_la_huella_de_github() {
        let a = |d: &str| Archivo { name: "x".into(), size: 1, digest: Some(d.into()), browser_download_url: String::new() };
        let h = sha256_publicado(&a("sha256:ed68bfc0161d32aded8d8b6ee598d5d9296497760d3eee5e69b9249bc2469fd4")).unwrap();
        assert_eq!(h[0], 0xed);
        assert_eq!(h[31], 0xd4);
        assert!(sha256_publicado(&a("md5:abc")).is_none());
        assert!(sha256_publicado(&a("sha256:zz")).is_none());
    }

    #[test]
    fn elige_el_instalador_setup() {
        let r: Release = serde_json::from_str(
            r#"{"tag_name":"v0.6.0","html_url":"u","assets":[
                {"name":"Hialo_0.6.0_x64_es-ES.msi","size":2,"browser_download_url":"m"},
                {"name":"Hialo_0.6.0_x64-setup.exe","size":1,"digest":"sha256:00","browser_download_url":"s"}]}"#,
        )
        .unwrap();
        assert_eq!(instalador(&r).map(|a| a.browser_download_url.as_str()), Some("s"));
    }
}
