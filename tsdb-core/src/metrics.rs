use prometheus::{Registry, IntCounter, IntGauge, Histogram, HistogramOpts, Opts, register_int_counter_with_registry, register_int_gauge_with_registry, register_histogram_with_registry};

pub struct Metrics {
    pub points_written: IntCounter,
    pub chunks_flushed: IntCounter,
    pub bytes_written: IntCounter,
    pub queries_total: IntCounter,
    pub active_metrics: IntGauge,
    pub active_chunks: IntGauge,
    pub write_duration: Histogram,
    pub query_duration: Histogram,
    pub flush_duration: Histogram,
}

impl Metrics {
    pub fn new(registry: &Registry) -> Self {
        let points_written = register_int_counter_with_registry!(
            Opts::new("tsdb_points_written_total", "Total number of data points written"),
            registry
        ).unwrap();

        let chunks_flushed = register_int_counter_with_registry!(
            Opts::new("tsdb_chunks_flushed_total", "Total number of chunks flushed to disk"),
            registry
        ).unwrap();

        let bytes_written = register_int_counter_with_registry!(
            Opts::new("tsdb_bytes_written_total", "Total bytes written to disk"),
            registry
        ).unwrap();

        let queries_total = register_int_counter_with_registry!(
            Opts::new("tsdb_queries_total", "Total number of queries executed"),
            registry
        ).unwrap();

        let active_metrics = register_int_gauge_with_registry!(
            Opts::new("tsdb_active_metrics", "Number of distinct metrics in the index"),
            registry
        ).unwrap();

        let active_chunks = register_int_gauge_with_registry!(
            Opts::new("tsdb_active_chunks", "Total number of chunks in the index"),
            registry
        ).unwrap();

        let write_duration = register_histogram_with_registry!(
            HistogramOpts::new("tsdb_write_duration_seconds", "Time spent on write operations")
                .buckets(vec![0.000_001, 0.000_01, 0.000_1, 0.001, 0.01]),
            registry
        ).unwrap();

        let query_duration = register_histogram_with_registry!(
            HistogramOpts::new("tsdb_query_duration_seconds", "Time spent on query operations")
                .buckets(vec![0.000_1, 0.001, 0.005, 0.01, 0.05, 0.1]),
            registry
        ).unwrap();

        let flush_duration = register_histogram_with_registry!(
            HistogramOpts::new("tsdb_flush_duration_seconds", "Time spent on flush operations")
                .buckets(vec![0.001, 0.005, 0.01, 0.05, 0.1, 0.5]),
            registry
        ).unwrap();

        Self {
            points_written,
            chunks_flushed,
            bytes_written,
            queries_total,
            active_metrics,
            active_chunks,
            write_duration,
            query_duration,
            flush_duration,
        }
    }
}