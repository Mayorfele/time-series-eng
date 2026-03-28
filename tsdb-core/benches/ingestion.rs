use criterion::{criterion_group, criterion_main, Criterion, Throughput, BenchmarkId};
use tsdb_core::chunk::DataPoint;
use tsdb_core::compression::{compress_timestamps, compress_values, decompress_timestamps, decompress_values};
use tsdb_core::engine::Engine;
use std::path::PathBuf;
use tempfile::tempdir;

fn bench_compression(c: &mut Criterion) {
    let sizes = [100usize, 1_000, 10_000];

    let mut group = c.benchmark_group("compression");

    for &n in &sizes {
        let timestamps: Vec<i64> = (0..n as i64).map(|i| 1_000_000_000 + i * 1_000_000).collect();
        let values: Vec<f64> = (0..n).map(|i| 50.0 + (i as f64 * 0.1).sin()).collect();

        group.throughput(Throughput::Elements(n as u64));

        group.bench_with_input(BenchmarkId::new("compress_timestamps", n), &n, |b, _| {
            b.iter(|| compress_timestamps(&timestamps));
        });

        group.bench_with_input(BenchmarkId::new("compress_values", n), &n, |b, _| {
            b.iter(|| compress_values(&values));
        });

        let compressed_ts = compress_timestamps(&timestamps);
        let compressed_vals = compress_values(&values);

        group.bench_with_input(BenchmarkId::new("decompress_timestamps", n), &n, |b, _| {
            b.iter(|| decompress_timestamps(&compressed_ts, n));
        });

        group.bench_with_input(BenchmarkId::new("decompress_values", n), &n, |b, _| {
            b.iter(|| decompress_values(&compressed_vals, n));
        });
    }

    group.finish();
}

fn bench_engine_write(c: &mut Criterion) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempdir().unwrap();

    let engine = rt.block_on(Engine::open(dir.path(), 10_000)).unwrap();

    let mut group = c.benchmark_group("engine");
    group.throughput(Throughput::Elements(1));

    group.bench_function("write_single_point", |b| {
        let mut ts = 0i64;
        b.iter(|| {
            rt.block_on(engine.write(
                "cpu.usage",
                DataPoint { timestamp: ts, value: 42.0 },
            )).unwrap();
            ts += 1;
        });
    });

    group.finish();
}

fn bench_engine_flush(c: &mut Criterion) {
    let rt = tokio::runtime::Runtime::new().unwrap();

    let mut group = c.benchmark_group("engine_flush");

    for &n in &[100usize, 1_000, 5_000] {
        group.throughput(Throughput::Elements(n as u64));

        group.bench_with_input(BenchmarkId::new("flush", n), &n, |b, &size| {
            b.iter(|| {
                let dir = tempdir().unwrap();
                let engine = rt.block_on(Engine::open(dir.path(), size + 1)).unwrap();

                for i in 0..size {
                    rt.block_on(engine.write(
                        "cpu.usage",
                        DataPoint { timestamp: i as i64, value: i as f64 },
                    )).unwrap();
                }

                rt.block_on(engine.flush()).unwrap();
            });
        });
    }

    group.finish();
}

fn bench_query(c: &mut Criterion) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempdir().unwrap();
    let engine = rt.block_on(Engine::open(dir.path(), 100_000)).unwrap();

    for i in 0..10_000i64 {
        rt.block_on(engine.write(
            "cpu.usage",
            DataPoint { timestamp: i, value: i as f64 * 0.1 },
        )).unwrap();
    }
    rt.block_on(engine.flush()).unwrap();

    let mut group = c.benchmark_group("query");
    group.throughput(Throughput::Elements(10_000));

    group.bench_function("full_range", |b| {
        b.iter(|| {
            rt.block_on(engine.query("cpu.usage", 0, 10_000)).unwrap()
        });
    });

    group.bench_function("partial_range", |b| {
        b.iter(|| {
            rt.block_on(engine.query("cpu.usage", 2_000, 5_000)).unwrap()
        });
    });

    group.finish();
}

criterion_group!(benches, bench_compression, bench_engine_write, bench_engine_flush, bench_query);
criterion_main!(benches);