use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read, Seek},
    path::Path,
};

use ruzstd::decoding::{
    BlockDecodingStrategy, FrameDecoder,
    errors::{FrameDecoderError, ReadFrameHeaderError},
};

const READER_BYTES: usize = 64 * 1024;

pub(super) struct Unpacked {
    source: BufReader<File>,
    frame: FrameDecoder,
    inside: bool,
}

impl Unpacked {
    pub fn reader(file: File) -> BufReader<Self> {
        let unpacked = Self {
            source: BufReader::with_capacity(READER_BYTES, file),
            frame: FrameDecoder::new(),
            inside: false,
        };
        BufReader::with_capacity(READER_BYTES, unpacked)
    }

    fn enter(&mut self) -> io::Result<bool> {
        loop {
            if self.source.fill_buf()?.is_empty() {
                return Ok(false);
            }
            match self.frame.reset(&mut self.source) {
                Ok(()) => return Ok(true),
                Err(FrameDecoderError::ReadFrameHeaderError(ReadFrameHeaderError::SkipFrame {
                    length,
                    ..
                })) => {
                    let length = u64::from(length);
                    let skipped = io::copy(&mut (&mut self.source).take(length), &mut io::sink())?;
                    if skipped < length {
                        return Err(broken("the file ends inside a frame"));
                    }
                }
                Err(error) => return Err(broken(error)),
            }
        }
    }

    fn check(&self) -> io::Result<()> {
        match (
            self.frame.get_checksum_from_data(),
            self.frame.get_calculated_checksum(),
        ) {
            (Some(written), Some(made)) if written != made => {
                Err(broken("the checksum does not match"))
            }
            _ => Ok(()),
        }
    }
}

impl Read for Unpacked {
    fn read(&mut self, target: &mut [u8]) -> io::Result<usize> {
        loop {
            if !self.inside {
                if !self.enter()? {
                    return Ok(0);
                }
                self.inside = true;
            }
            while self.frame.can_collect() == 0 && !self.frame.is_finished() {
                self.frame
                    .decode_blocks(&mut self.source, BlockDecodingStrategy::UptoBlocks(1))
                    .map_err(broken)?;
            }
            let read = self.frame.read(target)?;
            if read > 0 || target.is_empty() {
                return Ok(read);
            }
            self.check()?;
            self.inside = false;
        }
    }
}

fn broken(error: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

pub(super) fn is_zstd(file: &mut File, path: &Path) -> io::Result<bool> {
    if path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("zst"))
    {
        return Ok(true);
    }
    let mut magic = Vec::with_capacity(4);
    (&*file).take(4).read_to_end(&mut magic)?;
    file.rewind()?;
    Ok(matches!(
        magic[..],
        [0x28, 0xB5, 0x2F, 0xFD] | [0x50..=0x5F, 0x2A, 0x4D, 0x18]
    ))
}
