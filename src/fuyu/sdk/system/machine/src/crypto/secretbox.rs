//! Keys a plugin seals its own files with, and the passphrases that lock them.
//!
//! Two kinds of key. A *wrapper* comes from a passphrase and can only wrap and
//! unwrap other keys. A *secret* seals and opens data. So nothing wrapped can
//! be read back as bytes: unwrapping only ever gives another number.

use std::fmt;

use fuyu_system_base::Bytes;
use serde::{Deserialize, Serialize};

/// The most memory one passphrase derivation may take, in KiB.
pub const MAX_MEMORY_KIB: u32 = 64 * 1024;

/// The most passes over that memory.
pub const MAX_ITERATIONS: u32 = 10;

/// The most lanes.
pub const MAX_LANES: u32 = 4;

/// The longest passphrase, in bytes.
pub const MAX_PASSPHRASE: usize = 1024;

/// How long an XChaCha20-Poly1305 nonce is.
pub const XNONCE_LENGTH: usize = 24;

/// Makes a wrapper from a passphrase with Argon2id. One at a time, off the
/// thread that draws.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Passphrase {
    /// What the person typed.
    pub passphrase: String,
    /// 8 to 64 bytes.
    pub salt: Bytes,
    /// At most [`MAX_MEMORY_KIB`].
    pub memory_kib: u32,
    /// At most [`MAX_ITERATIONS`].
    pub iterations: u32,
    /// At most [`MAX_LANES`].
    pub parallelism: u32,
}

impl fmt::Debug for Passphrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Passphrase")
            .field("memory_kib", &self.memory_kib)
            .field("iterations", &self.iterations)
            .finish_non_exhaustive()
    }
}

/// Seals data with a secret.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct XSeal {
    /// A secret.
    pub key: u64,
    /// Text the result is bound to.
    pub aad: String,
    /// What to seal.
    pub data: Bytes,
}

impl fmt::Debug for XSeal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("XSeal")
            .field("key", &self.key)
            .field("aad", &self.aad)
            .finish_non_exhaustive()
    }
}

/// Sealed bytes and the nonce the host picked for them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Boxed {
    /// [`XNONCE_LENGTH`] random bytes.
    pub nonce: Bytes,
    /// The sealed bytes and their tag.
    pub data: Bytes,
}

/// Opens what [`XSeal`] or the old app sealed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct XOpen {
    /// A secret.
    pub key: u64,
    /// The nonce it was sealed with.
    pub nonce: Bytes,
    /// The text it is bound to.
    pub aad: String,
    /// The sealed bytes.
    pub data: Bytes,
}

/// Seals a secret under a wrapper, to be written down.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Wrap {
    /// The secret to wrap.
    pub key: u64,
    /// The wrapper.
    pub with: u64,
    /// Text the result is bound to.
    pub aad: String,
}

/// Takes a wrapped secret back into the host.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Unwrap {
    /// The wrapper.
    pub with: u64,
    /// The nonce it was wrapped with.
    pub nonce: Bytes,
    /// The text it is bound to.
    pub aad: String,
    /// The wrapped bytes.
    pub data: Bytes,
}

/// Which kept secret to load.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LoadSecret {
    /// The name `keep` stored it under.
    pub name: String,
}

/// Asks for SHA-256 of a domain followed by a secret.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Check {
    /// A secret.
    pub key: u64,
    /// Not empty; keeps one use of the value from standing in for another.
    pub domain: String,
}
