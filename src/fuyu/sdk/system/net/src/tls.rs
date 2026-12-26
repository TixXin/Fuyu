//! `tls/v1`: encrypted connections a plugin talks over itself, for protocols that are not HTTP.
//!
//! A plugin never gets a connection that is not encrypted. Where a protocol starts in the clear and
//! switches over, the main program does that part, and connecting fails when the server will not
//! switch: nothing the plugin writes can go out unencrypted. The certificate is always checked with
//! what the system trusts; there is no way to skip that.
//!
//! The connections belong to the plugin and end when it stops.

mod decode;
mod fake;

use fuyu_api::service;
use fuyu_system_base::Bytes;
use serde::{Deserialize, Serialize};

use crate::net::ProxyChoice;

pub use decode::Decoder;
pub use fake::FakeTls;

/// The service name.
pub const SERVICE: &str = "tls/v1";
/// The most connections one plugin can have open. Past it, connecting fails with `busy`.
pub const MAX_OPEN: usize = 16;
/// The most bytes one [`Read`] hands over.
pub const MAX_READ: u32 = 256 * 1024;
/// The most bytes of one [`Write`].
pub const MAX_WRITE: usize = 1024 * 1024;
/// The most bytes one [`Keep`] takes off the connection.
pub const MAX_KEEP: u64 = 64 * 1024 * 1024;
/// The longest a [`Read`] waits.
pub const MAX_WAIT_MS: u32 = 25 * 60 * 1000;
/// A connection nothing was read from or written to for this long may be closed to make room.
pub const UNUSED_MS: u64 = 30 * 60 * 1000;

/// Failure codes of [`Tls::connect`] besides the usual `timeout`, `busy` and `bad-params`,
/// `unreachable` when this computer is offline or no way leads there, and `failed` when the
/// connection broke before it was encrypted.
pub mod codes {
    /// The system does not trust the certificate, it is out of date or it is for another host.
    pub const CERTIFICATE: &str = "certificate";
    /// The server does not switch to an encrypted connection.
    pub const NO_ENCRYPTION: &str = "no-encryption";
    /// There is no host of that name.
    pub const NO_HOST: &str = "no-host";
    /// The host is there and takes no connection on this port.
    pub const REFUSED: &str = "refused";
    /// The proxy cannot be reached, refused, or is one this cannot go through. The status of an
    /// HTTP proxy is the last word of the message.
    pub const PROXY: &str = "proxy";
}

/// How the encryption starts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Start {
    /// Encrypted from the first byte, as on the ports 993 and 465.
    #[default]
    AtOnce,
    /// `STARTTLS` of IMAP, as on the port 143. The greeting is used up: the plugin speaks first.
    Imap,
    /// `STARTTLS` of SMTP, as on the port 587. The greeting is used up: the plugin speaks first,
    /// with `EHLO`.
    Smtp,
}

/// Where to connect.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Connect {
    /// A host name or an IP address. The certificate must be for it.
    pub host: String,
    /// The port.
    pub port: u16,
    /// How the encryption starts.
    pub start: Start,
    /// Time until the connection is encrypted; 0 means 15 seconds, two minutes at most.
    pub timeout_ms: u32,
    /// The proxy it goes through, chosen as for an `https` address.
    pub proxy: ProxyChoice,
}

impl Connect {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Connect {
    with_host => host: String,
    with_port => port: u16,
    with_start => start: Start,
    with_timeout_ms => timeout_ms: u32,
    with_proxy => proxy: ProxyChoice,
});

/// An open connection.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Connected {
    /// Name it with this.
    pub id: u64,
    /// It goes through a proxy.
    pub proxied: bool,
}

impl Connected {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Connected { with_id => id: u64, with_proxied => proxied: bool });

/// Take what the server sent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Read {
    /// The connection.
    pub id: u64,
    /// At most this many bytes, up to [`MAX_READ`]; 0 means that many.
    pub most: u32,
    /// Wait for a whole line and hand over that one, its line end included. A line longer than
    /// `most` fails with `failed`; nothing is lost then.
    pub line: bool,
    /// How long to wait for it, up to [`MAX_WAIT_MS`]; 0 means one minute. After a `timeout` the
    /// connection can still be used and nothing is lost.
    pub timeout_ms: u32,
}

impl Read {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Read {
    with_id => id: u64,
    with_most => most: u32,
    with_line => line: bool,
    with_timeout_ms => timeout_ms: u32,
});

/// What the server sent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Got {
    /// Never empty unless `end` is set.
    pub data: Bytes,
    /// The server closed the connection and this is the last there is, perhaps part of a line.
    pub end: bool,
}

impl Got {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Got { with_data => data: Bytes, with_end => end: bool });

/// Send something.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Write {
    /// The connection.
    pub id: u64,
    /// At most [`MAX_WRITE`] bytes.
    pub data: Bytes,
}

impl Write {
    pub const fn new(id: u64, data: Bytes) -> Self {
        Self { id, data }
    }
}

/// How data was packed to travel in a mail.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Decode {
    /// It was not.
    #[default]
    None,
    /// Base64, over as many lines as it likes.
    Base64,
    /// Quoted-printable.
    QuotedPrintable,
}

/// Put what the server sends into a blob, without it passing through the plugin.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Keep {
    /// The connection.
    pub id: u64,
    /// Exactly this many bytes come off the connection, up to [`MAX_KEEP`].
    pub length: u64,
    /// Unpack them on the way.
    #[serde(default)]
    pub decode: Decode,
    /// The longest silence; 0 means one minute.
    #[serde(default)]
    pub timeout_ms: u32,
}

impl Keep {
    pub fn new(id: u64, length: u64) -> Self {
        Self { id, length, ..Self::default() }
    }
}

fuyu_api::setters!(Keep { with_decode => decode: Decode, with_timeout_ms => timeout_ms: u32 });

/// Where it was put.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Kept {
    /// A blob of the plugin, for `blob/v1`.
    pub blob: u64,
    /// Its size in bytes.
    pub size: u64,
}

impl Kept {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Kept { with_blob => blob: u64, with_size => size: u64 });

/// Close a connection.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Close {
    /// The connection.
    pub id: u64,
}

impl Close {
    pub const fn new(id: u64) -> Self {
        Self { id }
    }
}

service! {
    /// Encrypted connections.
    pub trait Tls as TlsV1 = "tls/v1" {
        /// Connect. See [`codes`] for what can go wrong. Dropping the call gives up.
        async fn connect(Connect) -> Connected, within 130;
        /// Wait for the server to send something. One read or keep at a time on a connection; a
        /// write can go on beside it. Dropping the call loses nothing.
        async fn read(Read) -> Got, within 1800;
        /// Send all of it, within a minute. When that fails or the call is dropped, the connection
        /// is closed, as nobody knows how much went out.
        async fn write(Write) -> (), within 70;
        /// Put the next bytes into a blob. When that fails or the call is dropped, the connection
        /// is closed.
        async fn keep(Keep) -> Kept, within 3600;
        /// Close it; what waits on it fails with `gone`. A connection that is not there is fine.
        async fn close(Close) -> ();
    }
}
