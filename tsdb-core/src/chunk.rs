use std::io::{self, Write, Read};
use std::path::{Path, PathBuf};
use std::fs::{self, File};
use serde::{Serialize, Deserialize};
use crc32fast::Hasher;

pub const MAGIC: &[u8; 4] = b"TSDB";
pub const VERSION: u8 = 1;


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataPoint {
    pub timestamp: i64,
    pub value: f64,
}

#[derive(Debug, Clone)]
pub struct ChunkHeader {
    pub metric_name: String,
    pub start_time: i64,
    pub end_time: i64,
    pub point_count: u32,
    pub checksum: u32,
}

#[derive(Debug, Clone)]
pub struct Chunk {
    pub header: ChunkHeader,
    pub timestamps: Vec<i64>,
    pub values: Vec<f64>,
    pub file_path: PathBuf,
}

impl Chunk {
    pub fn new(
        metric_name: String,
        timestamps: Vec<i64>,
        values: Vec<f64>,
        file_path: PathBuf,
    ) -> Self {
        let start_time = timestamps.first().copied().unwrap_or(0);
        let end_time = timestamps.last().copied().unwrap_or(0);
        let point_count = timestamps.len() as u32;

        Self {
            header: ChunkHeader {
                metric_name,
                start_time,
                end_time,
                point_count,
                checksum: 0,
            },
            timestamps,
            values,
            file_path,
        }
    }

    pub fn write_to_disk(&mut self, compressed_timestamps: &[u8], compressed_values: &[u8]) -> io::Result<()> {
        let mut hasher = Hasher::new();
        hasher.update(compressed_timestamps);
        hasher.update(compressed_values);
        self.header.checksum = hasher.finalize();

        let mut file = File::create(&self.file_path)?;
        let mut buf = Vec::new();

        buf.extend_from_slice(MAGIC);
        buf.push(VERSION);

        let name_bytes = self.header.metric_name.as_bytes();
        buf.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        buf.extend_from_slice(name_bytes);

        buf.extend_from_slice(&self.header.start_time.to_le_bytes());
        buf.extend_from_slice(&self.header.end_time.to_le_bytes());
        buf.extend_from_slice(&self.header.point_count.to_le_bytes());
        buf.extend_from_slice(&self.header.checksum.to_le_bytes());

        buf.extend_from_slice(&(compressed_timestamps.len() as u32).to_le_bytes());
        buf.extend_from_slice(compressed_timestamps);

        buf.extend_from_slice(&(compressed_values.len() as u32).to_le_bytes());
        buf.extend_from_slice(compressed_values);

        file.write_all(&buf)?;
        file.flush()?;

        Ok(())
    }

    pub fn read_header(path: &Path) -> io::Result<ChunkHeader> {
        let mut file = File::open(path)?;
        let mut buf = Vec::new();
        file.read_to_end(&mut buf)?;

        let mut pos = 0;

        let magic = &buf[pos..pos + 4];
        if magic != MAGIC {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid magic number"));
        }
        pos += 4;

        let _version = buf[pos];
        pos += 1;

        let name_len = u16::from_le_bytes([buf[pos], buf[pos + 1]]) as usize;
        pos += 2;

        let metric_name = String::from_utf8(buf[pos..pos + name_len].to_vec())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        pos += name_len;

        let start_time = i64::from_le_bytes(buf[pos..pos + 8].try_into().unwrap());
        pos += 8;

        let end_time = i64::from_le_bytes(buf[pos..pos + 8].try_into().unwrap());
        pos += 8;

        let point_count = u32::from_le_bytes(buf[pos..pos + 4].try_into().unwrap());
        pos += 4;

        let checksum = u32::from_le_bytes(buf[pos..pos + 4].try_into().unwrap());

        Ok(ChunkHeader {
            metric_name,
            start_time,
            end_time,
            point_count,
            checksum,
        })
    }

    pub fn read_from_disk(path: &Path) -> io::Result<(ChunkHeader, Vec<u8>, Vec<u8>)> {
        let mut file = File::open(path)?;
        let mut buf = Vec::new();
        file.read_to_end(&mut buf)?;

        let mut pos = 0;

        if &buf[pos..pos + 4] != MAGIC {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid magic number"));
        }
        pos += 4;

        let _version = buf[pos];
        pos += 1;

        let name_len = u16::from_le_bytes([buf[pos], buf[pos + 1]]) as usize;
        pos += 2;

        let metric_name = String::from_utf8(buf[pos..pos + name_len].to_vec())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        pos += name_len;

        let start_time = i64::from_le_bytes(buf[pos..pos + 8].try_into().unwrap());
        pos += 8;

        let end_time = i64::from_le_bytes(buf[pos..pos + 8].try_into().unwrap());
        pos += 8;

        let point_count = u32::from_le_bytes(buf[pos..pos + 4].try_into().unwrap());
        pos += 4;

        let checksum = u32::from_le_bytes(buf[pos..pos + 4].try_into().unwrap());
        pos += 4;

        let ts_len = u32::from_le_bytes(buf[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        let compressed_timestamps = buf[pos..pos + ts_len].to_vec();
        pos += ts_len;

        let val_len = u32::from_le_bytes(buf[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        let compressed_values = buf[pos..pos + val_len].to_vec();

        let mut hasher = Hasher::new();
        hasher.update(&compressed_timestamps);
        hasher.update(&compressed_values);
        let computed = hasher.finalize();

        if computed != checksum {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "checksum mismatch — chunk corrupted"));
        }

        let header = ChunkHeader {
            metric_name,
            start_time,
            end_time,
            point_count,
            checksum,
        };

        Ok((header, compressed_timestamps, compressed_values))
    }
}

pub fn chunk_file_name(metric: &str, start_time: i64) -> String {
    let safe_metric = metric.replace('.', "_").replace('/', "_");
    format!("{}_{}.chunk", safe_metric, start_time)
}



