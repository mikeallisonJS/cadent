//! The worker's wire format: a length-prefixed JSON frame per message, and the
//! samples of a `Run` as raw little-endian `f32` after its frame.

use super::{Landed, Rung};
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    Load { model: String, rung: Rung, threads: u32 },
    WarmUp { seconds: Vec<u32> },
    Run { samples: usize, vocabulary: Vec<String> },
    Unload,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Reply {
    Loaded { landed: Landed, ms: u64 },
    Warm { ms: Vec<u64> },
    Text { text: String, ms: u64 },
    Failed { error: String },
}

const MAX_FRAME: usize = 1 << 20;

pub fn write_frame<T: Serialize>(out: &mut impl Write, message: &T) -> io::Result<()> {
    let body = serde_json::to_vec(message)?;
    out.write_all(&(body.len() as u32).to_le_bytes())?;
    out.write_all(&body)?;
    out.flush()
}

pub fn read_frame<T: for<'de> Deserialize<'de>>(input: &mut impl Read) -> io::Result<T> {
    let mut len = [0u8; 4];
    input.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too large"));
    }
    let mut body = vec![0u8; len];
    input.read_exact(&mut body)?;
    serde_json::from_slice(&body).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn write_samples(out: &mut impl Write, pcm: &[f32]) -> io::Result<()> {
    let mut bytes = Vec::with_capacity(pcm.len() * 4);
    for sample in pcm {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    out.write_all(&bytes)?;
    out.flush()
}

pub fn read_samples(input: &mut impl Read, count: usize) -> io::Result<Vec<f32>> {
    let mut bytes = vec![0u8; count * 4];
    input.read_exact(&mut bytes)?;
    Ok(bytes
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_and_its_samples_survive_the_pipe() {
        let mut pipe = Vec::new();
        write_frame(
            &mut pipe,
            &Request::Run {
                samples: 3,
                vocabulary: vec!["Cadent".into()],
            },
        )
        .unwrap();
        write_samples(&mut pipe, &[0.0, -1.0, 0.5]).unwrap();
        let mut reader = pipe.as_slice();
        match read_frame::<Request>(&mut reader).unwrap() {
            Request::Run { samples, vocabulary } => {
                assert_eq!(vocabulary, vec!["Cadent".to_string()]);
                assert_eq!(read_samples(&mut reader, samples).unwrap(), vec![0.0, -1.0, 0.5]);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn a_closed_pipe_is_an_error_not_a_message() {
        assert!(read_frame::<Request>(&mut [0u8; 2].as_slice()).is_err());
    }
}
