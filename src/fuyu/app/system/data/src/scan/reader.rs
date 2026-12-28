use std::{
    fs::File,
    io::{self, BufRead, Read, Seek, SeekFrom},
    path::Path,
};

use app_system_base::blob::Blobs;
use fuyu_system_data::scan::{HEAD_OF_LONG, Line, MAX_LINE};

use super::unpack::Unpacked;

const MARK: &[u8] = b"\xef\xbb\xbf";

#[derive(Default)]
pub(super) struct Piece {
    pub length: u64,
    pub kept: Vec<u8>,
    pub ended: bool,
    last: Option<u8>,
}

impl Piece {
    pub fn taken(&self) -> u64 {
        self.length + u64::from(self.ended)
    }

    pub fn content(&self) -> u64 {
        self.length - u64::from(self.last == Some(b'\r'))
    }

    pub fn text(&self) -> &[u8] {
        let wanted = usize::try_from(self.content()).unwrap_or(usize::MAX);
        &self.kept[..self.kept.len().min(wanted)]
    }

    pub fn advance(&mut self, reader: &mut impl BufRead, keep: usize) -> io::Result<bool> {
        let buffer = match reader.fill_buf() {
            Ok(buffer) => buffer,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => return Ok(true),
            Err(error) => return Err(error),
        };
        if buffer.is_empty() {
            return Ok(false);
        }
        let end = buffer.iter().position(|byte| *byte == b'\n');
        let part = &buffer[..end.unwrap_or(buffer.len())];
        let room = keep.saturating_sub(self.kept.len()).min(part.len());
        self.kept.extend_from_slice(&part[..room]);
        self.length += part.len() as u64;
        self.last = part.last().copied().or(self.last);
        self.ended = end.is_some();
        let used = part.len() + usize::from(self.ended);
        reader.consume(used);
        Ok(true)
    }

    pub fn body(&self, start: u64) -> &[u8] {
        &self.text()[self.marked(start)..]
    }

    pub fn line(&self, start: u64) -> Line {
        let marked = self.marked(start);
        let text = &self.text()[marked..];
        let bytes = self.content() - marked as u64;
        Line::new()
            .with_text(if bytes <= MAX_LINE as u64 {
                String::from_utf8_lossy(text).into_owned()
            } else {
                head(text)
            })
            .with_blob(None)
            .with_bytes(bytes)
    }

    fn marked(&self, start: u64) -> usize {
        if start == 0 && self.kept.starts_with(MARK) {
            MARK.len()
        } else {
            0
        }
    }

    pub fn start(&self, offset: u64) -> u64 {
        offset + self.marked(offset) as u64
    }
}

struct Range<R, F> {
    source: io::Take<R>,
    stop: F,
}

impl<R: Read, F: Fn() -> bool> Read for Range<R, F> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if (self.stop)() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let n = self.source.read(buf)?;
        if n == 0 && !buf.is_empty() && self.source.limit() > 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(n)
    }
}

pub(super) fn keep(
    blobs: &Blobs,
    owner: &str,
    path: &Path,
    start: u64,
    bytes: u64,
    stop: impl Fn() -> bool,
) -> Option<u64> {
    if bytes > fuyu_system_base::blob::MAX_HELD || stop() {
        return None;
    }
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut range = Range {
        source: file.take(bytes),
        stop,
    };
    blobs.put_from(owner, &mut range).ok()
}

pub(super) fn skip(reader: impl Read, bytes: u64, stop: impl Fn() -> bool) -> io::Result<()> {
    let mut range = Range {
        source: reader.take(bytes),
        stop,
    };
    io::copy(&mut range, &mut io::sink()).map(|_| ())
}

pub(super) fn keep_unpacked(
    blobs: &Blobs,
    owner: &str,
    path: &Path,
    start: u64,
    bytes: u64,
    stop: impl Fn() -> bool,
) -> Option<u64> {
    if bytes > fuyu_system_base::blob::MAX_HELD || stop() {
        return None;
    }
    let mut reader = Unpacked::reader(File::open(path).ok()?);
    skip(&mut reader, start, &stop).ok()?;
    let mut range = Range {
        source: reader.take(bytes),
        stop,
    };
    blobs.put_from(owner, &mut range).ok()
}

fn head(text: &[u8]) -> String {
    let mut end = text.len().min(HEAD_OF_LONG);
    while end > 0 && end < text.len() && text[end] & 0b1100_0000 == 0b1000_0000 {
        end -= 1;
    }
    String::from_utf8_lossy(&text[..end]).into_owned()
}
