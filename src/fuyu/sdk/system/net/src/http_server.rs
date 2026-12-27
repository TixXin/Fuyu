//! `http-server/v1`: requests from programs on this computer. The main program holds the ports and
//! the requests; a plugin hangs a path on one and answers.
//!
//! `mount` a path, then watch `request` and answer each with `respond`. Every request has to carry
//! the token of its mount as `Authorization: Bearer <token>`. A request nobody answers in time, or
//! whose plugin is turned off, gets the mount's fallback. Call `pending` at start: what is still
//! waiting comes back with the same id.

use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use fuyu_system_base::Content;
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
    pub const fn new(port: u16) -> Self {
        Self { port }
    }
}

/// A port that is listened on.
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
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Response {
    with_status => status: u16,
    with_headers => headers: Vec<(String, String)>,
    with_body => body: Option<Content>,
});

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
}

impl Mount {
    pub fn new(path: String, fallback: Response) -> Self {
        Self { path, fallback, ..Self::default() }
    }
}

fuyu_api::setters!(Mount { with_port => port: u16, with_hold_ms => hold_ms: u32 });

/// A mounted path.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Mounted {
    /// Where to send requests, such as `http://127.0.0.1:39271/hooks`.
    pub url: String,
    /// The port.
    pub port: u16,
    /// What requests must carry. It is new every time the main program starts; mounting the same
    /// path again keeps it.
    pub token: String,
}

impl Mounted {
    pub const fn new(url: String, port: u16, token: String) -> Self {
        Self { url, port, token }
    }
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
    pub const fn new(port: u16, path: String) -> Self {
        Self { port, path }
    }
}

/// Stop listening on a port of your own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Close {
    /// The port.
    pub port: u16,
}

impl Close {
    pub const fn new(port: u16) -> Self {
        Self { port }
    }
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
    /// The whole path, as sent.
    pub path: String,
    /// What follows `?`, as sent.
    pub query: String,
    /// Name in lower case and value, without the token.
    pub headers: Vec<(String, String)>,
    /// Text when it is UTF-8 and short. A blob is dropped when the request is over, so read it
    /// before you answer.
    pub body: Option<Content>,
    /// When it came.
    pub arrived_ms: u64,
    /// After this it gets the fallback.
    pub deadline_ms: u64,
}

impl Request {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Request {
    with_id => id: u64,
    with_port => port: u16,
    with_mount => mount: String,
    with_method => method: String,
    with_path => path: String,
    with_query => query: String,
    with_headers => headers: Vec<(String, String)>,
    with_body => body: Option<Content>,
    with_arrived_ms => arrived_ms: u64,
    with_deadline_ms => deadline_ms: u64,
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
    pub const fn new(id: u64, response: Response) -> Self {
        Self { id, response }
    }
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
    pub const fn new(id: u64, why: Why) -> Self {
        Self { id, why }
    }
}

mod pending_parts {
    use super::{Failure, MAX_WAITING, Request};
    use fuyu_api::{Parts, encode};

    pub(super) async fn send(parts: Parts, waiting: Vec<Request>) -> Result<Vec<u8>, Failure> {
        if let Some(body) = parts.fitting(&waiting)? {
            return Ok(body);
        }
        let count = waiting.len();
        for request in waiting {
            parts.deliver(encode(&[request])?).await?;
        }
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

/// A server for plugin tests: it records mounts and answers, and hands out the requests queued by
/// [`FakeHttpServer::wait_for_answer`] as pending.
#[derive(Default)]
pub struct FakeHttpServer {
    mounted: Mutex<Vec<Mount>>,
    answered: Mutex<Vec<Respond>>,
    waiting: Mutex<VecDeque<Request>>,
}

impl FakeHttpServer {
    /// Make a request pending until it is answered.
    pub fn wait_for_answer(&self, request: Request) {
        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(request);
    }

    /// Every mount made so far.
    pub fn mounted(&self) -> Vec<Mount> {
        self.mounted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Every answer given so far.
    pub fn answered(&self) -> Vec<Respond> {
        self.answered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

fn now<T: Send + 'static>(value: Result<T, Failure>) -> BoxFuture<'static, Result<T, Failure>> {
    Box::pin(async move { value })
}

impl HttpServer for FakeHttpServer {
    fn listen(
        &self,
        _caller: Caller,
        request: Listen,
    ) -> BoxFuture<'_, Result<Listening, Failure>> {
        let port = if request.port == 0 {
            50_000
        } else {
            request.port
        };
        now(Ok(Listening { port }))
    }

    fn mount(&self, _caller: Caller, request: Mount) -> BoxFuture<'_, Result<Mounted, Failure>> {
        let port = if request.port == 0 {
            39_271
        } else {
            request.port
        };
        let mounted = Mounted {
            url: format!("http://127.0.0.1:{port}{}", request.path),
            port,
            token: "test-token".to_owned(),
        };
        self.mounted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request);
        now(Ok(mounted))
    }

    fn unmount(&self, _caller: Caller, _request: Unmount) -> BoxFuture<'_, Result<(), Failure>> {
        now(Ok(()))
    }

    fn close(&self, _caller: Caller, _request: Close) -> BoxFuture<'_, Result<(), Failure>> {
        now(Ok(()))
    }

    fn respond(&self, _caller: Caller, request: Respond) -> BoxFuture<'_, Result<(), Failure>> {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        let before = waiting.len();
        waiting.retain(|one| one.id != request.id);
        if waiting.len() == before {
            return now(Err(Failure::new("gone", "nobody waits for it")));
        }
        self.answered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request);
        now(Ok(()))
    }

    fn pending(
        &self,
        _caller: Caller,
        _request: (),
    ) -> BoxFuture<'_, Result<Vec<Request>, Failure>> {
        let waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        now(Ok(waiting.iter().cloned().collect()))
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, task::{Context, Poll, Waker}};
    use fuyu_api::{Contract, MESSAGE_LIMIT, Parts};
    use super::*;

    fn ready<T>(mut future: BoxFuture<'_, T>) -> T {
        let Poll::Ready(value) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
            panic!("the fake answers at once");
        };
        value
    }

    #[test]
    fn pending_can_return_all_inline_bodies_across_the_wire() {
        let fake = Arc::new(FakeHttpServer::default());
        for id in 1..=MAX_WAITING as u64 {
            fake.wait_for_answer(Request {
                id,
                body: Some(Content::Text("x".repeat(MAX_INLINE))),
                ..Request::default()
            });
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
}
