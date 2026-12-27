//! `http-server/v1`: requests from programs on this computer. The main program holds the ports and
//! the requests; a plugin hangs a path on one and answers.
//!
//! `mount` a path, then watch `request` and answer each with `respond`. By default every request
//! carries the session token of its mount as `Authorization: Bearer <token>`; [`Mount::auth`] can
//! replace that secret with the plugin's own header token, path segment or HMAC-SHA-256 signature
//! check, while loopback `Host` and `Origin` checks always stay on. Unanswered requests get the
//! mount's fallback. Call `pending` at start to recover waiting requests with their original ids.

use std::{collections::{BTreeMap, VecDeque}, fmt, sync::{Mutex, PoisonError}};
use fuyu_api::{BoxFuture, Caller, Failure, service};
use fuyu_system_base::{Bytes as Raw, Content, Error};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "http-server/v1";
/// The largest request or response body.
pub const MAX_BODY: usize = 8 * 1024 * 1024;
/// A larger request body comes as a blob.
pub const MAX_INLINE: usize = 256 * 1024;
/// The largest body of a fallback.
pub const MAX_FALLBACK: usize = 64 * 1024;
/// The longest a request is held.
pub const MAX_HOLD_MS: u32 = 11 * 60 * 1000;
/// [`Mount::hold_ms`] when it is 0.
pub const HOLD_MS: u32 = 60 * 1000;
/// The most ports one plugin can listen on.
pub const MAX_PORTS: usize = 8;
/// The most paths one plugin can mount.
pub const MAX_MOUNTS: usize = 32;
/// The most requests waiting for one plugin; more are turned away.
pub const MAX_WAITING: usize = 64;
/// Shortest token or signing secret a plugin may set on [`Auth`].
pub const MIN_SECRET_LEN: usize = 16;
/// Longest token or signing secret a plugin may set on [`Auth`].
pub const MAX_SECRET_LEN: usize = 512;
/// Most [`SignedPart`] items in [`Auth::Hmac`].
pub const MAX_SIGNED_PARTS: usize = 16;

const LONGEST_PATH: usize = 256;
const MAX_PART_TEXT: usize = 256;
const MAX_PREFIX_LEN: usize = 64;
const FORBIDDEN_AUTH_HEADERS: &[&str] = &[
    "accept", "accept-encoding", "accept-language", "cache-control", "connection", "content-length", "content-type",
    "expect", "host", "if-modified-since", "if-none-match", "keep-alive", "origin", "pragma", "range", "referer",
    "te", "trailer", "transfer-encoding", "upgrade", "user-agent",
];

/// Event names.
pub mod event {
    /// A request came.
    pub const REQUEST: &str = "request";
    /// A request is over before it was answered here.
    pub const GONE: &str = "gone";
}

/// Listen on a port of your own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Listen {
    /// On the loopback address; 0 takes any free port.
    pub port: u16,
}
impl Listen {
    pub const fn new(port: u16) -> Self { Self { port } }
}

/// A port that is listened on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Listening {
    /// The port.
    pub port: u16,
}
impl Listening {
    pub const fn new(port: u16) -> Self { Self { port } }
}

/// What a request is answered with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Response {
    /// 200 to 599.
    pub status: u16,
    /// Name and value. The length and the connection headers are the main program's.
    pub headers: Vec<(String, String)>,
    /// Nothing when absent.
    pub body: Option<Content>,
}
impl Response {
    pub fn new() -> Self { Self::default() }
}
fuyu_api::setters!(Response {
    with_status => status: u16, with_headers => headers: Vec<(String, String)>, with_body => body: Option<Content>,
});

/// How an HMAC-SHA-256 signature is written in a request header.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum DigestEncoding {
    /// 64 hexadecimal digits, in upper or lower case.
    #[default]
    Hex,
    /// Base64, standard or URL-safe, with or without `=` padding.
    Base64,
}

/// One piece of the message verified by [`Auth::Hmac`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[non_exhaustive]
pub enum SignedPart {
    /// Literal UTF-8 bytes, at most 256 bytes.
    Text { text: String },
    /// One request header's value, matched without case; missing or repeated headers fail.
    Header { name: String },
    /// The HTTP method, such as `POST`.
    Method,
    /// The request path without `?` or query.
    Path,
    /// What follows `?` in the request target, or empty when absent.
    Query,
    /// The raw request body bytes.
    Body,
    /// The 64-digit lower-case hexadecimal SHA-256 of the raw request body.
    BodySha256,
}
impl SignedPart {
    /// Literal UTF-8 text included in the signed message.
    pub fn text(text: impl Into<String>) -> Self { Self::Text { text: text.into() } }
    /// One request header's value included in the signed message.
    pub fn header(name: impl Into<String>) -> Self { Self::Header { name: name.into() } }
}

/// How incoming requests on a [`Mount`] prove they carry its secret.
///
/// Authentication cannot be turned off: every mode checks either the session bearer token or a
/// secret of at least [`MIN_SECRET_LEN`] bytes supplied by the plugin. `Debug` leaves secrets out.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[non_exhaustive]
pub enum Auth {
    /// Random session bearer token in `Authorization: Bearer <token>`, kept across re-mounts.
    #[default]
    Session,
    /// The plugin's own token in `Authorization: Bearer <token>`.
    Bearer { token: String },
    /// The plugin's own token in a non-framing request header, such as `X-Webhook-Token`.
    Header {
        name: String,
        token: String,
        #[serde(default)]
        prefix: String,
    },
    /// The plugin's own token as the first path segment below [`Mount::path`]; [`Mounted::url`]
    /// includes `/<token>` and [`Request::path`] strips `/<token>`.
    Path { token: String },
    /// Verify an HMAC-SHA-256 signature in `header`; [`Mounted::token`] is empty.
    Hmac {
        header: String,
        secret: String,
        #[serde(default)]
        prefix: String,
        #[serde(default)]
        encoding: DigestEncoding,
        #[serde(default)]
        parts: Vec<SignedPart>,
    },
}

impl fmt::Debug for Auth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Session => f.write_str("Session"),
            Self::Bearer { .. } => f.write_str("Bearer { .. }"),
            Self::Path { .. } => f.write_str("Path { .. }"),
            Self::Header { name, prefix, .. } => f.debug_struct("Header").field("name", name).field("prefix", prefix).finish_non_exhaustive(),
            Self::Hmac { header, prefix, encoding, parts, .. } => f.debug_struct("Hmac")
                .field("header", header).field("prefix", prefix).field("encoding", encoding).field("parts", parts).finish_non_exhaustive(),
        }
    }
}

fn valid_header_name(name: &str) -> bool {
    (1..=128).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}
fn valid_auth_header(name: &str) -> bool {
    valid_header_name(name) && !FORBIDDEN_AUTH_HEADERS.iter().any(|bad| bad.eq_ignore_ascii_case(name))
}
fn valid_token(token: &str, longest: usize) -> bool {
    (MIN_SECRET_LEN..=longest).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_graphic())
}
fn valid_prefix(prefix: &str) -> bool {
    prefix.len() <= MAX_PREFIX_LEN && !prefix.starts_with(' ') && prefix.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

impl Auth {
    /// Use a random session bearer token generated by the main program.
    pub const fn session() -> Self { Self::Session }
    /// Expect `Authorization: Bearer <token>` with the plugin's own token.
    pub fn bearer(token: impl Into<String>) -> Self { Self::Bearer { token: token.into() } }
    /// Expect the plugin's own token in header `name`.
    pub fn header(name: impl Into<String>, token: impl Into<String>) -> Self { Self::Header { name: name.into(), token: token.into(), prefix: String::new() } }
    /// Expect the plugin's own token as the first path segment under [`Mount::path`].
    pub fn path(token: impl Into<String>) -> Self { Self::Path { token: token.into() } }
    /// Verify an HMAC-SHA-256 signature in `header` with `secret`.
    pub fn hmac(header: impl Into<String>, secret: impl Into<String>) -> Self {
        Self::Hmac { header: header.into(), secret: secret.into(), prefix: String::new(), encoding: DigestEncoding::Hex, parts: Vec::new() }
    }
    /// Set `prefix` on [`Auth::Header`] or [`Auth::Hmac`].
    #[must_use]
    pub fn with_prefix(mut self, value: impl Into<String>) -> Self {
        if let Self::Header { prefix, .. } | Self::Hmac { prefix, .. } = &mut self { *prefix = value.into(); }
        self
    }
    /// Set `encoding` on [`Auth::Hmac`].
    #[must_use]
    pub fn with_encoding(mut self, value: DigestEncoding) -> Self {
        if let Self::Hmac { encoding, .. } = &mut self { *encoding = value; }
        self
    }
    /// Set `parts` on [`Auth::Hmac`].
    #[must_use]
    pub fn with_parts(mut self, value: Vec<SignedPart>) -> Self {
        if let Self::Hmac { parts, .. } = &mut self { *parts = value; }
        self
    }

    /// Check that the authentication rule carries a valid secret and header or path settings.
    pub fn validate(&self) -> Result<(), Failure> {
        let bad = |msg: &str| Err(Error::invalid(msg).into());
        match self {
            Self::Session => Ok(()),
            Self::Bearer { token } if valid_token(token, MAX_SECRET_LEN) => Ok(()),
            Self::Bearer { .. } => bad("bearer token must be 16 to 512 graphic ASCII bytes"),
            Self::Header { name, token, prefix } => {
                if !valid_auth_header(name) { return bad("auth header must be a valid non-framing header name"); }
                if !valid_token(token, MAX_SECRET_LEN) { return bad("header token must be 16 to 512 graphic ASCII bytes"); }
                if !valid_prefix(prefix) { return bad("header prefix must be at most 64 printable ASCII bytes"); }
                Ok(())
            }
            Self::Path { token }
                if valid_token(token, LONGEST_PATH) && !token.bytes().any(|b| matches!(b, b'/' | b'?' | b'#')) => Ok(()),
            Self::Path { .. } => bad("path token must be 16 to 256 URL-safe ASCII bytes without /, ? or #"),
            Self::Hmac { header, secret, prefix, parts, .. } => {
                if !valid_auth_header(header) { return bad("signature header must be a valid non-framing header name"); }
                if !(MIN_SECRET_LEN..=MAX_SECRET_LEN).contains(&secret.len()) || secret.trim().is_empty() {
                    return bad("HMAC secret must be 16 to 512 non-blank UTF-8 bytes");
                }
                if !valid_prefix(prefix) { return bad("signature prefix must be at most 64 printable ASCII bytes"); }
                if parts.len() > MAX_SIGNED_PARTS { return bad("HMAC signed parts exceed limit"); }
                if !parts.is_empty() && !parts.iter().any(|p| matches!(p, SignedPart::Body | SignedPart::BodySha256)) {
                    return bad("HMAC signed parts must include body or bodySha256");
                }
                for part in parts {
                    match part {
                        SignedPart::Text { text } if text.len() > MAX_PART_TEXT => return bad("HMAC literal text exceeds 256 bytes"),
                        SignedPart::Header { name } if !valid_header_name(name) => return bad("HMAC signed header name is invalid"),
                        _ => {}
                    }
                }
                Ok(())
            }
        }
    }
}

/// Take the requests below one path.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Mount {
    /// A port you listen on, or 0 for the port the main program keeps for all plugins.
    #[serde(default)]
    pub port: u16,
    /// Such as `/hooks`: it takes `/hooks` and everything below it. `/` takes everything.
    pub path: String,
    /// How long a request waits for you, at most [`MAX_HOLD_MS`]; 0 means [`HOLD_MS`].
    #[serde(default)]
    pub hold_ms: u32,
    /// The answer when you give none.
    pub fallback: Response,
    /// How requests prove they carry this mount's secret.
    #[serde(default)]
    pub auth: Auth,
}
impl Mount {
    pub fn new(path: String, fallback: Response) -> Self { Self { path, fallback, ..Self::default() } }
}
fuyu_api::setters!(Mount { with_port => port: u16, with_hold_ms => hold_ms: u32, with_auth => auth: Auth });

/// A mounted path.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Mounted {
    /// Where to send requests, such as `http://127.0.0.1:39271/hooks` (with `/<token>` for [`Auth::Path`]).
    pub url: String,
    /// The port.
    pub port: u16,
    /// What requests must carry (session or custom token, or empty for [`Auth::Hmac`]).
    pub token: String,
}
impl Mounted {
    pub const fn new(url: String, port: u16, token: String) -> Self { Self { url, port, token } }
}
fuyu_api::setters!(Mounted { with_token => token: String });

/// Give a path back.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Unmount {
    /// As in [`Mount::port`].
    pub port: u16,
    /// As in [`Mount::path`].
    pub path: String,
}
impl Unmount {
    pub const fn new(port: u16, path: String) -> Self { Self { port, path } }
}

/// Stop listening on a port of your own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Close {
    /// The port.
    pub port: u16,
}
impl Close {
    pub const fn new(port: u16) -> Self { Self { port } }
}

/// A request that waits for an answer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Request {
    /// Answer with this.
    pub id: u64,
    /// The port it came to.
    pub port: u16,
    /// The mounted path it fell under.
    pub mount: String,
    /// Such as `POST`.
    pub method: String,
    /// The whole path, as sent (or with `/<token>` stripped under [`Auth::Path`]).
    pub path: String,
    /// What follows `?`, as sent.
    pub query: String,
    /// Name in lower case and value, without the token header.
    pub headers: Vec<(String, String)>,
    /// Text when UTF-8 and short; blobs drop when the request ends, so read before answering.
    pub body: Option<Content>,
    /// When it came.
    pub arrived_ms: u64,
    /// After this it gets the fallback.
    pub deadline_ms: u64,
}
impl Request {
    pub fn new() -> Self { Self::default() }
}
fuyu_api::setters!(Request {
    with_id => id: u64, with_port => port: u16, with_mount => mount: String, with_method => method: String,
    with_path => path: String, with_query => query: String, with_headers => headers: Vec<(String, String)>,
    with_body => body: Option<Content>, with_arrived_ms => arrived_ms: u64, with_deadline_ms => deadline_ms: u64,
});

/// The answer to one request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Respond {
    /// The request.
    pub id: u64,
    /// The answer.
    pub response: Response,
}
impl Respond {
    pub const fn new(id: u64, response: Response) -> Self { Self { id, response } }
}

/// Why a request is over.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Why {
    /// The other end hung up.
    #[default]
    Away,
    /// The time to answer ran out and it got the fallback.
    Late,
    #[serde(other)]
    Unknown,
}

/// Nobody waits for your answer to this request any more.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Gone {
    /// The request.
    pub id: u64,
    /// Why.
    pub why: Why,
}
impl Gone {
    pub const fn new(id: u64, why: Why) -> Self { Self { id, why } }
}

mod pending_parts {
    use super::{Failure, MAX_WAITING, Request};
    use fuyu_api::{Parts, encode};

    pub(super) async fn send(parts: Parts, waiting: Vec<Request>) -> Result<Vec<u8>, Failure> {
        if let Some(body) = parts.fitting(&waiting)? { return Ok(body); }
        let count = waiting.len();
        for request in waiting { parts.deliver(encode(&[request])?).await?; }
        encode(&count)
    }

    pub(super) fn join(whole: &mut Vec<Request>, part: Vec<Request>) -> Result<(), Failure> {
        if whole.len() + part.len() > MAX_WAITING {
            return Err(Failure::new(Failure::TOO_LARGE, "too many pending requests"));
        }
        whole.extend(part);
        Ok(())
    }
}

service! {
    /// Requests from programs on this computer.
    pub trait HttpServer as HttpServerV1 = "http-server/v1" {
        /// Listen on a port of your own. Fails with `busy` when another program has it.
        async fn listen(Listen) -> Listening;
        /// Take the requests below a path.
        async fn mount(Mount) -> Mounted;
        /// Give a path back; what waits under it gets the fallback.
        async fn unmount(Unmount) -> ();
        /// Stop listening on a port; what waits there gets the fallback.
        async fn close(Close) -> ();
        /// Answer one request. Fails with `gone` when nobody waits for it any more.
        async fn respond(Respond) -> ();
        /// 返回仍在等待的请求。超过单条消息上限时按请求分段传回，顺序不变。
        async fn pending(()) -> Vec<Request>, split pending_parts;
        /// A request came.
        event request -> Request;
        /// A request is over before you answered it.
        event gone -> Gone;
    }
}

#[derive(Clone)]
struct FakeRoute {
    auth: Auth,
    session_token: String,
    hold_ms: u32,
}

/// A server for plugin tests: it records mounts and answers, checks incoming requests with
/// [`FakeHttpServer::send`], and hands out waiting requests as pending.
#[derive(Default)]
pub struct FakeHttpServer {
    mounted: Mutex<Vec<Mount>>,
    routes: Mutex<BTreeMap<(u16, String), FakeRoute>>,
    answered: Mutex<Vec<Respond>>,
    waiting: Mutex<VecDeque<Request>>,
    next_id: Mutex<u64>,
}

impl FakeHttpServer {
    /// Make a request pending until it is answered.
    pub fn wait_for_answer(&self, request: Request) {
        let mut next = self.next_id.lock().unwrap_or_else(PoisonError::into_inner);
        *next = (*next).max(request.id);
        drop(next);
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner).push_back(request);
    }

    /// Simulate an incoming HTTP request to `port` and `target` (such as `"/hooks/ask?who=me"`).
    pub fn send(&self, port: u16, method: &str, target: &str, headers: &[(&str, &str)], body: &[u8]) -> Result<Request, u16> {
        let port = if port == 0 { 39_271 } else { port };
        check_fake_host(port, headers)?;
        let (raw_path, query) = target.split_once('?').unwrap_or((target, ""));
        let (mount, route) = find_fake_route(&self.routes.lock().unwrap_or_else(PoisonError::into_inner), port, raw_path).ok_or(401u16)?;
        let (clean_path, stripped) = verify_fake_auth(&mount, &route, method, raw_path, query, headers, body)?;
        let content = match std::str::from_utf8(body) {
            Ok(text) if body.len() <= MAX_INLINE => Content::Text(text.to_owned()),
            _ => Content::Bytes(Raw(body.to_vec())),
        };
        let passed = headers.iter()
            .filter(|(n, _)| stripped.is_none_or(|s| !n.eq_ignore_ascii_case(s)))
            .map(|(n, v)| (n.to_ascii_lowercase(), (*v).to_owned())).collect();
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        if waiting.len() >= MAX_WAITING { return Err(503); }
        let mut next = self.next_id.lock().unwrap_or_else(PoisonError::into_inner);
        *next += 1;
        let hold = if route.hold_ms == 0 { HOLD_MS } else { route.hold_ms };
        let req = Request::new().with_id(*next).with_port(port).with_mount(mount).with_method(method.to_owned())
            .with_path(clean_path).with_query(query.to_owned()).with_headers(passed)
            .with_body(Some(content)).with_deadline_ms(u64::from(hold));
        waiting.push_back(req.clone());
        Ok(req)
    }

    /// Every mount made so far.
    pub fn mounted(&self) -> Vec<Mount> { self.mounted.lock().unwrap_or_else(PoisonError::into_inner).clone() }
    /// Every answer given so far.
    pub fn answered(&self) -> Vec<Respond> { self.answered.lock().unwrap_or_else(PoisonError::into_inner).clone() }
}

fn normalize_mount_path(written: &str) -> Result<String, Failure> {
    if !written.starts_with('/') || written.len() > LONGEST_PATH || !written.bytes().all(|b| b.is_ascii_graphic() && b != b'?' && b != b'#') {
        return Err(Error::invalid("a mounted path starts with / and has no spaces, ? or #").into());
    }
    let trimmed = written.trim_end_matches('/');
    Ok(if trimmed.is_empty() { "/" } else { trimmed }.to_owned())
}

fn constant_same(a: &[u8], b: &[u8]) -> bool { a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0 }

fn single_header<'a>(headers: &'a [(&str, &str)], wanted: &str) -> Option<&'a str> {
    let mut all = headers.iter().filter(|(n, _)| n.eq_ignore_ascii_case(wanted));
    let (_, value) = all.next()?;
    all.next().is_none().then_some(*value)
}

fn strip_header_prefix<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    if prefix.is_empty() { return Some(value); }
    if prefix.ends_with(' ') { value.get(prefix.len()..).filter(|_| value[..prefix.len()].eq_ignore_ascii_case(prefix)) } else { value.strip_prefix(prefix) }
}

fn check_fake_host(port: u16, headers: &[(&str, &str)]) -> Result<(), u16> {
    if headers.iter().any(|(n, _)| n.eq_ignore_ascii_case("origin")) { return Err(403); }
    let mut hosts = headers.iter().filter(|(n, _)| n.eq_ignore_ascii_case("host"));
    if let Some((_, host)) = hosts.next() {
        let ours = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
        if hosts.next().is_some() || !ours.iter().any(|one| one.eq_ignore_ascii_case(host)) { return Err(403); }
    }
    Ok(())
}

fn find_fake_route(routes: &BTreeMap<(u16, String), FakeRoute>, port: u16, path: &str) -> Option<(String, FakeRoute)> {
    routes.iter()
        .filter(|((p, m), _)| *p == port && (m == "/" || path.strip_prefix(m.as_str()).is_some_and(|r| r.is_empty() || r.starts_with('/'))))
        .max_by_key(|((_, m), _)| m.len())
        .map(|((_, m), r)| (m.clone(), r.clone()))
}

fn match_path_token(mount: &str, path: &str, token: &str) -> Option<String> {
    let base = if mount == "/" { "" } else { mount };
    let after = path.strip_prefix(base)?.strip_prefix('/')?;
    let (segment, tail) = after.split_once('/').map_or((after, None), |(s, t)| (s, Some(t)));
    constant_same(segment.as_bytes(), token.as_bytes()).then(|| match tail {
        Some(tail) => format!("{base}/{tail}"),
        None => if base.is_empty() { "/".to_owned() } else { base.to_owned() },
    })
}
fn decode_hex_32(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 { return None; }
    let hex = |b: u8| match b { b'0'..=b'9' => Some(b - b'0'), b'a'..=b'f' => Some(b - b'a' + 10), b'A'..=b'F' => Some(b - b'A' + 10), _ => None };
    let (bytes, mut out) = (text.as_bytes(), [0u8; 32]);
    for (i, slot) in out.iter_mut().enumerate() { *slot = (hex(bytes[i * 2])? << 4) | hex(bytes[i * 2 + 1])?; }
    Some(out)
}
fn decode_base64_32(text: &str) -> Option<[u8; 32]> {
    let raw = match text.len() { 44 if text.ends_with('=') => &text.as_bytes()[..43], 43 => text.as_bytes(), _ => return None };
    if (raw.contains(&b'-') || raw.contains(&b'_')) && (raw.contains(&b'+') || raw.contains(&b'/')) { return None; }
    let mut s = [0u8; 43];
    for (i, &b) in raw.iter().enumerate() {
        s[i] = match b { b'A'..=b'Z' => b - b'A', b'a'..=b'z' => b - b'a' + 26, b'0'..=b'9' => b - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, _ => return None };
    }
    if s[42] & 0b11 != 0 { return None; }
    let mut out = [0u8; 32];
    for g in 0..10 {
        let q = &s[g * 4..g * 4 + 4];
        let v = (u32::from(q[0]) << 18) | (u32::from(q[1]) << 12) | (u32::from(q[2]) << 6) | u32::from(q[3]);
        [out[g * 3], out[g * 3 + 1], out[g * 3 + 2]] = [(v >> 16) as u8, (v >> 8) as u8, v as u8];
    }
    let tail = (u32::from(s[40]) << 18) | (u32::from(s[41]) << 12) | (u32::from(s[42]) << 6);
    [out[30], out[31]] = [(tail >> 16) as u8, (tail >> 8) as u8];
    Some(out)
}
fn sha256(chunks: &[&[u8]]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let compress = |state: &mut [u32; 8], blk: &[u8; 64]| {
        let mut w = [0u32; 64];
        for i in 0..16 { w[i] = u32::from_be_bytes([blk[i * 4], blk[i * 4 + 1], blk[i * 4 + 2], blk[i * 4 + 3]]); }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *state;
        for i in 0..64 {
            let t1 = hh.wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25)).wrapping_add((e & f) ^ ((!e) & g)).wrapping_add(K[i]).wrapping_add(w[i]);
            let t2 = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22)).wrapping_add((a & b) ^ (a & c) ^ (b & c));
            [hh, g, f, e, d, c, b, a] = [g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2)];
        }
        for (slot, add) in state.iter_mut().zip([a, b, c, d, e, f, g, hh]) { *slot = slot.wrapping_add(add); }
    };
    let (mut buf, mut used, mut total) = ([0u8; 64], 0usize, 0u64);
    for chunk in chunks {
        total += chunk.len() as u64;
        let mut rest = *chunk;
        while !rest.is_empty() {
            let take = (64 - used).min(rest.len());
            buf[used..used + take].copy_from_slice(&rest[..take]);
            used += take;
            rest = &rest[take..];
            if used == 64 { compress(&mut h, &buf); used = 0; }
        }
    }
    buf[used] = 0x80;
    used += 1;
    if used > 56 { buf[used..64].fill(0); compress(&mut h, &buf); used = 0; }
    buf[used..56].fill(0);
    buf[56..64].copy_from_slice(&(total * 8).to_be_bytes());
    compress(&mut h, &buf);
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() { out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes()); }
    out
}
fn hmac_sha256(key: &[u8], pieces: &[&[u8]]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 { block[..32].copy_from_slice(&sha256(&[key])); } else { block[..key.len()].copy_from_slice(key); }
    let ipad = block.map(|b| b ^ 0x36);
    let mut inner = Vec::with_capacity(pieces.len() + 1);
    inner.push(&ipad[..]);
    inner.extend_from_slice(pieces);
    sha256(&[&block.map(|b| b ^ 0x5c), &sha256(&inner)])
}

fn verify_fake_auth<'a>(
    mount: &str, route: &'a FakeRoute, method: &str, path: &str, query: &str, headers: &[(&str, &str)], body: &[u8],
) -> Result<(String, Option<&'a str>), u16> {
    let head = match &route.auth {
        Auth::Session | Auth::Bearer { .. } => {
            let expected = match &route.auth { Auth::Bearer { token } => token, _ => &route.session_token };
            strip_header_prefix(single_header(headers, "authorization").ok_or(401u16)?, "Bearer ")
                .filter(|given| constant_same(given.as_bytes(), expected.as_bytes()))
                .map(|_| (path.to_owned(), Some("authorization")))
        }
        Auth::Header { name, token, prefix } => strip_header_prefix(single_header(headers, name).ok_or(401u16)?, prefix)
            .filter(|given| constant_same(given.as_bytes(), token.as_bytes()))
            .map(|_| (path.to_owned(), Some(name.as_str()))),
        Auth::Path { token } => match_path_token(mount, path, token).map(|clean| (clean, None)),
        Auth::Hmac { header, secret, prefix, encoding, parts } => {
            let encoded = strip_header_prefix(single_header(headers, header).ok_or(401u16)?, prefix).ok_or(401u16)?;
            let given = match encoding { DigestEncoding::Hex => decode_hex_32(encoded), DigestEncoding::Base64 => decode_base64_32(encoded) }.ok_or(401u16)?;
            for part in parts { if let SignedPart::Header { name } = part { single_header(headers, name).ok_or(401u16)?; } }
            if body.len() > MAX_BODY { return Err(413); }
            let body_hex: String = if parts.contains(&SignedPart::BodySha256) { sha256(&[body]).iter().map(|b| format!("{b:02x}")).collect() } else { String::new() };
            let mut pieces: Vec<&[u8]> = if parts.is_empty() { vec![body] } else { Vec::with_capacity(parts.len()) };
            for part in parts {
                pieces.push(match part {
                    SignedPart::Text { text } => text.as_bytes(),
                    SignedPart::Header { name } => single_header(headers, name).ok_or(401u16)?.as_bytes(),
                    SignedPart::Method => method.as_bytes(),
                    SignedPart::Path => path.as_bytes(),
                    SignedPart::Query => query.as_bytes(),
                    SignedPart::Body => body,
                    SignedPart::BodySha256 => body_hex.as_bytes(),
                });
            }
            return constant_same(&given, &hmac_sha256(secret.as_bytes(), &pieces)).then(|| (path.to_owned(), None)).ok_or(401u16);
        }
    }.ok_or(401u16)?;
    if body.len() > MAX_BODY { return Err(413); }
    Ok(head)
}

fn now<T: Send + 'static>(value: Result<T, Failure>) -> BoxFuture<'static, Result<T, Failure>> {
    Box::pin(async move { value })
}

impl HttpServer for FakeHttpServer {
    fn listen(&self, _caller: Caller, request: Listen) -> BoxFuture<'_, Result<Listening, Failure>> {
        now(Ok(Listening { port: if request.port == 0 { 50_000 } else { request.port } }))
    }

    fn mount(&self, _caller: Caller, request: Mount) -> BoxFuture<'_, Result<Mounted, Failure>> {
        let path = match normalize_mount_path(&request.path) { Ok(p) => p, Err(e) => return now(Err(e)) };
        if request.hold_ms > MAX_HOLD_MS { return now(Err(Error::invalid("hold_ms exceeds MAX_HOLD_MS").into())); }
        if let Err(e) = request.auth.validate() { return now(Err(e)); }
        let port = if request.port == 0 { 39_271 } else { request.port };
        let mut routes = self.routes.lock().unwrap_or_else(PoisonError::into_inner);
        let session_token = routes.get(&(port, path.clone())).filter(|prev| matches!(prev.auth, Auth::Session))
            .map_or_else(|| "test-token".to_owned(), |prev| prev.session_token.clone());
        let base_url = format!("http://127.0.0.1:{port}{path}");
        let (url, token) = match &request.auth {
            Auth::Session => (base_url, session_token.clone()),
            Auth::Bearer { token } | Auth::Header { token, .. } => (base_url, token.clone()),
            Auth::Path { token } => (format!("http://127.0.0.1:{port}{}/{token}", if path == "/" { "" } else { &path }), token.clone()),
            Auth::Hmac { .. } => (base_url, String::new()),
        };
        routes.insert((port, path), FakeRoute { auth: request.auth.clone(), session_token, hold_ms: request.hold_ms });
        drop(routes);
        self.mounted.lock().unwrap_or_else(PoisonError::into_inner).push(request);
        now(Ok(Mounted { url, port, token }))
    }

    fn unmount(&self, _caller: Caller, request: Unmount) -> BoxFuture<'_, Result<(), Failure>> {
        if let Ok(path) = normalize_mount_path(&request.path) {
            let port = if request.port == 0 { 39_271 } else { request.port };
            self.routes.lock().unwrap_or_else(PoisonError::into_inner).remove(&(port, path));
        }
        now(Ok(()))
    }

    fn close(&self, _caller: Caller, request: Close) -> BoxFuture<'_, Result<(), Failure>> {
        self.routes.lock().unwrap_or_else(PoisonError::into_inner).retain(|(p, _), _| *p != request.port);
        now(Ok(()))
    }

    fn respond(&self, _caller: Caller, request: Respond) -> BoxFuture<'_, Result<(), Failure>> {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        let before = waiting.len();
        waiting.retain(|one| one.id != request.id);
        if waiting.len() == before { return now(Err(Failure::new("gone", "nobody waits for it"))); }
        self.answered.lock().unwrap_or_else(PoisonError::into_inner).push(request);
        now(Ok(()))
    }

    fn pending(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<Request>, Failure>> {
        now(Ok(self.waiting.lock().unwrap_or_else(PoisonError::into_inner).iter().cloned().collect()))
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, task::{Context, Poll, Waker}};
    use fuyu_api::{Contract, MESSAGE_LIMIT, Parts};
    use super::*;

    fn ready<T>(mut future: BoxFuture<'_, T>) -> T {
        let Poll::Ready(value) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) else { panic!("pending"); };
        value
    }

    #[test]
    fn pending_can_return_all_inline_bodies_across_the_wire() {
        let fake = Arc::new(FakeHttpServer::default());
        for id in 1..=MAX_WAITING as u64 {
            fake.wait_for_answer(Request { id, body: Some(Content::Text("x".repeat(MAX_INLINE))), ..Request::default() });
        }
        let wire = HttpServerV1::serve(fake);
        let check = Parts::new(Arc::new(|part| assert!(part.len() < MESSAGE_LIMIT)));
        let end = ready(wire.call(Caller::default(), "pending", b"null".to_vec(), check)).unwrap();
        assert!(end.len() < MESSAGE_LIMIT);
        let got = ready(HttpServerV1::proxy(wire).pending(Caller::default(), ())).unwrap();
        assert_eq!(got.len(), MAX_WAITING);
        for (at, request) in got.into_iter().enumerate() {
            assert_eq!(request.id, at as u64 + 1);
            assert_eq!(request.body, Some(Content::Text("x".repeat(MAX_INLINE))));
        }
    }

    #[test]
    fn auth_cannot_be_blank_weak_or_placed_on_framing_headers() {
        for bad in [
            Auth::bearer("short"), Auth::bearer("has space inside123"), Auth::header("Host", "0123456789abcdef"),
            Auth::header("Content-Type", "application/json"), Auth::path("bad/segment/token12"),
            Auth::hmac("Origin", "0123456789abcdef"), Auth::hmac("x-sig", "                "),
            Auth::hmac("x-sig", "\u{3000}".repeat(6)), Auth::hmac("x-sig", "0123456789abcdef").with_parts(vec![SignedPart::Method]),
        ] {
            assert_eq!(bad.validate().unwrap_err().code, Failure::BAD_PARAMS, "{bad:?}");
        }
        let secret = "top-secret-key-012345";
        assert!(!format!("{:?}", Auth::bearer(secret)).contains(secret));
        assert!(!format!("{:?}", Auth::hmac("x-sig", secret)).contains(secret));
    }

    #[test]
    fn fake_server_simulates_header_path_and_hmac_mounts() {
        assert_eq!(hmac_sha256(b"Jefe", &[b"what do ya want for nothing?"]), decode_hex_32("5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843").unwrap());
        let (fake, fallback, path_tok) = (FakeHttpServer::default(), Response::new().with_status(504), "path-secret-01234567");
        let mounted = ready(fake.mount(Caller::default(), Mount::new("/hooks".into(), fallback.clone()).with_auth(Auth::path(path_tok)))).unwrap();
        assert_eq!(mounted.url, format!("http://127.0.0.1:39271/hooks/{path_tok}"));
        assert_eq!(fake.send(39_271, "POST", "/hooks", &[], b"{}"), Err(401));
        let req = fake.send(39_271, "POST", &format!("/hooks/{path_tok}/push?a=1"), &[], b"{}").unwrap();
        assert_eq!((req.path.as_str(), req.query.as_str()), ("/hooks/push", "a=1"));
        let key = "0123456789abcdef0123456789abcdef";
        let mounted = ready(fake.mount(Caller::default(), Mount::new("/signed".into(), fallback).with_auth(Auth::hmac("x-hub-signature-256", key).with_prefix("sha256=")))).unwrap();
        assert!(mounted.token.is_empty());
        let header = format!("sha256={}", hmac_sha256(key.as_bytes(), &[b"hello"]).iter().map(|b| format!("{b:02x}")).collect::<String>());
        assert_eq!(fake.send(39_271, "POST", "/signed", &[("x-hub-signature-256", &header)], b"tampered"), Err(401));
        let ok = fake.send(39_271, "POST", "/signed", &[("Host", "127.0.0.1:39271"), ("x-hub-signature-256", &header)], b"hello").unwrap();
        assert!(ok.headers.iter().any(|(n, v)| n == "host" && v == "127.0.0.1:39271"));
        assert_eq!(fake.send(39_271, "POST", "/signed", &[("x-hub-signature-256", &header)], &vec![b'a'; MAX_BODY + 1]), Err(413));
        assert_eq!(fake.send(39_271, "POST", "/signed", &[("Origin", "https://evil.example"), ("x-hub-signature-256", &header)], b"hello"), Err(403));
        ready(fake.respond(Caller::default(), Respond::new(ok.id, Response::new().with_status(200)))).unwrap();
    }
}
