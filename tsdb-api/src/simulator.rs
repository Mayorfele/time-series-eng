use std::sync::Arc;
use sysinfo::System;
use tokio::time::{interval, Duration};
use tsdb_core::chunk::DataPoint;
use tsdb_core::engine::Engine;

pub async fn run(engine: Arc<Engine>) {
    let mut sys = System::new_all();
    let mut ticker = interval(Duration::from_secs(1));

    loop {
        ticker.tick().await;
        sys.refresh_cpu();

        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as i64;

        for (i, cpu) in sys.cpus().iter().enumerate() {
            let metric = format!("cpu.core.{}", i);
            let point = DataPoint { timestamp, value: cpu.cpu_usage() as f64 };

            if let Err(e) = engine.write(&metric, point).await {
                tracing::warn!("simulator write error on {}: {}", metric, e);
            }
        }

        let total: f64 = sys.cpus().iter().map(|c| c.cpu_usage() as f64).sum::<f64>()
            / sys.cpus().len() as f64;

        if let Err(e) = engine.write("cpu.usage", DataPoint { timestamp, value: total }).await {
            tracing::warn!("simulator write error on cpu.usage: {}", e);
        }
    }
}