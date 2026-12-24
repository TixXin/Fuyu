//! `net/v1`: HTTP requests that follow the user's proxy and the system's certificates.

use std::{
    collections::VecDeque,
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
pub struct Request {
    /// `GET` when empty.
    pub method: String,
    /// An `http` or `https` address. A plugin reaches only the hosts its manifest lists, and this
    /// computer and the local network only when it may; redirects are judged the same way.
    pub url: String,
    /// Name and value.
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
}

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
pub struct Validators {
    /// The `ETag` header.
    pub etag: Option<String>,
    /// The `Last-Modified` header.
    pub last_modified: Option<String>,
}

/// A piece of a response: one `Head`, then the body, then one `End`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Chunk {
    /// The status line and headers. A status such as 404 is not an error.
    #[serde(rename_all = "camelCase")]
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
    Text {
        /// Some of the body.
        text: String,
    },
    /// In [`Receive::Lines`].
    Line {
        /// One line.
        line: String,
    },
    /// In [`Receive::Base64`].
    Bytes {
        /// Some of the body.
        data: String,
    },
    /// The body is complete.
    End {
        /// Bytes received.
        bytes: u64,
    },
}

service! {
    /// HTTP requests that follow the user's proxy and the system's certificates.
    pub trait Net as NetV1 = "net/v1" {
        /// Send a request. Dropping the call breaks the connection.
        stream fn request(Request) -> Chunk;
    }
}

/// A network for plugin tests: it records requests and answers with what was queued by
/// [`FakeNet::answer`]; with nothing queued it is offline.
#[derive(Default)]
pub struct FakeNet {
    asked: Mutex<Vec<Request>>,
    answers: Mutex<VecDeque<Vec<Chunk>>>,
}

impl FakeNet {
    /// Queue the answer of the next request.
    pub fn answer(&self, chunks: Vec<Chunk>) {
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(chunks);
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
}
