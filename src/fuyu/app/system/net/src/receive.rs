use app_system_base::{Error, Result};
use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_system_net::net::{Chunk, MAX_LINE, Receive};

pub struct Cutter {
    how: Receive,
    held: Vec<u8>,
}

impl Cutter {
    pub fn new(how: Receive) -> Self {
        Self {
            how,
            held: Vec::new(),
        }
    }

    pub fn push(&mut self, data: &[u8]) -> Result<Vec<Chunk>> {
        match self.how {
            Receive::Base64 => Ok(vec![Chunk::Bytes {
                data: STANDARD.encode(data),
            }]),
            Receive::Text => {
                self.held.extend_from_slice(data);
                let ready = self.held.len() - unfinished(&self.held);
                if ready == 0 {
                    return Ok(Vec::new());
                }
                let text = String::from_utf8_lossy(&self.held[..ready]).into_owned();
                self.held.drain(..ready);
                Ok(vec![Chunk::Text { text }])
            }
            Receive::Lines => {
                self.held.extend_from_slice(data);
                let mut lines = Vec::new();
                let mut start = 0;
                while let Some(at) = self.held[start..].iter().position(|byte| *byte == b'\n') {
                    lines.push(line(&self.held[start..start + at]));
                    start += at + 1;
                }
                self.held.drain(..start);
                if self.held.len() > MAX_LINE {
                    return Err(Error::failed("the response has a line that is too long"));
                }
                Ok(lines)
            }
        }
    }

    pub fn finish(self) -> Option<Chunk> {
        if self.held.is_empty() {
            return None;
        }
        match self.how {
            Receive::Lines => Some(line(&self.held)),
            _ => Some(Chunk::Text {
                text: String::from_utf8_lossy(&self.held).into_owned(),
            }),
        }
    }
}

fn line(bytes: &[u8]) -> Chunk {
    let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
    Chunk::Line {
        line: String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn unfinished(bytes: &[u8]) -> usize {
    for back in 1..=bytes.len().min(3) {
        let byte = bytes[bytes.len() - back];
        if byte & 0b1100_0000 == 0b1000_0000 {
            continue;
        }
        let needed = match byte {
            0xc0..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf7 => 4,
            _ => 1,
        };
        return if needed > back { back } else { 0 };
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(chunks: Vec<Chunk>) -> Vec<String> {
        chunks
            .into_iter()
            .map(|chunk| match chunk {
                Chunk::Text { text } => text,
                Chunk::Line { line } => line,
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn text_never_splits_a_character() {
        let bytes = "a浮😀".as_bytes();
        let mut cutter = Cutter::new(Receive::Text);
        let mut got = Vec::new();
        for byte in bytes {
            got.extend(texts(cutter.push(&[*byte]).unwrap()));
        }
        assert_eq!(got, ["a", "浮", "😀"]);
        assert_eq!(cutter.finish(), None);
        let mut broken = Cutter::new(Receive::Text);
        assert!(broken.push(&bytes[..2]).unwrap().len() == 1);
        assert_eq!(
            broken.finish(),
            Some(Chunk::Text {
                text: "\u{fffd}".into()
            })
        );
    }

    #[test]
    fn lines_keep_empty_ones_and_the_last_without_an_end() {
        let mut cutter = Cutter::new(Receive::Lines);
        assert!(cutter.push(b"data: 1\r").unwrap().is_empty());
        assert_eq!(
            texts(cutter.push(b"\n\ndata: 2\nrest").unwrap()),
            ["data: 1", "", "data: 2"]
        );
        assert_eq!(
            cutter.finish(),
            Some(Chunk::Line {
                line: "rest".into()
            })
        );
        let mut endless = Cutter::new(Receive::Lines);
        assert!(endless.push(&vec![b'x'; MAX_LINE + 1]).is_err());
    }
}
