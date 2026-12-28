//! `links/v1`: WebSocket links that carry text or binary frames. The main program holds them, so
//! they stay open while a plugin is replaced or starts again after a crash.
//!
//! A plugin listens for programs and devices of the local network, or names addresses the main
//! program dials and dials again whenever the link breaks. What arrives comes with `happened`, in
//! order for each link, and waits while the plugin is away. At start, call `list`: it names the
//! links that are still open.
//!
//! Whoever connects is a stranger. Such a link is cut off after [`Listen::hold_ms`] unless the
//! plugin gives it more time with `hold`, or keeps it once it knows who is there. Nothing here is
//! encrypted beyond `wss`: that is up to the plugin.
//!
//! Everything a plugin opened ends when it is turned off.

mod fake;

use fuyu_api::service;
use fuyu_system_base::Bytes;
use serde::{Deserialize, Serialize};

use crate::net::ProxyChoice;

pub use fake::{FakeLinks, Seen};

/// The service name.
pub const SERVICE: &str = "links/v1";
/// The most links accepted at the same time, and the largest [`Listen::most`].
pub const MAX_ACCEPTED: u32 = 64;
/// The most names one plugin can dial.
pub const MAX_DIALS: usize = 32;
/// The largest message in either direction.
pub const MAX_MESSAGE: u32 = 512 * 1024;
/// The longest a stranger is held.
pub const MAX_HOLD_MS: u32 = 5 * 60 * 1000;
/// The shortest time between two pings.
pub const LEAST_PING_MS: u32 = 5_000;
/// The first wait before a broken link is dialed again. It doubles every time up to
/// [`LAST_WAIT_MS`], and starts over once the plugin keeps the link.
pub const FIRST_WAIT_MS: u32 = 1_000;
/// The longest wait before a broken link is dialed again.
pub const LAST_WAIT_MS: u32 = 30_000;

/// Failure codes besides the usual `bad-params`, `busy` and `failed`. `gone` means the link is
/// closed.
pub mod codes {
    /// Another program has this port. Another port may do.
    pub const TAKEN: &str = "taken";
}

/// Take links from the local network.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Listen {
    /// The port on every address of this computer; 0 takes any free one.
    pub port: u16,
    /// The one path a link can be opened at, such as `/ws`. A query is refused.
    pub path: String,
    /// The JSON that `/healthz` answers with. Empty for none.
    pub health: String,
    /// The most links at the same time, up to [`MAX_ACCEPTED`]; 0 means 16.
    pub most: u32,
    /// The largest message, up to [`MAX_MESSAGE`]; 0 means 256 KiB. A larger one ends the link.
    pub max_bytes: u32,
    /// How long a stranger is held, up to [`MAX_HOLD_MS`]; 0 means 10 seconds.
    pub hold_ms: u32,
    /// A link is pinged this often and closed when nothing came since the last ping. At least
    /// [`LEAST_PING_MS`]; 0 means 30 seconds.
    pub ping_ms: u32,
}

impl Listen {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Listen {
    with_port => port: u16,
    with_path => path: String,
    with_health => health: String,
    with_most => most: u32,
    with_max_bytes => max_bytes: u32,
    with_hold_ms => hold_ms: u32,
    with_ping_ms => ping_ms: u32,
});

/// The port that is listened on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Listening {
    /// The port.
    pub port: u16,
}

impl Listening {
    pub const fn new(port: u16) -> Self {
        Self { port }
    }
}

/// Keep a link to an address.
///
/// Its `Debug` form leaves the header values out.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Dial {
    /// The plugin's own name for it. Dialing a name again with something else replaces it.
    pub name: String,
    /// `wss://` or `ws://`. It follows [`Dial::proxy`], and the certificate is checked.
    pub url: String,
    /// The largest message, as in [`Listen::max_bytes`].
    pub max_bytes: u32,
    /// A message sent every [`Dial::ping_ms`], for a server that wants to hear one. Empty for none.
    pub ping: String,
    /// As in [`Listen::ping_ms`]; 0 means 25 seconds.
    pub ping_ms: u32,
    /// Extra HTTP headers sent on the opening handshake, such as `Authorization`.
    /// WebSocket handshake headers (`Host`, `Upgrade`, `Connection`, `Sec-WebSocket-*`) cannot be
    /// set here; use [`Dial::protocols`] for subprotocols.
    pub headers: Vec<(String, String)>,
    /// Subprotocols offered in `Sec-WebSocket-Protocol`, in order of preference. The other end has
    /// to pick one of them, or the link does not open.
    pub protocols: Vec<String>,
    /// Which proxy this link goes through. Loopback addresses always connect directly.
    pub proxy: ProxyChoice,
}

impl std::fmt::Debug for Dial {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let headers: Vec<&str> = self.headers.iter().map(|(name, _)| name.as_str()).collect();
        out.debug_struct("Dial")
            .field("name", &self.name)
            .field("url", &self.url)
            .field("max_bytes", &self.max_bytes)
            .field("ping", &self.ping)
            .field("ping_ms", &self.ping_ms)
            .field("headers", &headers)
            .field("protocols", &self.protocols)
            .field("proxy", &self.proxy)
            .finish()
    }
}

impl Dial {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Dial {
    with_name => name: String,
    with_url => url: String,
    with_max_bytes => max_bytes: u32,
    with_ping => ping: String,
    with_ping_ms => ping_ms: u32,
    with_headers => headers: Vec<(String, String)>,
    with_protocols => protocols: Vec<String>,
    with_proxy => proxy: ProxyChoice,
});

/// Stop dialing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HangUp {
    /// As in [`Dial::name`].
    pub name: String,
}

impl HangUp {
    pub const fn new(name: String) -> Self {
        Self { name }
    }
}

/// Send a text or binary message. It is answered once the message is on its way.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Send {
    /// The link.
    pub link: u64,
    /// At most [`MAX_MESSAGE`] bytes. Leave empty when [`Send::binary`] is set.
    #[serde(default)]
    pub text: String,
    /// Raw bytes for a binary WebSocket frame, at most [`MAX_MESSAGE`] bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binary: Option<Bytes>,
}

impl Send {
    /// A text message for `link`.
    pub const fn new(link: u64, text: String) -> Self {
        Self {
            link,
            text,
            binary: None,
        }
    }

    /// A binary frame for `link`.
    pub const fn binary(link: u64, data: Bytes) -> Self {
        Self {
            link,
            text: String::new(),
            binary: Some(data),
        }
    }
}

fuyu_api::setters!(Send {
    with_link => link: u64,
    with_text => text: String,
    with_binary => binary: Option<Bytes>,
});

/// Say how long a link may stay.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Hold {
    /// The link.
    pub link: u64,
    /// From now on, up to [`MAX_HOLD_MS`]. 0 keeps it: the plugin knows who is there.
    pub for_ms: u32,
    /// What the other side is told when the time is over. It is closed with 4408 then.
    pub reason: String,
}

impl Hold {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Hold { with_link => link: u64, with_for_ms => for_ms: u32, with_reason => reason: String });

/// Close a link. One that is dialed is dialed again; use `hang_up` to stop that.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Close {
    /// The link.
    pub link: u64,
    /// The WebSocket close code: 1000, 1001, 1008, 1011 or 3000 to 4999.
    pub code: u16,
    /// Told to the other side, cut to 100 bytes.
    pub reason: String,
}

impl Close {
    pub const fn new(link: u64, code: u16, reason: String) -> Self {
        Self { link, code, reason }
    }
}

/// Something about the links.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
#[non_exhaustive]
pub enum Happened {
    /// A stranger connected.
    #[non_exhaustive]
    Accepted {
        /// The link.
        link: u64,
        /// The IP address it comes from.
        from: String,
    },
    /// A dialed address answered.
    #[non_exhaustive]
    Dialed {
        /// The link. It is another one every time.
        link: u64,
        /// As in [`Dial::name`].
        name: String,
    },
    /// A message came.
    #[non_exhaustive]
    Message {
        /// The link.
        link: u64,
        /// The message.
        text: String,
    },
    /// A binary frame came.
    #[non_exhaustive]
    Binary {
        /// The link.
        link: u64,
        /// The frame bytes.
        data: Bytes,
    },
    /// A link ended. Not told about one the plugin closed or hung up itself.
    #[non_exhaustive]
    Closed {
        /// The link.
        link: u64,
    },
    /// Dialing did not work. It is tried again.
    #[non_exhaustive]
    Failed {
        /// As in [`Dial::name`].
        name: String,
    },
    #[serde(untagged)]
    Unknown(fuyu_api::Json),
}

impl Happened {
    pub fn accepted(link: u64, from: String) -> Self {
        Self::Accepted { link, from }
    }

    pub fn dialed(link: u64, name: String) -> Self {
        Self::Dialed { link, name }
    }

    pub fn message(link: u64, text: String) -> Self {
        Self::Message { link, text }
    }

    pub fn binary(link: u64, data: Bytes) -> Self {
        Self::Binary { link, data }
    }

    pub fn closed(link: u64) -> Self {
        Self::Closed { link }
    }

    pub fn failed(name: String) -> Self {
        Self::Failed { name }
    }
}

service! {
    /// WebSocket links that carry text or binary frames.
    pub trait Links as LinksV1 = "links/v1" {
        /// Takes links from the local network. A plugin listens on one port: listening again
        /// closes the one before, and its links with it.
        async fn listen(Listen) -> Listening;
        /// Stops listening and closes the links that came that way.
        async fn unlisten(()) -> ();
        /// Dials an address and keeps the link.
        async fn dial(Dial) -> ();
        /// Closes a dialed link and stops dialing it.
        async fn hang_up(HangUp) -> ();
        /// Sends a message. It waits while the other side is slow to take what was sent before,
        /// and the link is closed when that takes half a minute.
        async fn send(Send) -> ();
        /// Gives a link more time, or keeps it.
        async fn hold(Hold) -> ();
        /// Closes a link.
        async fn close(Close) -> ();
        /// The links that are open.
        async fn list(()) -> Vec<u64>;
        /// Something about the links of this plugin.
        event happened -> Happened;
    }
}

#[cfg(test)]
mod tests;
