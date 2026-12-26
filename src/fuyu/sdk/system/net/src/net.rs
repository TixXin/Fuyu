//! `net/v1`: HTTP requests that follow the user's proxy and the system's certificates.

use std::{
    collections::VecDeque,
    fmt,
    sync::{Mutex, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, Out, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "net/v1";

/// The most requests one plugin can have running.
pub const MAX_RUNNING: usize = 32;
/// The most bytes of one request body.
pub const MAX_BODY: usize = 64 * 1024 * 1024;
/// The longest line in [`Receive::Lines`].
pub const MAX_LINE: usize = 1024 * 1024;

/// One request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Request {
    /// `GET` when empty.
    pub method: String,
    /// An `http` or `https` address.
    pub url: String,
    /// Name and value. Along a redirect to another scheme, host or port only `Accept`,
    /// `Accept-Language`, `User-Agent`, `Content-Type`, `Content-Length`, `Range`,
    /// `If-None-Match` and `If-Modified-Since` are sent.
    pub headers: Vec<(String, String)>,
    /// Joined in order when the request is sent.
    pub body: Vec<Part>,
    /// How the response body comes back.
    pub receive: Receive,
    /// Time to reach the server; 0 means 15 seconds.
    pub connect_timeout_ms: u32,
    /// Longest silence while waiting for the response or between its pieces; 0 means 60 seconds.
    pub idle_timeout_ms: u32,
    /// Longest the whole request may take; 0 means no limit.
    pub total_timeout_ms: u32,
    /// Ask for the body only if it changed since these were received.
    pub unless: Validators,
    /// Headers whose values the main program fills in from the calling plugin's secrets.
    pub secret_headers: Vec<SecretHeader>,
    /// The proxy this request goes through.
    pub proxy: ProxyChoice,
    /// Hand a redirect back as it is, its status and `Location` in [`Chunk::Head`], instead of
    /// following it.
    pub no_redirect: bool,
}

impl Request {
    pub fn new(url: String) -> Self {
        Self { url, ..Self::default() }
    }
}

fuyu_api::setters!(Request {
    with_method => method: String,
    with_headers => headers: Vec<(String, String)>,
    with_body => body: Vec<Part>,
    with_receive => receive: Receive,
    with_connect_timeout_ms => connect_timeout_ms: u32,
    with_idle_timeout_ms => idle_timeout_ms: u32,
    with_total_timeout_ms => total_timeout_ms: u32,
    with_unless => unless: Validators,
    with_secret_headers => secret_headers: Vec<SecretHeader>,
    with_proxy => proxy: ProxyChoice,
    with_no_redirect => no_redirect: bool,
});

/// Which proxy a request goes through, on every redirect it follows. This machine
/// (`localhost` and loopback addresses) is always reached directly.
///
/// Its `Debug` form leaves the address out.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ProxyChoice {
    /// What the user has set, or else what the system says.
    #[default]
    User,
    /// No proxy.
    Direct,
    /// This one.
    Url {
        /// An `http`, `https` or `socks5` address, with `user:password@` when it needs one;
        /// `host:port` alone means `http`. A request with anything else fails as `invalid`.
        url: String,
    },
}

impl fmt::Debug for ProxyChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::User => "User",
            Self::Direct => "Direct",
            Self::Url { .. } => "Url { .. }",
        })
    }
}

/// A header the main program fills in with one of the calling plugin's own secrets, so the
/// value never passes through the plugin's memory.
///
/// It is not sent along a redirect to another scheme, host or port, and over plain `http` it
/// is only sent to this machine (`localhost` or a loopback address): to any other host the
/// request goes without it. A request with one of these cannot set a `Host` header.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct SecretHeader {
    /// The header, such as `Authorization`. It replaces one of the same name in
    /// [`Request::headers`].
    pub name: String,
    /// The name the value was kept under with `secrets/v1`. When there is none the request
    /// fails with `not-found`.
    pub secret: String,
    /// The only host it may be sent to, such as `api.example.com`; `host:port` pins the port
    /// too. A request to any other host fails without being sent.
    pub host: String,
    /// Put in front of the value, such as `Bearer `.
    #[serde(default)]
    pub prefix: String,
}

impl SecretHeader {
    pub fn new(name: String, secret: String, host: String) -> Self {
        Self { name, secret, host, ..Self::default() }
    }
}

fuyu_api::setters!(SecretHeader { with_prefix => prefix: String });

/// A piece of a request body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Part {
    /// Text as it is.
    Text {
        /// The text.
        text: String,
    },
    /// Some of a file.
    File {
        /// The file.
        path: String,
        /// The first byte to send.
        #[serde(default)]
        offset: u64,
        /// How many bytes; all the rest when absent.
        #[serde(default)]
        length: Option<u64>,
        /// Encode as Base64 on the way.
        #[serde(default)]
        base64: bool,
    },
    /// Data the main program holds under a number, such as a screenshot.
    Blob {
        /// The number.
        id: u64,
        /// Encode as Base64 on the way.
        #[serde(default)]
        base64: bool,
    },
}

/// How the response body is cut into pieces.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Receive {
    /// Text as it arrives, never cutting a character in two.
    #[default]
    Text,
    /// Whole lines without their line ends.
    Lines,
    /// Bytes as Base64.
    Base64,
}

/// What tells whether a resource changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Validators {
    /// The `ETag` header.
    pub etag: Option<String>,
    /// The `Last-Modified` header.
    pub last_modified: Option<String>,
}

impl Validators {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Validators { with_etag => etag: Option<String>, with_last_modified => last_modified: Option<String> });

/// A piece of a response: one `Head`, then the body, then one `End`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[non_exhaustive]
pub enum Chunk {
    /// The status line and headers. A status such as 404 is not an error.
    #[serde(rename_all = "camelCase")]
    #[non_exhaustive]
    Head {
        /// The status code.
        status: u16,
        /// The address after redirects.
        url: String,
        /// Name and value.
        headers: Vec<(String, String)>,
        /// The status is 304: keep what you have.
        not_modified: bool,
        /// To send back in [`Request::unless`] next time.
        validators: Validators,
    },
    /// In [`Receive::Text`].
    #[non_exhaustive]
    Text {
        /// Some of the body.
        text: String,
    },
    /// In [`Receive::Lines`].
    #[non_exhaustive]
    Line {
        /// One line.
        line: String,
    },
    /// In [`Receive::Base64`].
    #[non_exhaustive]
    Bytes {
        /// Some of the body.
        data: String,
    },
    /// The body is complete.
    #[non_exhaustive]
    End {
        /// Bytes received.
        bytes: u64,
    },
    #[serde(untagged)]
    Unknown(#[serde(deserialize_with = "read_extension")] fuyu_api::Json),
}

impl Chunk {
    pub fn head(status: u16, url: String, headers: Vec<(String, String)>, not_modified: bool, validators: Validators) -> Self {
        Self::Head { status, url, headers, not_modified, validators }
    }

    pub fn text(text: String) -> Self {
        Self::Text { text }
    }

    pub fn line(line: String) -> Self {
        Self::Line { line }
    }

    pub fn bytes(data: String) -> Self {
        Self::Bytes { data }
    }

    pub fn end(bytes: u64) -> Self {
        Self::End { bytes }
    }
}

fn read_extension<'de, D: serde::Deserializer<'de>>(de: D) -> Result<fuyu_api::Json, D::Error> {
    fuyu_api::extension(de, &["head", "text", "line", "bytes", "end"])
}

service! {
    /// HTTP requests that follow the user's proxy and the system's certificates.
    pub trait Net as NetV1 = "net/v1" {
        /// Send a request, for an hour at most. Dropping the call breaks the connection.
        stream fn request(Request) -> Chunk, within 3600;
        /// The proxy a request to this `http` or `https` address would take now under
        /// [`ProxyChoice::User`], as `scheme://host:port` without any user name or password;
        /// `None` when it would go directly.
        async fn proxy_for(String) -> Option<String>;
    }
}

/// A network for plugin tests: it records requests and answers with what was queued by
/// [`FakeNet::answer`]; with nothing queued it is offline.
#[derive(Default)]
pub struct FakeNet {
    asked: Mutex<Vec<Request>>,
    answers: Mutex<VecDeque<Vec<Chunk>>>,
    proxy: Mutex<Option<String>>,
}

impl FakeNet {
    /// Queue the answer of the next request.
    pub fn answer(&self, chunks: Vec<Chunk>) {
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(chunks);
    }

    /// What [`Net::proxy_for`] answers from now on; it starts as `None`.
    pub fn go_through(&self, proxy: Option<String>) {
        *self.proxy.lock().unwrap_or_else(PoisonError::into_inner) = proxy;
    }

    /// Every request made so far.
    pub fn asked(&self) -> Vec<Request> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Net for FakeNet {
    fn request(
        &self,
        _caller: Caller,
        request: Request,
        out: Out<Chunk>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            self.asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request);
            let answer = self
                .answers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front();
            let Some(chunks) = answer else {
                return Err(Failure::new("unreachable", "offline"));
            };
            chunks.iter().try_for_each(|chunk| out.send(chunk))
        })
    }

    fn proxy_for(
        &self,
        _caller: Caller,
        _url: String,
    ) -> BoxFuture<'_, Result<Option<String>, Failure>> {
        Box::pin(async move {
            Ok(self
                .proxy
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone())
        })
    }
}
