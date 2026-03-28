use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;
use prometheus::Registry;

use crate::buffer::WriteBuffer;
use crate::chunk::{Chunk, DataPoint};
use crate::compression::{decompress_timestamps, decompress_values};
use crate::index::{ChunkIndex, ChunkMeta};
use crate::metrics::Metrics;
use crate::wal::Wal;

pub struct Engine {
    wal: Mutex<Wal>,
    buffer: WriteBuffer,
    index: Mutex<ChunkIndex>,
    data_dir: PathBuf,
    pub metrics: Metrics,
    pub registry: Registry,
}

impl Engine {
    pub async fn open(data_dir: &Path, buffer_capacity: usize) -> std::io::Result<Arc<Self>> {
        std::fs::create_dir_all(data_dir)?;

        let wal_path = data_dir.join("current.wal");
        let wal = Wal::open(&wal_path)?;
        let index = ChunkIndex::build_from_dir(data_dir)?;
        let buffer = WriteBuffer::new(data_dir.to_path_buf(), buffer_capacity);

        let entries = Wal::replay(&wal_path)?;
        if !entries.is_empty() {
            buffer.restore(entries).await;
        }

        let registry = Registry::new();
        let metrics = Metrics::new(&registry);

        metrics.active_metrics.set(index.metrics().len() as i64);
        metrics.active_chunks.set(index.total_chunks() as i64);

        tracing::info!(data_dir = %data_dir.display(), buffer_capacity, "engine opened");

        Ok(Arc::new(Self {
            wal: Mutex::new(wal),
            buffer,
            index: Mutex::new(index),
            data_dir: data_dir.to_path_buf(),
            metrics,
            registry,
        }))
    }

    pub async fn write(&self, metric_name: &str, point: DataPoint) -> std::io::Result<()> {
        let timer = self.metrics.write_duration.start_timer();

        {
            let mut wal = self.wal.lock().await;
            wal.append(metric_name, &point)?;
        }

        self.buffer.insert(metric_name, point).await;
        self.metrics.points_written.inc();

        if self.buffer.should_flush().await {
            self.flush().await?;
        }

        timer.observe_duration();
        Ok(())
    }

    pub async fn flush(&self) -> std::io::Result<()> {
        let timer = self.metrics.flush_duration.start_timer();
        let flushed = self.buffer.flush().await?;

        if flushed.is_empty() {
            timer.observe_duration();
            return Ok(());
        }

        let mut index = self.index.lock().await;

        for (_, file_path) in &flushed {
            match Chunk::read_header(file_path) {
                Ok(header) => {
                    let file_size = std::fs::metadata(file_path).map(|m| m.len()).unwrap_or(0);
                    self.metrics.bytes_written.inc_by(file_size);
                    index.register(ChunkMeta::from_header(header, file_path.clone()));
                }
                Err(e) => tracing::warn!("could not index flushed chunk {:?}: {}", file_path, e),
            }
        }

        self.metrics.chunks_flushed.inc_by(flushed.len() as u64);
        self.metrics.active_metrics.set(index.metrics().len() as i64);
        self.metrics.active_chunks.set(index.total_chunks() as i64);

        drop(index);

        {
            let wal = self.wal.lock().await;
            wal.rotate()?;
        }

        let new_wal = Wal::open(&self.data_dir.join("current.wal"))?;
        *self.wal.lock().await = new_wal;

        tracing::info!("flushed {} chunks, WAL rotated", flushed.len());
        timer.observe_duration();
        Ok(())
    }

    pub async fn query(&self, metric_name: &str, start: i64, end: i64) -> std::io::Result<Vec<DataPoint>> {
        let timer = self.metrics.query_duration.start_timer();
        self.metrics.queries_total.inc();

        let chunk_paths: Vec<(PathBuf, u32)> = {
            let index = self.index.lock().await;
            index
                .query(metric_name, start, end)
                .iter()
                .map(|m| (m.file_path.clone(), m.point_count))
                .collect()
        };

        let mut results = Vec::new();

        for (path, point_count) in chunk_paths {
            let (_, compressed_ts, compressed_vals) = Chunk::read_from_disk(&path)?;
            let timestamps = decompress_timestamps(&compressed_ts, point_count as usize);
            let values = decompress_values(&compressed_vals, point_count as usize);

            for (ts, val) in timestamps.into_iter().zip(values.into_iter()) {
                if ts >= start && ts <= end {
                    results.push(DataPoint { timestamp: ts, value: val });
                }
            }
        }

        results.sort_by_key(|p| p.timestamp);
        timer.observe_duration();
        Ok(results)
    }

    pub async fn metrics(&self) -> Vec<String> {
        let index = self.index.lock().await;
        index.metrics().iter().map(|s| s.to_string()).collect()
    }
}