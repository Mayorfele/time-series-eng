use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tokio::sync::Mutex;
use tracing::{info, warn};
use crate::chunk::{DataPoint, Chunk, chunk_file_name};
use crate::compression::{compress_timestamps, compress_values};

pub struct WriteBuffer {
    data: Mutex<HashMap<String, Vec<DataPoint>>>,
    max_size: usize,
    data_dir: PathBuf,
}

impl WriteBuffer {
    pub fn new(data_dir: PathBuf, max_size: usize) -> Self {
        Self {
            data: Mutex::new(HashMap::new()),
            max_size,
            data_dir,
        }
    }

    pub async fn insert(&self, metric_name: &str, point: DataPoint) {
        let mut data = self.data.lock().await;
        let points = data.entry(metric_name.to_string()).or_default();
        points.push(point);
    }

    pub async fn size(&self) -> usize {
        let data = self.data.lock().await;
        data.values().map(|v| v.len()).sum()
    }

    pub async fn should_flush(&self) -> bool {
        self.size().await >= self.max_size
    }

    pub async fn flush(&self) -> std::io::Result<Vec<(String, PathBuf)>> {
        let mut data = self.data.lock().await;
        let mut flushed = Vec::new();

        for (metric_name, points) in data.iter_mut() {
            if points.is_empty() {
                continue;
            }

            points.sort_by_key(|p| p.timestamp);

            let timestamps: Vec<i64> = points.iter().map(|p| p.timestamp).collect();
            let values: Vec<f64> = points.iter().map(|p| p.value).collect();

            let start_time = timestamps[0];
            let file_name = chunk_file_name(metric_name, start_time);
            let file_path = self.data_dir.join(&file_name);

            let compressed_timestamps = compress_timestamps(&timestamps);
            let compressed_values = compress_values(&values);


            let mut chunk = Chunk::new(
                metric_name.clone(),
                timestamps,
                values,
                file_path.clone(),
            );

            chunk.write_to_disk(&compressed_timestamps, &compressed_values)?;

            info!(
                metric = %metric_name,
                points = points.len(),
                file = %file_name,
                "flushed chunk to disk"
            );

            flushed.push((metric_name.clone(), file_path));
            points.clear();
        }

        Ok(flushed)
    }

    pub async fn restore(&self, entries: Vec<crate::wal::WalEntry>) {
        let mut data = self.data.lock().await;
        for entry in entries {
            data.entry(entry.metric_name).or_default().push(entry.point);
        }
        warn!("write buffer restored from WAL — {} metrics recovered", data.len());
    }
}

