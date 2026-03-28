pub struct BitWriter {
    buf: Vec<u8>,
    current_byte: u8,
    bits_written: u8,
}

impl BitWriter {
    pub fn new() -> Self {
        Self {
            buf: Vec::new(),
            current_byte: 0,
            bits_written: 0,
        }
    }

    pub fn write_bit(&mut self, bit: bool) {
        if bit {
            self.current_byte |= 1 << (7 - self.bits_written);
        }
        self.bits_written += 1;
        if self.bits_written == 8 {
            self.buf.push(self.current_byte);
            self.current_byte = 0;
            self.bits_written = 0;
        }
    }

    pub fn write_bits(&mut self, value: u64, num_bits: u8) {
        for i in (0..num_bits).rev() {
            self.write_bit((value >> i) & 1 == 1);
        }
    }

    pub fn finish(mut self) -> Vec<u8> {
        if self.bits_written > 0 {
            self.buf.push(self.current_byte);
        }
        self.buf
    }
}

pub struct BitReader<'a> {
    buf: &'a [u8],
    byte_pos: usize,
    bit_pos: u8,
}

impl<'a> BitReader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, byte_pos: 0, bit_pos: 0 }
    }

    pub fn read_bit(&mut self) -> Option<bool> {
        if self.byte_pos >= self.buf.len() {
            return None;
        }
        let bit = (self.buf[self.byte_pos] >> (7 - self.bit_pos)) & 1 == 1;
        self.bit_pos += 1;
        if self.bit_pos == 8 {
            self.byte_pos += 1;
            self.bit_pos = 0;
        }
        Some(bit)
    }

    pub fn read_bits(&mut self, num_bits: u8) -> Option<u64> {
        let mut value = 0u64;
        for _ in 0..num_bits {
            value = (value << 1) | (self.read_bit()? as u64);
        }
        Some(value)
    }
}

fn encode_zigzag(n: i64) -> u64 {
    ((n << 1) ^ (n >> 63)) as u64
}

fn decode_zigzag(n: u64) -> i64 {
    ((n >> 1) as i64) ^ (-((n & 1) as i64))
}

pub fn compress_timestamps(timestamps: &[i64]) -> Vec<u8> {
    if timestamps.is_empty() {
        return Vec::new();
    }

    let mut writer = BitWriter::new();

    writer.write_bits(timestamps[0] as u64, 64);

    if timestamps.len() == 1 {
        return writer.finish();
    }

    let first_delta = timestamps[1] - timestamps[0];
    writer.write_bits(encode_zigzag(first_delta), 64);

    let mut prev_delta = first_delta;

    for i in 2..timestamps.len() {
        let delta = timestamps[i] - timestamps[i - 1];
        let dod = delta - prev_delta;

        let zz = encode_zigzag(dod);

        if dod == 0 {
            writer.write_bit(false);
        } else if zz < (1 << 7) {
            writer.write_bit(true);
            writer.write_bit(false);
            writer.write_bits(zz, 8);
        } else if zz < (1 << 15) {
            writer.write_bit(true);
            writer.write_bit(true);
            writer.write_bit(false);
            writer.write_bits(zz, 16);
        } else {
            writer.write_bit(true);
            writer.write_bit(true);
            writer.write_bit(true);
            writer.write_bits(zz, 64);
        }

        prev_delta = delta;
    }

    writer.finish()
}

pub fn decompress_timestamps(data: &[u8], count: usize) -> Vec<i64> {
    if data.is_empty() || count == 0 {
        return Vec::new();
    }

    let mut reader = BitReader::new(data);
    let mut timestamps = Vec::with_capacity(count);

    let first = reader.read_bits(64).unwrap_or(0) as i64;
    timestamps.push(first);

    if count == 1 {
        return timestamps;
    }

    let first_delta = decode_zigzag(reader.read_bits(64).unwrap_or(0));
    timestamps.push(first + first_delta);

    let mut prev_delta = first_delta;

    for _ in 2..count {
        let dod = if !reader.read_bit().unwrap_or(false) {
            0i64
        } else if !reader.read_bit().unwrap_or(false) {
            decode_zigzag(reader.read_bits(8).unwrap_or(0))
        } else if !reader.read_bit().unwrap_or(false) {
            decode_zigzag(reader.read_bits(16).unwrap_or(0))
        } else {
            decode_zigzag(reader.read_bits(64).unwrap_or(0))
        };

        let delta = prev_delta + dod;
        let next = timestamps.last().unwrap() + delta;
        timestamps.push(next);
        prev_delta = delta;
    }

    timestamps
}

pub fn compress_values(values: &[f64]) -> Vec<u8> {
    if values.is_empty() {
        return Vec::new();
    }

    let mut writer = BitWriter::new();
    let mut prev_bits = values[0].to_bits();

    writer.write_bits(prev_bits, 64);

    let mut prev_leading = 0u8;
    let mut prev_trailing = 0u8;

    for &value in &values[1..] {
        let curr_bits = value.to_bits();
        let xor = prev_bits ^ curr_bits;

        if xor == 0 {
            writer.write_bit(false);
        } else {
            writer.write_bit(true);

            let leading = xor.leading_zeros() as u8;
            let trailing = xor.trailing_zeros() as u8;
            let meaningful = 64 - leading - trailing;

            if leading >= prev_leading
                && trailing >= prev_trailing
                && prev_leading > 0
            {
                writer.write_bit(false);
                let meaningful_prev = 64 - prev_leading - prev_trailing;
                writer.write_bits(xor >> prev_trailing as u64, meaningful_prev);
            } else {
                writer.write_bit(true);
                writer.write_bits(leading as u64, 5);
                writer.write_bits(meaningful as u64, 6);
                writer.write_bits(xor >> trailing as u64, meaningful);
                prev_leading = leading;
                prev_trailing = trailing;
            }
        }

        prev_bits = curr_bits;
    }

    writer.finish()
}

pub fn decompress_values(data: &[u8], count: usize) -> Vec<f64> {
    if data.is_empty() || count == 0 {
        return Vec::new();
    }

    let mut reader = BitReader::new(data);
    let mut values = Vec::with_capacity(count);

    let first_bits = reader.read_bits(64).unwrap_or(0);
    values.push(f64::from_bits(first_bits));

    let mut prev_bits = first_bits;
    let mut prev_leading = 0u8;
    let mut prev_trailing = 0u8;

    for _ in 1..count {
        let curr_bits = if !reader.read_bit().unwrap_or(false) {
            prev_bits
        } else if !reader.read_bit().unwrap_or(false) {
            let meaningful = 64 - prev_leading - prev_trailing;
            let xor = reader.read_bits(meaningful).unwrap_or(0) << prev_trailing;
            prev_bits ^ xor
        } else {
            let leading = reader.read_bits(5).unwrap_or(0) as u8;
            let meaningful = reader.read_bits(6).unwrap_or(0) as u8;
            let trailing = 64 - leading - meaningful;
            let xor = reader.read_bits(meaningful).unwrap_or(0) << trailing;
            prev_leading = leading;
            prev_trailing = trailing;
            prev_bits ^ xor
        };

        values.push(f64::from_bits(curr_bits));
        prev_bits = curr_bits;
    }

    values
}

pub fn compression_ratio(original_count: usize, compressed_bytes: usize) -> f64 {
    let original_bytes = original_count * 8;
    original_bytes as f64 / compressed_bytes as f64
}

