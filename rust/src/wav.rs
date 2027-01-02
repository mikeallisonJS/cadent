//! Reads a RIFF/WAVE file as mono `f32`: 16-bit PCM or 32-bit float.

use std::path::Path;

pub struct Clip {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
}

pub fn read(path: &Path) -> Result<Clip, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(format!("{} is not a WAVE file", path.display()));
    }
    let (mut format, mut channels, mut rate, mut bits) = (1u16, 1u16, 16_000u32, 16u16);
    let mut offset = 12;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
        let body = &bytes[offset + 8..(offset + 8 + size).min(bytes.len())];
        if id == b"fmt " && body.len() >= 16 {
            format = u16::from_le_bytes([body[0], body[1]]);
            channels = u16::from_le_bytes([body[2], body[3]]).max(1);
            rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
            bits = u16::from_le_bytes([body[14], body[15]]);
        } else if id == b"data" {
            let frames: Vec<f32> = match (format, bits) {
                (1, 16) | (0xFFFE, 16) => body
                    .chunks_exact(2)
                    .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
                    .collect(),
                (3, 32) => body
                    .chunks_exact(4)
                    .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                    .collect(),
                _ => return Err(format!("{}: unsupported sample format", path.display())),
            };
            let samples = frames
                .chunks(channels as usize)
                .map(|f| f.iter().sum::<f32>() / f.len() as f32)
                .collect();
            return Ok(Clip {
                sample_rate: rate,
                samples,
            });
        }
        offset += 8 + size + (size & 1);
    }
    Err(format!("{} has no data chunk", path.display()))
}
