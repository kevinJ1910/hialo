#![allow(clippy::expect_used)] // Código de medición, no de producción.
//! Metas de rendimiento del listado (ver docs/RENDIMIENTO.md).
//!
//! - Primeros resultados de una carpeta con 100.000 archivos: < 100 ms.
//! - Orden de 100.000 entradas ya leídas (cambiar de columna): debe ser casi instantáneo.

use criterion::{criterion_group, criterion_main, Criterion};
use hialo_core::listado::{self, Consulta, Filtro, Orden, Origen};
use std::fs;
use std::hint::black_box;
use std::time::{Duration, Instant};

const N: usize = 100_000;

fn carpeta_grande() -> tempfile::TempDir {
    let d = tempfile::tempdir().expect("carpeta temporal");
    for i in 0..N {
        fs::write(d.path().join(format!("archivo_{i}.txt")), b"x").expect("crear archivo");
    }
    d
}

fn consulta(ruta: &str, forzar: bool, orden: Orden) -> Consulta {
    Consulta { origen: Origen::Carpeta { ruta: ruta.into() }, orden, asc: true, ocultos: false, filtro: Filtro::default(), forzar }
}

fn bench(c: &mut Criterion) {
    let d = carpeta_grande();
    let ruta = d.path().to_string_lossy().into_owned();
    let mut g = c.benchmark_group("carpeta_100k");
    g.sample_size(10).measurement_time(Duration::from_secs(10));
    // Tiempo hasta que la interfaz recibe algo que pintar (el adelanto).
    g.bench_function("primer_lote_desde_disco", |b| {
        b.iter_custom(|n| {
            let mut total = Duration::ZERO;
            for _ in 0..n {
                let inicio = Instant::now();
                let mut hasta = None;
                listado::consultar_progresivo(&consulta(&ruta, true, Orden::Nombre), &mut |l| {
                    hasta.get_or_insert_with(|| inicio.elapsed());
                    black_box(l);
                })
                .expect("listar");
                total += hasta.unwrap_or_else(|| inicio.elapsed());
            }
            total
        })
    });
    g.bench_function("listado_completo_desde_disco", |b| {
        b.iter(|| black_box(listado::consultar(&consulta(&ruta, true, Orden::Nombre)).expect("listar")))
    });
    g.bench_function("reordenar_desde_cache", |b| {
        b.iter(|| black_box(listado::consultar(&consulta(&ruta, false, Orden::Tamano)).expect("listar")))
    });
    g.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
