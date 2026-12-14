#![allow(clippy::expect_used)] // Código de medición, no de producción.
//! Meta: búsqueda por nombre sobre un índice de 1.000.000 de archivos en < 50 ms.

use criterion::{criterion_group, criterion_main, Criterion};
use hialo_indexer::indice::Indice;
use std::hint::black_box;
use std::path::PathBuf;
use std::time::Duration;

const N: usize = 1_000_000;
const PALABRAS: &[&str] = &[
    "informe",
    "factura",
    "foto",
    "viaje",
    "contrato",
    "notas",
    "proyecto",
    "tesis",
    "datos",
    "copia",
    "final",
    "septiembre",
    "enero",
    "presupuesto",
    "reunion",
    "playa",
    "cumple",
    "musica",
    "video",
    "captura",
    "backup",
    "cliente",
    "diseño",
    "logo",
    "main",
    "lib",
];
const EXT: &[&str] = &["pdf", "jpg", "png", "txt", "docx", "xlsx", "mp4", "rs", "ts", "zip"];

/// Índice sintético y determinista: 1 M de archivos en 10.000 carpetas.
fn indice() -> Indice {
    let mut i = Indice::new();
    let mut x: u64 = 0x9e3779b97f4a7c15;
    let mut azar = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for n in 0..N {
        let a = PALABRAS[(azar() % PALABRAS.len() as u64) as usize];
        let b = PALABRAS[(azar() % PALABRAS.len() as u64) as usize];
        let e = EXT[(azar() % EXT.len() as u64) as usize];
        let dir = format!("C:/Usuarios/usuario/carpeta_{}/sub_{}", n % 100, (n / 100) % 100);
        i.poner(&PathBuf::from(dir).join(format!("{a}_{b}_{n}.{e}")), false, n as u64, 0);
    }
    i
}

fn bench(c: &mut Criterion) {
    let i = indice();
    assert_eq!(i.len(), N);
    let mut g = c.benchmark_group("indice_1m");
    g.sample_size(20).measurement_time(Duration::from_secs(8));
    for q in ["contsep", "foto playa", "informe_final_42", "zzzz"] {
        g.bench_function(q, |b| b.iter(|| black_box(i.buscar(q, 200, None))));
    }
    g.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
