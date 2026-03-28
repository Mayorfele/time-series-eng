use std::collections::HashMap;
use std::path::PathBuf;

use crate::index::ChunkIndex;

pub struct RetentionPolicy {
    rules: HashMap<String, i64>,
    default_max_age_ns: Option<i64>,
}

impl RetentionPolicy {
    pub fn new() -> Self {
        Self {
            rules: HashMap::new(),
            default_max_age_ns: None,
        }
    }

    pub fn with_default(mut self, max_age_ns: i64) -> Self {
        self.default_max_age_ns = Some(max_age_ns);
        self
    }

    pub fn set_rule(&mut self, metric_name: &str, max_age_ns: i64) {
        self.rules.insert(metric_name.to_string(), max_age_ns);
    }

    fn max_age_for(&self, metric: &str) -> Option<i64> {
        self.rules.get(metric).copied().or(self.default_max_age_ns)
    }

    pub fn apply(&self, index: &mut ChunkIndex, now_ns: i64) -> Vec<PathBuf> {
        let mut to_delete = Vec::new();

        for metric in index.metrics().iter().map(|s| s.to_string()).collect::<Vec<_>>() {
            let max_age = match self.max_age_for(&metric) {
                Some(age) => age,
                None => continue,
            };

            let cutoff = now_ns - max_age;

            let expired: Vec<PathBuf> = index
                .query(&metric, i64::MIN, cutoff - 1)
                .iter()
                .map(|m| m.file_path.clone())
                .collect();

            to_delete.extend(expired);
        }

        for path in &to_delete {
            index.remove(path);
            if let Err(e) = std::fs::remove_file(path) {
                tracing::warn!("failed to delete expired chunk {:?}: {}", path, e);
            } else {
                tracing::info!("deleted expired chunk {:?}", path);
            }
        }

        to_delete
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use crate::index::{ChunkIndex, ChunkMeta};

    fn meta(metric: &str, start: i64, end: i64, file: &str) -> ChunkMeta {
        ChunkMeta {
            metric_name: metric.to_string(),
            start_time: start,
            end_time: end,
            point_count: 5,
            file_path: PathBuf::from(file),
        }
    }

    #[test]
    fn test_per_metric_rule() {
        let mut index = ChunkIndex::new();
        index.register(meta("cpu.usage", 1000, 2000, "/tmp/cpu_1000.chunk"));
        index.register(meta("cpu.usage", 5000, 6000, "/tmp/cpu_5000.chunk"));
        index.register(meta("mem.usage", 1000, 2000, "/tmp/mem_1000.chunk"));

        let mut policy = RetentionPolicy::new();
        policy.set_rule("cpu.usage", 3000);

        let now = 6000;
        let deleted = policy.apply(&mut index, now);

        assert_eq!(deleted.len(), 1);
        assert_eq!(deleted[0], PathBuf::from("/tmp/cpu_1000.chunk"));
        assert_eq!(index.chunk_count("cpu.usage"), 1);
        assert_eq!(index.chunk_count("mem.usage"), 1);
    }

    #[test]
    fn test_default_retention_applies_to_unruled_metrics() {
        let mut index = ChunkIndex::new();
        index.register(meta("disk.io", 0, 1000, "/tmp/disk_0.chunk"));
        index.register(meta("disk.io", 9000, 10000, "/tmp/disk_9000.chunk"));

        let policy = RetentionPolicy::new().with_default(5000);

        let deleted = policy.apply(&mut index, 10000);

        assert_eq!(deleted.len(), 1);
        assert_eq!(index.chunk_count("disk.io"), 1);
    }

    #[test]
    fn test_no_rule_no_deletion() {
        let mut index = ChunkIndex::new();
        index.register(meta("cpu.usage", 0, 1000, "/tmp/cpu_0.chunk"));

        let policy = RetentionPolicy::new();
        let deleted = policy.apply(&mut index, 99999);

        assert!(deleted.is_empty());
        assert_eq!(index.chunk_count("cpu.usage"), 1);
    }

    #[test]
    fn test_nothing_expired() {
        let mut index = ChunkIndex::new();
        index.register(meta("cpu.usage", 9000, 10000, "/tmp/cpu_9000.chunk"));

        let mut policy = RetentionPolicy::new();
        policy.set_rule("cpu.usage", 5000);

        let deleted = policy.apply(&mut index, 10000);
        assert!(deleted.is_empty());
        assert_eq!(index.chunk_count("cpu.usage"), 1);
    }
}