//! Keys a plugin seals its own files with, and the passphrases that lock them.
//!
//! Two kinds of key. A *wrapper* comes from a passphrase and can only wrap and
//! unwrap other keys. A *secret* seals and opens data. So nothing wrapped can
//! be read back as bytes: unwrapping only ever gives another number.

use std::fmt;

use fuyu_system_base::Bytes;
use serde::{Deserialize, Serialize};

/// The least memory one passphrase derivation may take, in KiB, as in the old
/// app.
pub const MIN_MEMORY_KIB: u32 = 8 * 1024;

/// The most memory one passphrase derivation may take, in KiB.
pub const MAX_MEMORY_KIB: u32 = 64 * 1024;

/// The most passes over that memory.
pub const MAX_ITERATIONS: u32 = 10;

/// The most lanes.
pub const MAX_LANES: u32 = 4;

/// The longest passphrase, in bytes.
pub const MAX_PASSPHRASE: usize = 1024;

/// The most bytes `xchacha20_seal` and `xchacha20_open` take, staged pieces
/// included.
pub const MAX_SEALED: usize = 16 * 1024 * 1024 + 16;

/// The most bytes one message carries either way. Send more with `stage`, and
/// take the rest of an answer with `fetch`.
pub const PIECE: usize = 2 * 1024 * 1024;

/// How long an XChaCha20-Poly1305 nonce is.
pub const XNONCE_LENGTH: usize = 24;

/// Makes a wrapper from a passphrase with Argon2id. One at a time, off the
/// thread that draws.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Passphrase {
    /// What the person typed.
    pub passphrase: String,
    /// 8 to 64 bytes.
    pub salt: Bytes,
    /// From [`MIN_MEMORY_KIB`] to [`MAX_MEMORY_KIB`].
    pub memory_kib: u32,
    /// At most [`MAX_ITERATIONS`].
    pub iterations: u32,
    /// At most [`MAX_LANES`].
    pub parallelism: u32,
}

impl Passphrase {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Passphrase {
    with_passphrase => passphrase: String,
    with_salt => salt: Bytes,
    with_memory_kib => memory_kib: u32,
    with_iterations => iterations: u32,
    with_parallelism => parallelism: u32,
});

impl fmt::Debug for Passphrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Passphrase")
            .field("memory_kib", &self.memory_kib)
            .field("iterations", &self.iterations)
            .finish_non_exhaustive()
    }
}

/// Holds a piece of something too long for one message, at most [`PIECE`]
/// bytes each.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Stage {
    /// 0 starts a new one; the answer is its number.
    pub job: u64,
    /// The next piece.
    pub data: Bytes,
}

impl Stage {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Stage { with_job => job: u64, with_data => data: Bytes });

impl fmt::Debug for Stage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stage").field("job", &self.job).finish_non_exhaustive()
    }
}

/// Seals data with a secret.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct XSeal {
    /// A secret.
    pub key: u64,
    /// Text the result is bound to.
    pub aad: String,
    /// What to seal, or the last piece of it.
    pub data: Bytes,
    /// The staged pieces that come before `data`; 0 for none.
    pub job: u64,
}

impl XSeal {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(XSeal { with_key => key: u64, with_aad => aad: String, with_data => data: Bytes, with_job => job: u64 });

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
#[non_exhaustive]
pub struct Boxed {
    /// [`XNONCE_LENGTH`] random bytes.
    pub nonce: Bytes,
    /// The sealed bytes and their tag, or the first [`PIECE`] of them.
    pub data: Bytes,
    /// Where `fetch` takes the rest from; 0 when this is all.
    pub job: u64,
    /// How many bytes are left there.
    pub rest: u64,
}

impl Boxed {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Boxed {
    with_nonce => nonce: Bytes,
    with_data => data: Bytes,
    with_job => job: u64,
    with_rest => rest: u64,
});

/// Opens what [`XSeal`] or the old app sealed.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct XOpen {
    /// A secret.
    pub key: u64,
    /// The nonce it was sealed with.
    pub nonce: Bytes,
    /// The text it is bound to.
    pub aad: String,
    /// The sealed bytes, or the last piece of them.
    pub data: Bytes,
    /// The staged pieces that come before `data`; 0 for none.
    pub job: u64,
}

impl XOpen {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(XOpen {
    with_key => key: u64,
    with_nonce => nonce: Bytes,
    with_aad => aad: String,
    with_data => data: Bytes,
    with_job => job: u64,
});

impl fmt::Debug for XOpen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("XOpen")
            .field("key", &self.key)
            .field("aad", &self.aad)
            .finish_non_exhaustive()
    }
}

/// What was opened.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Opened {
    /// The text, or its first [`PIECE`] bytes.
    pub data: Bytes,
    /// Where `fetch` takes the rest from; 0 when this is all.
    pub job: u64,
    /// How many bytes are left there.
    pub rest: u64,
}

impl Opened {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Opened { with_data => data: Bytes, with_job => job: u64, with_rest => rest: u64 });

impl fmt::Debug for Opened {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Opened").field("rest", &self.rest).finish_non_exhaustive()
    }
}

/// Seals a secret under a wrapper, to be written down.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Wrap {
    /// The secret to wrap.
    pub key: u64,
    /// The wrapper.
    pub with: u64,
    /// Text the result is bound to.
    pub aad: String,
}

impl Wrap {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Wrap { with_key => key: u64, with_with => with: u64, with_aad => aad: String });

/// Takes a wrapped secret back into the host.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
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

impl Unwrap {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Unwrap {
    with_with => with: u64,
    with_nonce => nonce: Bytes,
    with_aad => aad: String,
    with_data => data: Bytes,
});

/// Which kept secret to load.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct LoadSecret {
    /// The name `keep` stored it under.
    pub name: String,
}

impl LoadSecret {
    pub const fn new(name: String) -> Self {
        Self { name }
    }
}

/// Asks for SHA-256 of a domain followed by a secret.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Check {
    /// A secret.
    pub key: u64,
    /// Not empty; keeps one use of the value from standing in for another.
    pub domain: String,
}

impl Check {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Check { with_key => key: u64, with_domain => domain: String });
