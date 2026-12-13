#![allow(clippy::expect_used)] // Código de medición, no de producción.
//! Mapa de uso de disco: recorrer 100.000 archivos en 1.000 carpetas y preparar la vista.

use criterion::{criterion_group, criterion_main, Criterion};
use hialo_core::uso::{self, Progreso};
use std::fs;
use std::hint::black_box;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

fn arbol() -> tempfile::TempDir {
    let d = tempfile::tempdir().expect("carpeta temporal");
    for c in 0..1_000 {
        let dir = d.path().join(format!("g{}", c % 20)).join(format!("carpeta_{c}"));
        fs::create_dir_all(&dir).expect("crear carpeta");
        for i in 0..100 {
            fs::write(dir.join(format!("a{i}.bin")), vec![0u8; (i * 37 + c) % 4096]).expect("crear archivo");
        }
    }
    d
}

fn bench(c: &mut Criterion) {
    let d = arbol();
    let mut g = c.benchmark_group("uso_100k");
    g.sample_size(10).measurement_time(Duration::from_secs(10));
    g.bench_function("analizar", |b| b.iter(|| black_box(uso::analizar(d.path(), &AtomicBool::new(false), &Progreso::default()))));
    let n = uso::analizar(d.path(), &AtomicBool::new(false), &Progreso::default()).expect("analizar");
    g.bench_function("vista", |b| b.iter(|| black_box(n.vista(d.path(), 2, 0.0005))));
    g.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
