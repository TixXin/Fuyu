use std::{
    fs::File,
    io::{self, BufRead, Read, Seek, SeekFrom},
    path::Path,
};

use app_system_base::blob::Blobs;
use fuyu_system_data::scan::{HEAD_OF_LONG, Line, MAX_LINE};

const MARK: &[u8] = b"\xef\xbb\xbf";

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
}

pub(super) fn next_piece(reader: &mut impl BufRead, keep: usize) -> io::Result<Option<Piece>> {
    let mut piece = Piece {
        length: 0,
        kept: Vec::new(),
        ended: false,
        last: None,
    };
    loop {
        let buffer = match reader.fill_buf() {
            Ok(buffer) => buffer,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        if buffer.is_empty() {
            return Ok((piece.length > 0).then_some(piece));
        }
        let end = buffer.iter().position(|byte| *byte == b'\n');
        let part = &buffer[..end.unwrap_or(buffer.len())];
        let room = keep.saturating_sub(piece.kept.len()).min(part.len());
        piece.kept.extend_from_slice(&part[..room]);
        piece.length += part.len() as u64;
        piece.last = part.last().copied().or(piece.last);
        let used = part.len() + usize::from(end.is_some());
        reader.consume(used);
        if end.is_some() {
            piece.ended = true;
            return Ok(Some(piece));
        }
    }
}

pub(super) fn line_at(blobs: &Blobs, owner: &str, path: &Path, start: u64, piece: &Piece) -> Line {
    let marked = if start == 0 && piece.kept.starts_with(MARK) {
        MARK.len()
    } else {
        0
    };
    let text = &piece.text()[marked..];
    let bytes = piece.content() - marked as u64;
    if bytes <= MAX_LINE as u64 {
        return Line {
            text: String::from_utf8_lossy(text).into_owned(),
            blob: None,
            bytes,
        };
    }
    let whole = File::open(path).and_then(|mut file| {
        file.seek(SeekFrom::Start(start + marked as u64))?;
        Ok(file)
    });
    let blob = whole
        .ok()
        .and_then(|file| blobs.put_from(owner, &mut file.take(bytes)).ok());
    Line {
        text: head(text),
        blob,
        bytes,
    }
}

fn head(text: &[u8]) -> String {
    let mut end = text.len().min(HEAD_OF_LONG);
    while end > 0 && end < text.len() && text[end] & 0b1100_0000 == 0b1000_0000 {
        end -= 1;
    }
    String::from_utf8_lossy(&text[..end]).into_owned()
}
