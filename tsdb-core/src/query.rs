use crate::chunk::DataPoint;

#[derive(Debug, Clone)]
pub enum Aggregation {
    Avg,
    Min,
    Max,
    Sum,
    Count,
}

pub fn aggregate(points: &[DataPoint], step: i64, agg: &Aggregation) -> Vec<DataPoint> {
    if points.is_empty() {
        return Vec::new();
    }

    let start = points.first().unwrap().timestamp;
    let end = points.last().unwrap().timestamp;

    let mut result = Vec::new();
    let mut bucket_start = start;

    while bucket_start <= end {
        let bucket_end = bucket_start + step;

        let bucket: Vec<f64> = points
            .iter()
            .filter(|p| p.timestamp >= bucket_start && p.timestamp < bucket_end)
            .map(|p| p.value)
            .collect();

        if !bucket.is_empty() {
            let value = match agg {
                Aggregation::Avg => bucket.iter().sum::<f64>() / bucket.len() as f64,
                Aggregation::Min => bucket.iter().cloned().fold(f64::INFINITY, f64::min),
                Aggregation::Max => bucket.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
                Aggregation::Sum => bucket.iter().sum(),
                Aggregation::Count => bucket.len() as f64,
            };

            result.push(DataPoint { timestamp: bucket_start, value });
        }

        bucket_start = bucket_end;
    }

    result
}


