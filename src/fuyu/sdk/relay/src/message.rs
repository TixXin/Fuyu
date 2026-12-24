use std::collections::BTreeMap;
use std::io;

use serde::{Deserialize, Serialize};

/// The protocol both ends speak; a request of another version is handed back.
pub const VERSION: u32 = 1;

/// The most a hook may send, and the most an answer may hold.
pub const MAX_BODY: usize = 4 * 1024 * 1024;

/// One process above `fuyu relay`, nearest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ancestor {
    pub pid: u32,
    pub name: String,
    pub started: Option<u64>,
}

/// What one run of `fuyu relay` hands to the app.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub version: u32,
    /// Made by the relay when it starts, and kept across reconnects.
    pub id: String,
    pub channel: String,
    pub args: Vec<String>,
    /// Whether the relay waits for an answer.
    pub wait: bool,
    #[serde(default)]
    pub ancestors: Vec<Ancestor>,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(skip)]
    pub body: Vec<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct ReplyHead {
    pub id: String,
    pub answered: bool,
}

/// A new random id, 32 hex digits.
pub fn new_id() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(hex(&bytes))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
