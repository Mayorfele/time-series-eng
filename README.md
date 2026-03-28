# tsdb

A time-series storage engine written in Rust. Columnar chunk storage with Gorilla compression, WAL-backed write buffer, in-memory chunk index, and an HTTP query layer.

## Architecture

```
tsdb/
├── tsdb-core/   # storage engine
└── tsdb-api/    # HTTP layer + CPU simulator
```

## Endpoints

```
POST /write          { metric, timestamp, value }
GET  /query          ?metric=&start=&end=[&step=&aggregation=avg|min|max|sum|count]
GET  /series         list of known metric names
GET  /metrics        Prometheus text format
POST /flush          force buffer flush
```

Timestamps are nanoseconds since Unix epoch.

## Compression

Timestamps use delta-of-delta encoding — evenly-spaced series approach single-bit-per-sample. Values use XOR with leading/trailing zero suppression. Decompression requires `point_count` from the chunk header.

Benchmark results on a 4-core machine:

| Operation | Throughput |
|---|---|
| compress timestamps | ~475 Melem/s |
| compress values | ~3 Melem/s |
| decompress timestamps | ~229 Melem/s |
| decompress values | ~13 Melem/s |
| engine write | ~734K points/s |
| engine flush (5K batch) | ~503K points/s |
| query (10K points) | ~8.1M points/s |

## Storage Format

Each `.chunk` file:

```
[MAGIC 4B][VERSION 1B][name_len 2B][metric_name][start_time 8B][end_time 8B]
[point_count 4B][checksum 4B][ts_len 4B][compressed_timestamps][val_len 4B][compressed_values]
```

Checksum covers compressed payload only. Corruption is detected on read.

## Retention

```rust
let mut policy = RetentionPolicy::new().with_default(seven_days_ns);
policy.set_rule("raw.sensor", one_day_ns);
policy.apply(&mut index, now_ns);
```

## Running

```bash
cargo run -p tsdb-api
```

Data directory defaults to `./tsdb-data`. Buffer flushes at 10 points by default — adjust in `main.rs`.

```bash
# query last 30 seconds
curl "http://localhost:8080/query?metric=cpu.usage&start=$(date -d '30 seconds ago' +%s%N)&end=$(date +%s%N)"

# with aggregation
curl "http://localhost:8080/query?metric=cpu.usage&start=...&end=...&aggregation=avg&step=1000000000"

# Prometheus metrics
curl http://localhost:8080/metrics
```

## Running Tests

```bash
cargo test -p tsdb-core
```

## Benchmarks

```bash
cargo bench -p tsdb-core
```

HTML reports written to `tsdb-core/target/criterion`.