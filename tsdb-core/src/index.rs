use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::fs;

use crate::chunk::{Chunk, ChunkHeader};

#[derive(Debug, Clone)]
pub struct ChunkMeta {
    pub metric_name: String,
    pub start_time: i64,
    pub end_time: i64,
    pub point_count: u32,
    pub file_path: PathBuf,
}

impl ChunkMeta {
    pub fn from_header(header: ChunkHeader, file_path: PathBuf) -> Self {
        Self {
            metric_name: header.metric_name,
            start_time: header.start_time,
            end_time: header.end_time,
            point_count: header.point_count,
            file_path,
        }
    }

    pub fn overlaps(&self, query_start: i64, query_end: i64) -> bool {
        self.start_time <= query_end && self.end_time >= query_start
    }
}

pub struct ChunkIndex {
    entries: HashMap<String, Vec<ChunkMeta>>,
}

impl ChunkIndex {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }

    pub fn register(&mut self, meta: ChunkMeta) {
        let list = self.entries.entry(meta.metric_name.clone()).or_default();
        list.push(meta);
        list.sort_unstable_by_key(|m| m.start_time);
    }

    pub fn remove(&mut self, file_path: &Path) {
        for list in self.entries.values_mut() {
            list.retain(|m| m.file_path != file_path);
        }
        self.entries.retain(|_, v| !v.is_empty());
    }

    pub fn query(&self, metric: &str, start: i64, end: i64) -> Vec<&ChunkMeta> {
        match self.entries.get(metric) {
            None => vec![],
            Some(list) => list.iter().filter(|m| m.overlaps(start, end)).collect(),
        }
    }

    pub fn metrics(&self) -> Vec<&str> {
        self.entries.keys().map(String::as_str).collect()
    }

    pub fn chunk_count(&self, metric: &str) -> usize {
        self.entries.get(metric).map_or(0, |v| v.len())
    }

    pub fn total_chunks(&self) -> usize {
        self.entries.values().map(|v| v.len()).sum()
    }

    pub fn build_from_dir(dir: &Path) -> std::io::Result<Self> {
        let mut index = Self::new();

        if !dir.exists() {
            return Ok(index);
        }

        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();

            if path.extension().and_then(|e| e.to_str()) != Some("chunk") {
                continue;
            }

            match Chunk::read_header(&path) {
                Ok(header) => index.register(ChunkMeta::from_header(header, path)),
                Err(e) => tracing::warn!("skipping {:?}: {}", path.file_name().unwrap_or_default(), e),
            }
        }

        tracing::info!("index rebuilt — {} metrics, {} chunks", index.entries.len(), index.total_chunks());

        Ok(index)
    }
}

