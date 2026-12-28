use std::{
    fs,
    io::Read,
    path::Path,
    time::Duration,
};

use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine as _,
};
use ring::hmac;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};

use super::{
    reply::{self, Reading},
    trace::{Step, Trace},
    Fail,
};

pub(super) const SESSION_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_DISCOVERY_BYTES: u64 = 16 * 1024;
const MAX_FRAME_BYTES: u64 = 1024 * 1024;
const MAX_SKIPPED_FRAMES: usize = 64;
const MAX_NAME_BYTES: usize = 256;
const PROTOCOL: u64 = 1;
const SERVER_ROLE: &str = "wbipc-s";
const CLIENT_ROLE: &str = "wbipc-c";
const PIPE: &str = "wb.request";
const METHOD: &str = "http.fetch";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Query {
    Summary,
    EnterpriseUsage,
}

impl Query {
    pub(super) const fn path(self) -> &'static str {
        match self {
            Self::Summary => "/billing/meter/get-user-resource-summary",
            Self::EnterpriseUsage => "/v2/billing/meter/get-enterprise-user-usage",
        }
    }

    const fn step(self) -> Step {
        match self {
            Self::Summary => Step::Summary,
            Self::EnterpriseUsage => Step::EnterpriseUsage,
        }
    }
}

struct Discovery {
    endpoint: String,
    ticket: String,
}

#[cfg(windows)]
pub(super) type Channel = tokio::net::windows::named_pipe::NamedPipeClient;
#[cfg(target_os = "macos")]
pub(super) type Channel = tokio::net::UnixStream;

pub(super) async fn read(root: &Path, limit: Duration, trace: &mut Trace) -> Result<Reading, Fail> {
    read_from(root, limit, belongs_to_user, trace).await
}

pub(super) async fn read_from(root: &Path, limit: Duration, trusted: fn(&Channel) -> bool, trace: &mut Trace) -> Result<Reading, Fail> {
    trace.enter(Step::EndpointFile);
    let discovery = discover(root, trace)?;
    let answer = tokio::time::timeout(limit, async {
        trace.enter(Step::Pipe);
        let stream = connect(&discovery.endpoint, trace).await?;
        if !trusted(&stream) {
            trace.enter(Step::Peer);
            return Err(Fail::Untrusted);
        }
        let mut session = Session::open(stream, &discovery, trace).await?;
        if let Some(reading) = reply::summary(&session.post(Query::Summary).await?)? {
            return Ok(reading);
        }
        match session.post(Query::EnterpriseUsage).await {
            Ok(body) => reply::enterprise(&body),
            Err(Fail::RateLimited) => Err(Fail::RateLimited),
            Err(_) => Err(Fail::Unreported),
        }
    })
    .await;
    answer.unwrap_or_else(|_| {
        trace.timed_out();
        Err(Fail::Failed)
    })
}

fn discover(root: &Path, trace: &mut Trace) -> Result<Discovery, Fail> {
    let path = root.join("wbipc").join("endpoint.json");
    let meta = fs::symlink_metadata(&path).map_err(|error| failure_of(&error, trace))?;
    if !meta.is_file() || meta.len() > MAX_DISCOVERY_BYTES {
        return Err(Fail::Unrecognized);
    }
    if !owned_by_user(&meta) {
        return Err(Fail::Untrusted);
    }
    let mut bytes = Vec::new();
    fs::File::open(&path)
        .and_then(|file| file.take(MAX_DISCOVERY_BYTES).read_to_end(&mut bytes))
        .map_err(|error| failure_of(&error, trace))?;
    let found: Value = serde_json::from_slice(&bytes).map_err(|_| Fail::Unrecognized)?;
    let endpoint = short_text(&found["endpoint"]).ok_or(Fail::Unrecognized)?;
    let ticket = short_text(&found["ticket"]).ok_or(Fail::Unrecognized)?;
    if !is_local_endpoint(&endpoint) {
        return Err(Fail::Untrusted);
    }
    Ok(Discovery { endpoint, ticket })
}

fn short_text(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim();
    (!text.is_empty() && text.len() <= MAX_NAME_BYTES).then(|| text.to_string())
}

fn failure_of(error: &std::io::Error, trace: &mut Trace) -> Fail {
    trace.io(error);
    match error.kind() {
        std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused => Fail::NotRunning,
        std::io::ErrorKind::PermissionDenied => Fail::AccessDenied,
        _ => Fail::Failed,
    }
}

#[cfg(windows)]
fn owned_by_user(_meta: &fs::Metadata) -> bool {
    true
}

#[cfg(target_os = "macos")]
fn owned_by_user(meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    meta.uid() == fuyu_platform::macos::process::user_id() && meta.mode() & 0o022 == 0
}

#[cfg(windows)]
pub(super) fn is_local_endpoint(endpoint: &str) -> bool {
    endpoint
        .strip_prefix(r"\\.\pipe\wbipc-")
        .is_some_and(|id| !id.is_empty() && id.len() <= 128 && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')))
}

#[cfg(target_os = "macos")]
pub(super) fn is_local_endpoint(endpoint: &str) -> bool {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    let path = Path::new(endpoint);
    if !path.is_absolute() {
        return false;
    }
    match fs::symlink_metadata(path) {
        Ok(meta) => meta.file_type().is_socket() && meta.uid() == fuyu_platform::macos::process::user_id(),
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

#[cfg(windows)]
fn belongs_to_user(channel: &Channel) -> bool {
    use std::os::windows::io::AsHandle;
    fuyu_platform::win32::pipe_peer::server_is_current_user(channel.as_handle())
}

#[cfg(target_os = "macos")]
fn belongs_to_user(channel: &Channel) -> bool {
    channel.peer_cred().is_ok_and(|peer| peer.uid() == fuyu_platform::macos::process::user_id())
}

#[cfg(windows)]
async fn connect(endpoint: &str, trace: &mut Trace) -> Result<Channel, Fail> {
    use tokio::net::windows::named_pipe::ClientOptions;

    const PIPE_BUSY: i32 = 231;
    const BUSY_WAIT: Duration = Duration::from_millis(50);
    loop {
        match ClientOptions::new().open(endpoint) {
            Ok(pipe) => return Ok(pipe),
            Err(error) if error.raw_os_error() == Some(PIPE_BUSY) => tokio::time::sleep(BUSY_WAIT).await,
            Err(error) => return Err(failure_of(&error, trace)),
        }
    }
}

#[cfg(target_os = "macos")]
async fn connect(endpoint: &str, trace: &mut Trace) -> Result<Channel, Fail> {
    Channel::connect(endpoint).await.map_err(|error| failure_of(&error, trace))
}

pub(super) fn proof_message(role: &str, endpoint: &str, client_nonce: &str, server_nonce: &str) -> Vec<u8> {
    let mut message = Vec::new();
    for part in [role, "1", endpoint, client_nonce, server_nonce] {
        message.extend_from_slice(&u32::try_from(part.len()).unwrap_or(u32::MAX).to_be_bytes());
        message.extend_from_slice(part.as_bytes());
    }
    message
}

fn ticket_id(ticket: &str) -> String {
    Sha256::digest(ticket.as_bytes()).iter().take(8).map(|byte| format!("{byte:02x}")).collect()
}

struct Session<'a, S> {
    trace: &'a mut Trace,
    stream: BufReader<S>,
    channel: String,
    next_id: u64,
}

impl<'a, S: AsyncRead + AsyncWrite + Unpin> Session<'a, S> {
    async fn open(stream: S, discovery: &Discovery, trace: &'a mut Trace) -> Result<Self, Fail> {
        let mut session = Self { trace, stream: BufReader::new(stream), channel: String::new(), next_id: 1 };
        session.trace.enter(Step::Handshake);
        session.shake_hands(discovery).await?;
        session.trace.enter(Step::Channel);
        let pipe = session.call("broker/GetPipe", None, json!({ "pipe": PIPE })).await?;
        let methods = pipe["methods"].as_array().ok_or(Fail::Unrecognized)?;
        if !methods.iter().any(|method| method == METHOD) {
            return Err(Fail::SignedOut);
        }
        session.channel = short_text(&pipe["channel"]).ok_or(Fail::Unrecognized)?;
        Ok(session)
    }

    async fn shake_hands(&mut self, discovery: &Discovery) -> Result<(), Fail> {
        let mut nonce = [0u8; 16];
        getrandom::fill(&mut nonce).map_err(|_| Fail::Failed)?;
        let client_nonce = URL_SAFE_NO_PAD.encode(nonce);
        self.send(&json!({
            "type": "session_hello",
            "protocol_min": PROTOCOL,
            "protocol_max": PROTOCOL,
            "client_nonce": client_nonce,
            "ticket_id": ticket_id(&discovery.ticket),
            "client": { "kind": "external", "id": "fuyu", "version": "1" },
        }))
        .await?;

        let challenge = self.receive().await?;
        if challenge["type"] != "session_challenge" || !speaks_protocol(&challenge) {
            return Err(Fail::Unrecognized);
        }
        let server_nonce = short_text(&challenge["server_nonce"]).ok_or(Fail::Unrecognized)?;
        let stated = challenge["server_proof"].as_str().and_then(|proof| URL_SAFE_NO_PAD.decode(proof).ok()).ok_or(Fail::Unrecognized)?;
        let key = hmac::Key::new(hmac::HMAC_SHA256, discovery.ticket.as_bytes());
        hmac::verify(&key, &proof_message(SERVER_ROLE, &discovery.endpoint, &client_nonce, &server_nonce), &stated).map_err(|_| Fail::Untrusted)?;

        let proof = hmac::sign(&key, &proof_message(CLIENT_ROLE, &discovery.endpoint, &client_nonce, &server_nonce));
        self.send(&json!({ "type": "session_prove", "client_proof": URL_SAFE_NO_PAD.encode(proof.as_ref()) })).await?;
        let ack = self.receive().await?;
        if ack["type"] != "session_hello_ack" || !speaks_protocol(&ack) {
            return Err(Fail::Unrecognized);
        }
        Ok(())
    }

    async fn post(&mut self, query: Query) -> Result<Vec<u8>, Fail> {
        self.trace.enter(query.step());
        let method = format!("{}/{METHOD}", self.channel);
        let request = json!({
            "method": "POST",
            "path": query.path(),
            "headers": { "content-type": "application/json", "accept": "application/json" },
            "body_b64": STANDARD.encode(b"{}"),
        });
        let answer = self.call(&method, Some("call"), request).await?;
        let status = answer["status"].as_u64().ok_or(Fail::Unrecognized)?;
        self.trace.http(status);
        match status {
            200..=299 => answer["body_b64"].as_str().and_then(|body| STANDARD.decode(body).ok()).ok_or(Fail::Unrecognized),
            401 | 403 => Err(Fail::SignedOut),
            429 => Err(Fail::RateLimited),
            _ => Err(Fail::Failed),
        }
    }

    async fn call(&mut self, method: &str, mode: Option<&str>, params: Value) -> Result<Value, Fail> {
        let id = self.next_id;
        self.next_id += 1;
        let mut request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        if let Some(mode) = mode {
            request["mode"] = json!(mode);
        }
        self.send(&request).await?;
        for _ in 0..MAX_SKIPPED_FRAMES {
            let mut frame = self.receive().await?;
            if frame["id"].as_u64() != Some(id) {
                continue;
            }
            if !frame["error"].is_null() {
                self.trace.refusal(frame["error"]["code"].as_str());
                return Err(if frame["error"]["code"] == "E_NOT_CONNECTED" { Fail::SignedOut } else { Fail::Failed });
            }
            return Ok(frame["result"].take());
        }
        Err(Fail::Unrecognized)
    }

    async fn send(&mut self, frame: &Value) -> Result<(), Fail> {
        let line = format!("{frame}\n");
        let stream = self.stream.get_mut();
        stream.write_all(line.as_bytes()).await.map_err(|_| Fail::Failed)?;
        stream.flush().await.map_err(|_| Fail::Failed)
    }

    async fn receive(&mut self) -> Result<Value, Fail> {
        let mut line = Vec::new();
        let read = (&mut self.stream).take(MAX_FRAME_BYTES).read_until(b'\n', &mut line).await.map_err(|_| Fail::Failed)?;
        if read == 0 {
            return Err(Fail::Failed);
        }
        if line.last() != Some(&b'\n') {
            return Err(Fail::Unrecognized);
        }
        serde_json::from_slice(&line).map_err(|_| Fail::Unrecognized)
    }
}

fn speaks_protocol(frame: &Value) -> bool {
    frame["protocol"].is_null() || frame["protocol"].as_u64() == Some(PROTOCOL)
}
