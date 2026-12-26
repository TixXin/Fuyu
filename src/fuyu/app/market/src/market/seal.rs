use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::{
    index::Hosts,
    sign::{Key, signatures, signer},
};

pub const FORMAT: u32 = 4;
const DAY: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Head {
    pub format: u32,
    pub serial: u64,
    pub generated_at: Timestamp,
    pub expires: Timestamp,
}

pub trait Document: Sized {
    const DAYS: i64;

    fn read(text: &[u8], hosts: Hosts) -> Result<Self, String>;

    fn head(&self) -> &Head;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unsealed {
    NotSigned,
    Unread(String),
    Older { seen: u64, now: u64 },
}

impl std::fmt::Display for Unsealed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotSigned => f.write_str("it is not signed by a key this program trusts"),
            Self::Unread(why) => write!(f, "it cannot be read: {why}"),
            Self::Older { seen, now } => write!(f, "it is number {now}, and number {seen} was seen before"),
        }
    }
}

impl Head {
    pub fn is_fresh(&self, now: i64, days: i64) -> bool {
        let last = self.generated_at.as_millisecond().saturating_add(days * DAY);
        now < last.min(self.expires.as_millisecond())
    }
}

pub fn one_line_ends(text: &[u8]) -> Vec<u8> {
    let mut whole = Vec::with_capacity(text.len());
    for (at, byte) in text.iter().enumerate() {
        if *byte != b'\r' || text.get(at + 1) != Some(&b'\n') {
            whole.push(*byte);
        }
    }
    whole
}

pub fn unseal<T: Document>(
    text: &[u8],
    signature: &[u8],
    keys: &[Key],
    seen: u64,
    hosts: Hosts,
) -> Result<T, Unsealed> {
    let text = one_line_ends(text);
    if signer(&text, &signatures(signature), keys).is_none() {
        return Err(Unsealed::NotSigned);
    }
    let read = T::read(&text, hosts).map_err(Unsealed::Unread)?;
    let head = read.head();
    if head.format != FORMAT {
        return Err(Unsealed::Unread(format!("it has the format {}", head.format)));
    }
    if head.expires <= head.generated_at {
        return Err(Unsealed::Unread("it expired before it was made".into()));
    }
    if head.serial < seen {
        return Err(Unsealed::Older { seen, now: head.serial });
    }
    Ok(read)
}
