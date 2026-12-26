use std::sync::Arc;

use app_system_base::Error;
use aws_lc_rs::{digest, hmac, rand};
use fuyu_system_base::{BoxFuture, Bytes, Caller, Failure};
use fuyu_system_machine::crypto::{Input, MAX_DATA, MAX_RANDOM};

use super::{Crypto, Done};

pub type Piece = BoxFuture<'static, Result<(Bytes, u64), Failure>>;
pub type ReadPart = Arc<dyn Fn(Caller, &Input, u64) -> Piece + Send + Sync>;

impl Crypto {
    pub fn with_reader(mut self, reader: ReadPart) -> Self {
        self.reader = Some(reader);
        self
    }

    pub(super) async fn digest(
        &self,
        caller: Caller,
        input: Input,
        key: Option<u64>,
    ) -> Done<Bytes> {
        let owner = caller
            .plugin()
            .ok_or_else(|| Error::invalid("missing plugin"))?;
        let run = self.run(owner);
        let mut hash = match key {
            Some(id) => {
                let book = self.book();
                let secret = book.secret(owner, id)?;
                let key = hmac::Key::new(hmac::HMAC_SHA256, &secret[..]);
                Sum::Signed(hmac::Context::with_key(&key))
            }
            None => Sum::Plain(digest::Context::new(&digest::SHA256)),
        };
        if let Input::Bytes(bytes) = &input {
            if bytes.0.len() > MAX_DATA {
                return Err(Error::invalid("digest input too large").into());
            }
            hash.push(&bytes.0);
        } else {
            let read = self
                .reader
                .as_ref()
                .ok_or_else(|| Error::unsupported("no reader"))?;
            let mut offset = 0;
            let mut total = None;
            loop {
                let (bytes, size) = read(caller.clone(), &input, offset).await?;
                self.still(owner, run)?;
                let next = offset.checked_add(bytes.0.len() as u64);
                if total.is_some_and(|before| before != size)
                    || next.is_none_or(|n| n > size)
                    || (bytes.0.is_empty() && offset != size)
                {
                    return Err(Error::gone("digest input changed while reading").into());
                }
                hash.push(&bytes.0);
                offset += bytes.0.len() as u64;
                if offset == size {
                    break;
                }
                total = Some(size);
            }
        }
        if let Some(id) = key {
            self.book().secret(owner, id)?;
        }
        Ok(hash.finish())
    }
}

enum Sum {
    Plain(digest::Context),
    Signed(hmac::Context),
}

impl Sum {
    fn push(&mut self, bytes: &[u8]) {
        match self {
            Self::Plain(hash) => hash.update(bytes),
            Self::Signed(hash) => hash.update(bytes),
        }
    }

    fn finish(self) -> Bytes {
        Bytes(match self {
            Self::Plain(hash) => hash.finish().as_ref().to_vec(),
            Self::Signed(hash) => hash.sign().as_ref().to_vec(),
        })
    }
}

pub(super) fn random(count: u32) -> Done<Bytes> {
    if !(1..=MAX_RANDOM).contains(&count) {
        return Err(Error::invalid("invalid random length").into());
    }
    let mut data = vec![0; count as usize];
    rand::fill(&mut data).map_err(|_| Error::failed("the system gave no random bytes"))?;
    Ok(Bytes(data))
}

#[cfg(test)]
mod tests;
