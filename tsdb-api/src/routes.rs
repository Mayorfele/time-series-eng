use std::sync::Arc;
use actix_web::{web, HttpResponse};
use prometheus::Encoder;
use serde::{Deserialize, Serialize};
use tsdb_core::chunk::DataPoint;
use tsdb_core::engine::Engine;
use tsdb_core::query::{aggregate, Aggregation};

#[derive(Deserialize)]
pub struct WriteBody {
    pub metric: String,
    pub timestamp: i64,
    pub value: f64,
}

#[derive(Deserialize)]
pub struct QueryParams {
    pub metric: String,
    pub start: i64,
    pub end: i64,
    pub step: Option<i64>,
    pub aggregation: Option<String>,
}

#[derive(Serialize)]
pub struct PointResponse {
    pub timestamp: i64,
    pub value: f64,
}

pub async fn write(
    engine: web::Data<Arc<Engine>>,
    body: web::Json<WriteBody>,
) -> HttpResponse {
    let point = DataPoint { timestamp: body.timestamp, value: body.value };
    match engine.write(&body.metric, point).await {
        Ok(_) => HttpResponse::Ok().finish(),
        Err(e) => {
            tracing::error!("write error: {}", e);
            HttpResponse::InternalServerError().finish()
        }
    }
}

pub async fn query(
    engine: web::Data<Arc<Engine>>,
    params: web::Query<QueryParams>,
) -> HttpResponse {
    match engine.query(&params.metric, params.start, params.end).await {
        Err(e) => {
            tracing::error!("query error: {}", e);
            HttpResponse::InternalServerError().finish()
        }
        Ok(points) => {
            let agg = match (&params.aggregation, &params.step) {
                (Some(agg_str), Some(step)) => {
                    let agg = match agg_str.as_str() {
                        "avg"   => Some(Aggregation::Avg),
                        "min"   => Some(Aggregation::Min),
                        "max"   => Some(Aggregation::Max),
                        "sum"   => Some(Aggregation::Sum),
                        "count" => Some(Aggregation::Count),
                        _       => None,
                    };
                    agg.map(|a| aggregate(&points, *step, &a))
                }
                _ => None,
            };

            let result: Vec<PointResponse> = agg
                .unwrap_or(points)
                .into_iter()
                .map(|p| PointResponse { timestamp: p.timestamp, value: p.value })
                .collect();

            HttpResponse::Ok().json(result)
        }
    }
}

pub async fn series(engine: web::Data<Arc<Engine>>) -> HttpResponse {
    let list = engine.metrics().await;
    HttpResponse::Ok().json(list)
}

pub async fn prometheus_metrics(engine: web::Data<Arc<Engine>>) -> HttpResponse {
    let encoder = prometheus::TextEncoder::new();
    let metric_families = engine.registry.gather();
    let mut buffer = Vec::new();

    if let Err(e) = encoder.encode(&metric_families, &mut buffer) {
        tracing::error!("prometheus encode error: {}", e);
        return HttpResponse::InternalServerError().finish();
    }

    HttpResponse::Ok()
        .content_type("text/plain; version=0.0.4")
        .body(buffer)
}

pub async fn flush(engine: web::Data<Arc<Engine>>) -> HttpResponse {
    match engine.flush().await {
        Ok(_) => HttpResponse::Ok().finish(),
        Err(e) => {
            tracing::error!("flush error: {}", e);
            HttpResponse::InternalServerError().finish()
        }
    }
}