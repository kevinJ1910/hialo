//! Registro de diagnóstico con `tracing`.
//!
//! Se escribe en `<datos>/registros/hialo.log` (se reinicia en cada arranque) y, en compilaciones de
//! desarrollo, también en la consola. Nunca se registran contenidos de archivos ni claves.

use std::fs::File;
use std::path::PathBuf;
use std::sync::Mutex;
use tracing_subscriber::fmt::writer::MakeWriterExt;
use tracing_subscriber::EnvFilter;

/// Inicia el registro. `nivel` viene de la configuración; la variable `HIALO_LOG` lo sustituye si existe.
pub fn iniciar(dir: Option<PathBuf>, nivel: &str) {
    let filtro = EnvFilter::try_from_env("HIALO_LOG")
        .or_else(|_| EnvFilter::try_new(format!("warn,hialo={nivel},hialo_core={nivel},hialo_indexer={nivel},hialo_platform={nivel}")))
        .unwrap_or_else(|_| EnvFilter::new("warn"));

    let archivo = dir.and_then(|d| {
        std::fs::create_dir_all(&d).ok()?;
        File::create(d.join("hialo.log")).ok()
    });

    let base = tracing_subscriber::fmt().with_env_filter(filtro).with_target(true);
    let resultado = match archivo {
        Some(f) if cfg!(debug_assertions) => base.with_ansi(false).with_writer(Mutex::new(f).and(std::io::stderr)).try_init(),
        Some(f) => base.with_ansi(false).with_writer(Mutex::new(f)).try_init(),
        None => base.with_writer(std::io::stderr).try_init(),
    };
    if resultado.is_err() {
        // Ya había un suscriptor (por ejemplo en pruebas): no es un error grave.
        eprintln!("el registro ya estaba iniciado");
    }
}
