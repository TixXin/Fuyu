//! `crypto/v1`: keys the host holds and what they lock, open and sign.
//!
//! A plugin never sees a private or a session key, only its number. A number
//! belongs to the plugin that got it and answers `gone` to every other one.
//!
//! Every key goes when the run of the plugin that made it ends: when it
//! crashes, is replaced or is put away. Only the keys last named with
//! [`Crypto::hold`] stay, so that a connection can go on; turning the plugin
//! off drops these too.

mod digest;
mod fake;
mod secretbox;

use std::fmt;

use fuyu_system_base::Bytes;
use serde::{Deserialize, Serialize};

pub use digest::{Hmac, Input, MAX_RANDOM};
pub use secretbox::{
    Boxed, Check, LoadSecret, MAX_ITERATIONS, MAX_LANES, MAX_MEMORY_KIB, MAX_PASSPHRASE,
    MAX_SEALED, MIN_MEMORY_KIB, Opened, PIECE, Passphrase, Stage, Unwrap, Wrap, XNONCE_LENGTH,
    XOpen, XSeal,
};
pub use fake::{FakeCrypto, Fakes, derive, lock, public_of, shared, unlock};

/// The service name.
pub const SERVICE: &str = "crypto/v1";

/// How many keys one plugin can have at a time.
pub const MAX_KEYS: usize = 256;

/// How many bytes can be sealed, opened or signed at once.
pub const MAX_DATA: usize = 1024 * 1024;

/// How many agreements one key comes from, and how many keys one agreement
/// gives.
pub const MAX_PARTS: usize = 4;

/// How long a salt, an info text and each half of a [`Bound`] can be.
pub const MAX_CONTEXT: usize = 16 * 1024;

/// The first number a [`Use::Send`] key no longer gives out.
pub const LAST_SEQ: u64 = 1 << 53;

/// The code when the text was not sealed with this key, or was changed.
pub const FORGED: &str = "forged";

/// The code when a frame carries a number that is not above the last one.
pub const REPLAYED: &str = "replayed";

/// How long a P-256 public key is: the uncompressed point.
pub const PUBLIC_LENGTH: usize = 65;

/// The nonce of a numbered frame: the prefix, then the number.
pub fn frame_iv(prefix: u32, seq: u64) -> [u8; 12] {
    let mut iv = [0; 12];
    iv[..4].copy_from_slice(&prefix.to_be_bytes());
    iv[4..].copy_from_slice(&seq.to_be_bytes());
    iv
}

/// Which kept key to load.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Load {
    /// The name it is kept under; the same letters `secrets/v1` allows.
    pub name: String,
    /// Makes and keeps a new key when there is none. A damaged one is never
    /// replaced.
    pub create: bool,
}

impl Load {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Load { with_name => name: String, with_create => create: bool });

/// A private key the host holds, with its public half.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Pair {
    /// The number of the private key.
    pub key: u64,
    /// The public key, [`PUBLIC_LENGTH`] bytes.
    pub public: Bytes,
}

impl Pair {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Pair { with_key => key: u64, with_public => public: Bytes });

/// Keeps a private key in the system credential store.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Keep {
    /// The private key.
    pub key: u64,
    /// The name to keep it under.
    pub name: String,
}

impl Keep {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Keep { with_key => key: u64, with_name => name: String });

/// Which kept key to forget for good.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Erase {
    /// The name it is kept under.
    pub name: String,
}

impl Erase {
    pub const fn new(name: String) -> Self {
        Self { name }
    }
}

/// One agreement: a private key of ours and a public key of theirs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct With {
    /// Our private key.
    pub key: u64,
    /// Their public key.
    pub peer: Bytes,
}

impl With {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(With { with_key => key: u64, with_peer => peer: Bytes });

/// What an agreed key is good for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Use {
    /// Opens one text and seals one text, under random nonces.
    #[default]
    Once,
    /// Seals frames. The host numbers them and never gives a number twice.
    Send {
        /// The first four bytes of every nonce.
        prefix: u32,
    },
    /// Opens frames, each with a higher number than the one before.
    Receive {
        /// The first four bytes of every nonce.
        prefix: u32,
    },
}

/// P-256 agreements, one after the other, turned into AES-256 keys with
/// HKDF-SHA256.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Agree {
    /// The agreements, in the order they are put together.
    pub with: Vec<With>,
    /// The salt.
    pub salt: Bytes,
    /// The info text.
    pub info: String,
    /// The keys to make, in the order they are cut from the result.
    ///
    /// An agreement uses up every private key in it that [`Crypto::make`] gave
    /// and that was never kept. Numbered keys need at least one of these, so
    /// that no key comes twice: neither one that starts at 0 again, nor one
    /// for another use.
    pub keys: Vec<Use>,
}

impl Agree {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Agree {
    with_with => with: Vec<With>,
    with_salt => salt: Bytes,
    with_info => info: String,
    with_keys => keys: Vec<Use>,
});

/// The text a sealed one is bound to. For numbered frames the number stands
/// between the two halves, in decimal.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Bound {
    /// What comes before the number.
    pub before: String,
    /// What comes after it.
    pub after: String,
}

impl Bound {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Bound { with_before => before: String, with_after => after: String });

impl Bound {
    /// The whole text; `seq` is `None` for a key used once.
    pub fn whole(&self, seq: Option<u64>) -> String {
        let number = seq.map(|seq| seq.to_string()).unwrap_or_default();
        format!("{}{number}{}", self.before, self.after)
    }
}

/// Something to seal with AES-256-GCM.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Seal {
    /// The agreed key.
    pub key: u64,
    /// The plain text.
    pub data: Bytes,
    /// What it is bound to.
    pub bound: Bound,
}

impl Seal {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Seal { with_key => key: u64, with_data => data: Bytes, with_bound => bound: Bound });

impl fmt::Debug for Seal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Seal")
            .field("key", &self.key)
            .field("bound", &self.bound)
            .finish_non_exhaustive()
    }
}

/// A sealed text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Sealed {
    /// The number of the frame; 0 for a key used once.
    pub seq: u64,
    /// The nonce.
    pub iv: Bytes,
    /// The cipher text with its tag.
    pub data: Bytes,
}

impl Sealed {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Sealed { with_seq => seq: u64, with_iv => iv: Bytes, with_data => data: Bytes });

/// A sealed text to open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Open {
    /// The agreed key.
    pub key: u64,
    /// The number of the frame; not looked at for a key used once.
    pub seq: u64,
    /// The nonce.
    pub iv: Bytes,
    /// The cipher text with its tag.
    pub data: Bytes,
    /// What it is bound to.
    pub bound: Bound,
}

impl Open {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Open {
    with_key => key: u64,
    with_seq => seq: u64,
    with_iv => iv: Bytes,
    with_data => data: Bytes,
    with_bound => bound: Bound,
});

/// Something to sign.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Sign {
    /// The private key.
    pub key: u64,
    /// The message itself, not its hash.
    pub data: Bytes,
}

impl Sign {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Sign { with_key => key: u64, with_data => data: Bytes });

impl fmt::Debug for Sign {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sign")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

fuyu_system_base::compatible_service! {
    /// Keys the host holds and what they lock, open and sign.
    pub trait Crypto as CryptoV1 = "crypto/v1" {
        calls {
            /// Loads a kept private key; `None` when there is none and `create` is
            /// off. Answers `damaged` when what is kept is not a key. A key the
            /// plugin has in `secrets/v1` under this name is copied first and
            /// stays there.
            async fn load(Load) -> Option<Pair>;
            /// A new private key, held only in memory.
            async fn make(()) -> Pair;
            /// Keeps a private key, replacing the one of the same name.
            async fn keep(Keep) -> ();
            /// Forgets a kept key, the one in `secrets/v1` too. Forgetting one that
            /// is not there succeeds.
            async fn erase(Erase) -> ();
            /// Agrees on keys with someone.
            async fn agree(Agree) -> Vec<u64>;
            /// Seals a text.
            async fn seal(Seal) -> Sealed;
            /// Opens a sealed text. Answers [`FORGED`] or [`REPLAYED`]; neither
            /// moves the last number on.
            async fn open(Open) -> Bytes;
            /// Signs with ECDSA P-256 and SHA-256; 64 bytes, `r` then `s`.
            async fn sign(Sign) -> Bytes;
            /// The only keys that stay when this run of the plugin ends. Each call
            /// replaces the list; numbers that are gone are left out.
            async fn hold(Vec<u64>) -> ();
            /// Drops keys from memory. A kept key stays kept.
            async fn forget(Vec<u64>) -> ();
            /// A wrapper from a passphrase.
            async fn derive_passphrase(Passphrase) -> u64;
            /// A new random secret.
            async fn make_secret(()) -> u64;
            /// Seal with a secret.
            async fn xchacha20_seal(XSeal) -> Boxed;
            /// Open with a secret.
            async fn xchacha20_open(XOpen) -> Opened;
            /// Hold a piece for the next seal or open; answers its number.
            async fn stage(Stage) -> u64;
            /// The next piece of an answer too long for one message.
            async fn fetch(u64) -> Bytes;
            /// Seal a secret under a wrapper.
            async fn wrap_secret(Wrap) -> Boxed;
            /// The secret a wrapper locks.
            async fn unwrap_secret(Unwrap) -> u64;
            /// A secret `keep` stored, if there is one.
            async fn load_secret(LoadSecret) -> Option<u64>;
            /// A secret written for a person to keep. Only when the person asked.
            async fn export_recovery(u64) -> String;
            /// The secret a person typed back.
            async fn import_recovery(String) -> u64;
            /// SHA-256 of the domain and the secret.
            async fn check_value(Check) -> Bytes;
            /// 计算 SHA-256，结果是 32 字节。
            async fn hash(Input) -> Bytes, within 120 => optional;
            /// 用自己的密钥编号签消息，结果是 32 字节。
            async fn hmac(Hmac) -> Bytes, within 120 => optional;
            /// 取系统随机数，长度为 1 到 MAX_RANDOM 字节。
            async fn random(u32) -> Bytes => optional;
        }
        streams {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nonce_is_the_prefix_and_the_number() {
        assert_eq!(frame_iv(2, 258), [0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 1, 2]);
    }

    #[test]
    fn plain_text_never_shows_when_printed() {
        let data = Bytes(b"hunter2".to_vec());
        let seal = Seal {
            key: 7,
            data: data.clone(),
            bound: Bound::default(),
        };
        let printed = format!(
            "{seal:?} {:?}",
            Sign {
                key: 8,
                data: data.clone()
            }
        );
        assert!(printed.contains('7') && printed.contains('8'));
        assert!(!printed.contains(&format!("{data:?}")));
    }
}
