use std::io::Write;

use app_system_base::{Error, Result};
use flate2::write::MultiGzDecoder;
use fuyu_system_net::net::Receive;

const STEP: usize = 4096;

pub struct Unpack {
    decoder: Option<MultiGzDecoder<Vec<u8>>>,
    fed: bool,
}

impl Unpack {
    pub fn new(how: Receive, encoding: Option<&[u8]>) -> Self {
        let gzip = encoding.is_some_and(|name| {
            name.eq_ignore_ascii_case(b"gzip") || name.eq_ignore_ascii_case(b"x-gzip")
        });
        let packed = gzip && !matches!(how, Receive::Base64);
        Self {
            decoder: packed.then(|| MultiGzDecoder::new(Vec::new())),
            fed: false,
        }
    }

    pub fn push(&mut self, data: &[u8], mut take: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
        let Some(decoder) = &mut self.decoder else {
            return take(data);
        };
        for part in data.chunks(STEP) {
            self.fed = true;
            decoder.write_all(part).map_err(damaged)?;
            decoder.flush().map_err(damaged)?;
            if !decoder.get_ref().is_empty() {
                take(&std::mem::take(decoder.get_mut()))?;
            }
        }
        Ok(())
    }

    pub fn finish(self, mut take: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
        let Some(decoder) = self.decoder.filter(|_| self.fed) else {
            return Ok(());
        };
        let rest = decoder.finish().map_err(damaged)?;
        if rest.is_empty() { Ok(()) } else { take(&rest) }
    }
}

fn damaged(_: std::io::Error) -> Error {
    Error::failed("the compressed response is damaged")
}
