use std::io::{Error, Read, Result, Write};

use app_kernel::BATCH_LIMIT;

pub const HELLO: u8 = 0;
pub const LOAD: u8 = 1;
pub const TURN: u8 = 2;
pub const STOP: u8 = 3;
pub const BYE: u8 = 4;

pub const PIECE: u8 = 10;
pub const ANSWER: u8 = 11;
pub const GONE: u8 = 12;
pub const LOG: u8 = 13;
pub const ENDED: u8 = 14;
pub const OPENED: u8 = 15;

pub const HOST: u8 = 20;

pub const OVERSIZE: u8 = 255;
pub const LIMIT: usize = BATCH_LIMIT;

#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    pub op: u8,
    pub copy: u32,
    pub bytes: Vec<u8>,
}

impl Frame {
    pub fn new(op: u8, copy: u32, bytes: Vec<u8>) -> Self {
        Self { op, copy, bytes }
    }

    pub fn write(&self, out: &mut impl Write) -> Result<()> {
        let size = u32::try_from(self.bytes.len()).map_err(Error::other)?;
        let mut head = [0_u8; 9];
        head[0] = self.op;
        head[1..5].copy_from_slice(&self.copy.to_le_bytes());
        head[5..9].copy_from_slice(&size.to_le_bytes());
        out.write_all(&head)?;
        out.write_all(&self.bytes)?;
        out.flush()
    }

    pub fn read(input: &mut impl Read) -> Result<Self> {
        let mut head = [0_u8; 9];
        input.read_exact(&mut head)?;
        let copy = u32::from_le_bytes([head[1], head[2], head[3], head[4]]);
        let size = u32::from_le_bytes([head[5], head[6], head[7], head[8]]);
        if size as usize > LIMIT + 4 {
            let skipped = std::io::copy(&mut input.take(u64::from(size)), &mut std::io::sink())?;
            if skipped < u64::from(size) {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            return Ok(Self::new(OVERSIZE, copy, size.to_le_bytes().to_vec()));
        }
        let mut bytes = vec![0_u8; size as usize];
        input.read_exact(&mut bytes)?;
        Ok(Self::new(head[0], copy, bytes))
    }

    pub fn oversize(&self, what: &str) -> String {
        let size = self
            .bytes
            .first_chunk()
            .map_or(0, |size| u32::from_le_bytes(*size));
        format!("{what} has {size} bytes, the limit is {LIMIT}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_survive_the_pipe_and_a_too_large_one_is_skipped_whole() {
        let mut pipe = Vec::new();
        Frame::new(TURN, 7, b"[1]".to_vec())
            .write(&mut pipe)
            .unwrap();
        Frame::new(ANSWER, 8, vec![1; LIMIT + 5])
            .write(&mut pipe)
            .unwrap();
        Frame::new(STOP, 9, Vec::new()).write(&mut pipe).unwrap();
        let mut input = pipe.as_slice();
        assert_eq!(
            Frame::read(&mut input).unwrap(),
            Frame::new(TURN, 7, b"[1]".to_vec())
        );
        let large = Frame::read(&mut input).unwrap();
        assert_eq!((large.op, large.copy), (OVERSIZE, 8));
        assert_eq!(
            large.oversize("it"),
            "it has 4194309 bytes, the limit is 4194304"
        );
        assert_eq!(
            Frame::read(&mut input).unwrap(),
            Frame::new(STOP, 9, Vec::new())
        );
        assert!(Frame::read(&mut input).is_err());
    }

    #[test]
    fn a_cut_frame_is_an_error() {
        let mut pipe = Vec::new();
        Frame::new(TURN, 7, vec![0; 20]).write(&mut pipe).unwrap();
        assert!(Frame::read(&mut &pipe[..15]).is_err());
        let mut huge = vec![ANSWER, 1, 0, 0, 0];
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        huge.extend_from_slice(&[0; 100]);
        assert!(Frame::read(&mut huge.as_slice()).is_err());
    }
}
