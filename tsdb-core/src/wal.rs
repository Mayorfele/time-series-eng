use std::fs::{File, OpenOptions};
use std::io::{self, Write, Read, BufWriter};
use std::path::{Path, PathBuf};
use crc32fast::Hasher;
use serde::{Deserialize, Serialize};
use crate::chunk::DataPoint;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct WalEntry {
    pub metric_name: String,
    pub point: DataPoint,
}

impl DataPoint {
    pub fn serialize(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(16);
        buf.extend_from_slice(&self.timestamp.to_le_bytes());
        buf.extend_from_slice(&self.value.to_le_bytes());
        buf
    }

    pub fn deserialize(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 16 {
            return None;
        }
        let timestamp = i64::from_le_bytes(bytes[0..8].try_into().ok()?);
        let value = f64::from_le_bytes(bytes[8..16].try_into().ok()?);
        Some(DataPoint { timestamp, value })
    }
}

pub struct Wal {
    path: PathBuf,
    writer: BufWriter<File>,
}

impl Wal {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;

        Ok(Self {
            path: path.to_path_buf(),
            writer: BufWriter::new(file),
        })
    }

    pub fn append(&mut self, metric_name: &str, point: &DataPoint) -> io::Result<()> {
        let metric_bytes = metric_name.as_bytes();
        let point_bytes = point.serialize();

        let mut payload = Vec::new();
        payload.extend_from_slice(&(metric_bytes.len() as u16).to_le_bytes());
        payload.extend_from_slice(metric_bytes);
        payload.extend_from_slice(&point_bytes);

        let mut hasher = Hasher::new();
        hasher.update(&payload);
        let checksum = hasher.finalize();

        let length = payload.len() as u32;
        self.writer.write_all(&length.to_le_bytes())?;
        self.writer.write_all(&checksum.to_le_bytes())?;
        self.writer.write_all(&payload)?;
        self.writer.flush()?;

        Ok(())
    }

    pub fn replay(path: &Path) -> io::Result<Vec<WalEntry>> {
        if !path.exists() {
            return Ok(Vec::new());
        }

        let mut file = File::open(path)?;
        let mut buf = Vec::new();
        file.read_to_end(&mut buf)?;

        if buf.is_empty() {
        return Ok(Vec::new());
        }

        let mut entries = Vec::new();
        let mut pos = 0;

        while pos + 8 <= buf.len() {
            let length = u32::from_le_bytes(buf[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;

            let stored_checksum = u32::from_le_bytes(buf[pos..pos + 4].try_into().unwrap());
            pos += 4;

            if pos + length > buf.len() {
                tracing::warn!("WAL truncated at pos {} — likely crashed mid-write, stopping replay", pos);
                break;
            }

            let payload = &buf[pos..pos + length];
            pos += length;

            let mut hasher = Hasher::new();
            hasher.update(payload);
            let computed = hasher.finalize();

            if computed != stored_checksum {
                tracing::warn!("WAL entry checksum mismatch — skipping corrupt entry");
                continue;
            }

            let mut cursor = 0;

            if payload.len() < 2 {
                tracing::warn!("WAL entry payload too short — skipping");
                continue;
            }

            let name_len = u16::from_le_bytes(payload[cursor..cursor + 2].try_into().unwrap()) as usize;
            cursor += 2;

            let metric_name = String::from_utf8(payload[cursor..cursor + name_len].to_vec())
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            cursor += name_len;

            if let Some(point) = DataPoint::deserialize(&payload[cursor..]) {
                entries.push(WalEntry { metric_name, point });
            }
        }

        tracing::info!("WAL replay complete — {} entries recovered", entries.len());
        Ok(entries)
    }

    pub fn rotate(&self) -> io::Result<()> {
        std::fs::remove_file(&self.path)?;
        tracing::info!("WAL rotated — old log deleted");
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

