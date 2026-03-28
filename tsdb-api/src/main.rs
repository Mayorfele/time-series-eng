mod routes;
mod simulator;

use std::path::PathBuf;
use actix_web::{web, App, HttpServer};
use tracing_subscriber::EnvFilter;
use tsdb_core::engine::Engine;

#[tokio::main]
async fn main() -> std::io::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let data_dir = PathBuf::from("./tsdb-data");
    let engine = Engine::open(&data_dir, 10).await?;

    tokio::spawn(simulator::run(engine.clone()));

    let engine_data = web::Data::new(engine);

    tracing::info!("tsdb-api listening on 0.0.0.0:8080");

    HttpServer::new(move || {
        App::new()
            .app_data(engine_data.clone())
            .route("/write",   web::post().to(routes::write))
            .route("/query",   web::get().to(routes::query))
            .route("/series",  web::get().to(routes::series))
            .route("/metrics", web::get().to(routes::prometheus_metrics))
            .route("/flush",   web::post().to(routes::flush))
    })
    .bind("0.0.0.0:8080")?
    .run()
    .await
}