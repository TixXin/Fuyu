use std::{
    collections::HashMap,
    fmt,
    io::{BufRead, BufReader, Read, Write},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Mutex, MutexGuard,
    },
    thread,
    time::Duration,
};

use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, Visitor};
use serde_json::{json, Value};

use crate::serve::{self, Serve, Session};

pub const PROTOCOL: u64 = 2;

#[derive(Debug, Clone, PartialEq)]
pub enum RpcError {
    PeerGone(String),
    Timeout { method: String, after: Duration },
    Remote { code: Value, message: String, data: Option<Value> },
    Io(String),
    WouldWait { method: String },
}

impl fmt::Display for RpcError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PeerGone(reason) => write!(formatter, "the plugin host is gone: {reason}"),
            Self::Timeout { method, after } => write!(formatter, "the plugin host did not answer {method} in {} ms", after.as_millis()),
            Self::Remote { message, .. } => write!(formatter, "the plugin host answered with an error: {message}"),
            Self::Io(error) => write!(formatter, "could not write to the plugin host: {error}"),
            Self::WouldWait { method } => write!(formatter, "a Rust handler answering the plugin host cannot wait for the plugin host ({method})"),
        }
    }
}

impl std::error::Error for RpcError {}

type Reply = mpsc::Sender<Result<Value, RpcError>>;
type CloseHook = Box<dyn FnOnce() + Send>;

static NEXT_CONNECTION_ID: AtomicU64 = AtomicU64::new(1);

struct Shared {
    id: u64,
    outbox: Mutex<Option<mpsc::Sender<String>>>,
    waiting: Mutex<HashMap<u64, Reply>>,
    gone: Mutex<Option<String>>,
    on_close: Mutex<Vec<CloseHook>>,
    next: AtomicU64,
    heard: AtomicU64,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Clone)]
pub struct Rpc {
    shared: Arc<Shared>,
}

fn write_lines(mut writer: impl Write, lines: mpsc::Receiver<String>) {
    for line in lines {
        if writeln!(writer, "{line}").and_then(|()| writer.flush()).is_err() {
            return;
        }
    }
}

impl Rpc {
    pub fn start(reader: impl Read + Send + 'static, writer: impl Write + Send + 'static, on_notification: impl Fn(&str, Value) + Send + 'static) -> Self {
        Self::start_watched(reader, writer, on_notification, |_| {})
    }

    pub fn start_watched(
        reader: impl Read + Send + 'static,
        writer: impl Write + Send + 'static,
        on_notification: impl Fn(&str, Value) + Send + 'static,
        on_gone: impl FnOnce(&str) + Send + 'static,
    ) -> Self {
        Self::start_serving(reader, writer, None, on_notification, on_gone)
    }

    pub fn start_serving(
        reader: impl Read + Send + 'static,
        writer: impl Write + Send + 'static,
        serve: Option<Arc<Serve>>,
        on_notification: impl Fn(&str, Value) + Send + 'static,
        on_gone: impl FnOnce(&str) + Send + 'static,
    ) -> Self {
        let (outbox, lines) = mpsc::channel();
        let id = NEXT_CONNECTION_ID.fetch_add(1, Ordering::Relaxed);
        let shared = Arc::new(Shared {
            id,
            outbox: Mutex::new(Some(outbox)),
            waiting: Mutex::new(HashMap::new()),
            gone: Mutex::new(None),
            on_close: Mutex::new(Vec::new()),
            next: AtomicU64::new(0),
            heard: AtomicU64::new(0),
        });
        let rpc = Self { shared: shared.clone() };
        if let Err(error) = thread::Builder::new().name("plugin-host-rpc-writer".into()).spawn(move || write_lines(writer, lines)) {
            close(&shared, format!("could not start the writer: {error}"));
            return rpc;
        }
        let reading = rpc.clone();
        let spawned = thread::Builder::new().name("plugin-host-rpc".into()).spawn(move || {
            let session = serve.map(|serve| Session::start(serve, reading.clone()));
            let reason = read(reader, &reading, session.as_ref(), &on_notification);
            if let Some(session) = &session {
                session.close();
            }
            close(&reading.shared, reason.clone());
            on_gone(&reason);
        });
        if let Err(error) = spawned {
            close(&shared, format!("could not start the reader: {error}"));
        }
        rpc
    }

    pub fn call(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, RpcError> {
        if serve::in_handler() {
            return Err(RpcError::WouldWait { method: method.into() });
        }
        if let Some(reason) = lock(&self.shared.gone).clone() {
            return Err(RpcError::PeerGone(reason));
        }
        let id = self.shared.next.fetch_add(1, Ordering::SeqCst) + 1;
        let (reply, answer) = mpsc::channel();
        lock(&self.shared.waiting).insert(id, reply);
        if let Err(error) = self.send_raw(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })) {
            lock(&self.shared.waiting).remove(&id);
            return Err(error);
        }
        match answer.recv_timeout(timeout) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                lock(&self.shared.waiting).remove(&id);
                Err(RpcError::Timeout { method: method.into(), after: timeout })
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(RpcError::PeerGone(lock(&self.shared.gone).clone().unwrap_or_default())),
        }
    }

    pub fn notify(&self, method: &str, params: Value) -> Result<(), RpcError> {
        self.send_raw(&json!({ "jsonrpc": "2.0", "method": method, "params": params }))
    }

    pub fn emit(&self, name: &str, data: Value) -> Result<(), RpcError> {
        self.notify("event", json!({ "name": name, "data": data }))
    }

    pub fn close_input(&self) {
        lock(&self.shared.outbox).take();
    }

    pub fn connection_id(&self) -> u64 {
        self.shared.id
    }

    pub fn heard(&self) -> u64 {
        self.shared.heard.load(Ordering::Relaxed)
    }

    pub fn gone(&self) -> Option<String> {
        lock(&self.shared.gone).clone()
    }

    pub fn on_close(&self, callback: impl FnOnce() + Send + 'static) {
        let mut callback = Some(callback);
        {
            let gone = lock(&self.shared.gone);
            if gone.is_none() {
                if let Some(pending) = callback.take() {
                    lock(&self.shared.on_close).push(Box::new(pending));
                }
            }
        }
        if let Some(now) = callback {
            now();
        }
    }

    pub(crate) fn send_raw(&self, message: &Value) -> Result<(), RpcError> {
        let outbox = lock(&self.shared.outbox);
        let Some(outbox) = outbox.as_ref() else {
            return Err(RpcError::PeerGone(lock(&self.shared.gone).clone().unwrap_or_else(|| "the pipe to it is closed".into())));
        };
        outbox.send(message.to_string()).map_err(|_| RpcError::Io("the pipe to it is closed".into()))
    }
}

fn request_id(message: &Value) -> Option<Value> {
    message.get("id").filter(|id| id.is_u64() || id.is_i64() || id.is_string()).cloned()
}

#[derive(Default)]
struct Envelope {
    id: Option<Value>,
    asks: bool,
}

impl<'de> Deserialize<'de> for Envelope {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Fields;
        impl<'de> Visitor<'de> for Fields {
            type Value = Envelope;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a message")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<Envelope, A::Error> {
                let mut envelope = Envelope::default();
                while let Some(name) = fields.next_key::<String>()? {
                    if name == "id" {
                        envelope.id = Some(fields.next_value()?);
                        continue;
                    }
                    envelope.asks |= name == "method";
                    fields.next_value::<IgnoredAny>()?;
                }
                Ok(envelope)
            }
        }
        deserializer.deserialize_map(Fields)
    }
}

const UNREADABLE: &str = "a message held text that is not valid Unicode or was nested too deeply";

fn refuse_unreadable(line: &str, rpc: &Rpc) {
    let Ok(Envelope { id: Some(id), asks }) = serde_json::from_str::<Envelope>(line) else { return };
    if asks {
        serve::answer(rpc, &id, Err(serve::ServeError::new("bad-params", UNREADABLE)));
    } else if let Some(reply) = id.as_u64().and_then(|id| lock(&rpc.shared.waiting).remove(&id)) {
        let _ = reply.send(Err(RpcError::Remote { code: json!("unreadable"), message: UNREADABLE.into(), data: None }));
    }
}

fn read(reader: impl Read, rpc: &Rpc, session: Option<&Session>, on_notification: &dyn Fn(&str, Value)) -> String {
    let shared = &rpc.shared;
    for line in BufReader::new(reader).lines() {
        let line = match line {
            Ok(line) => line,
            Err(error) => return format!("reading its output failed: {error}"),
        };
        let Ok(mut message) = serde_json::from_str::<Value>(&line) else {
            refuse_unreadable(&line, rpc);
            continue;
        };
        shared.heard.fetch_add(1, Ordering::Relaxed);
        if let Some(method) = message.get("method").and_then(Value::as_str).map(str::to_owned) {
            let params = message.get_mut("params").map(Value::take).unwrap_or(Value::Null);
            match (request_id(&message), session) {
                (Some(id), Some(session)) => session.request(id, &method, params),
                (Some(id), None) => serve::answer(rpc, &id, Err(serve::ServeError::new("no-method", format!("Rust has no method {method}")))),
                (None, Some(session)) if method == "cancel" => session.cancel(params.get("id").unwrap_or(&Value::Null)),
                (None, _) => on_notification(&method, params),
            }
            continue;
        }
        let Some(id) = message.get("id").and_then(Value::as_u64) else { continue };
        let Some(reply) = lock(&shared.waiting).remove(&id) else { continue };
        let result = match message.get_mut("error").map(Value::take) {
            Some(mut error) => Err(RpcError::Remote {
                code: error.get_mut("code").map(Value::take).unwrap_or(Value::Null),
                message: error.get("message").and_then(Value::as_str).unwrap_or_default().to_owned(),
                data: error.get_mut("data").map(Value::take),
            }),
            None => Ok(message.get_mut("result").map(Value::take).unwrap_or(Value::Null)),
        };
        let _ = reply.send(result);
    }
    "its output ended".into()
}

fn close(shared: &Shared, reason: String) {
    let callbacks = {
        let mut gone = lock(&shared.gone);
        if gone.is_none() {
            *gone = Some(reason.clone());
        }
        std::mem::take(&mut *lock(&shared.on_close))
    };
    lock(&shared.outbox).take();
    for (_, reply) in lock(&shared.waiting).drain() {
        let _ = reply.send(Err(RpcError::PeerGone(reason.clone())));
    }
    for callback in callbacks {
        callback();
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader, Write},
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };

    use serde_json::{json, Value};

    use super::{Rpc, RpcError};

    fn pipe() -> (std::io::PipeReader, std::io::PipeWriter) {
        std::io::pipe().unwrap()
    }

    #[test]
    fn calls_get_their_answers_and_notifications_reach_the_callback() {
        let (host_reads, rust_writes) = pipe();
        let (rust_reads, mut host_writes) = pipe();
        let (seen, notes) = mpsc::channel();
        let rpc = Rpc::start(rust_reads, rust_writes, move |method, params| {
            let _ = seen.send((method.to_owned(), params));
        });
        let host = thread::spawn(move || {
            let mut lines = BufReader::new(host_reads).lines();
            writeln!(host_writes, "{}", json!({ "jsonrpc": "2.0", "method": "ready", "params": { "pid": 1 } })).unwrap();
            let request: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
            writeln!(host_writes, "{}", json!({ "jsonrpc": "2.0", "id": request["id"], "result": { "echo": request["params"] } })).unwrap();
            let request: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
            writeln!(host_writes, "{}", json!({ "jsonrpc": "2.0", "id": request["id"], "error": { "code": 7, "message": "nope" } })).unwrap();
        });
        assert_eq!(notes.recv_timeout(Duration::from_secs(5)).unwrap(), ("ready".into(), json!({ "pid": 1 })));
        assert_eq!(rpc.call("ping", json!(42), Duration::from_secs(5)).unwrap(), json!({ "echo": 42 }));
        assert!(matches!(rpc.call("fail", Value::Null, Duration::from_secs(5)), Err(RpcError::Remote { message, .. }) if message == "nope"));
        host.join().unwrap();
    }

    #[test]
    fn an_answer_that_cannot_be_read_fails_its_call_at_once_and_no_other() {
        let (host_reads, rust_writes) = pipe();
        let (rust_reads, mut host_writes) = pipe();
        let rpc = Rpc::start(rust_reads, rust_writes, |_, _| {});
        let host = thread::spawn(move || {
            let mut lines = BufReader::new(host_reads).lines();
            for broken in [r#""half \ud83d""#.to_owned(), format!("{}{}", "[".repeat(200), "]".repeat(200))] {
                let request: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
                writeln!(host_writes, r#"{{"jsonrpc":"2.0","id":{},"result":{{"tools":[{broken}]}}}}"#, request["id"]).unwrap();
            }
            writeln!(host_writes, r#"{{"jsonrpc":"2.0","id":"node-1","method":"note","params":"\ud83d"}}"#).unwrap();
            let sent = [lines.next(), lines.next()].map(|line| serde_json::from_str::<Value>(&line.unwrap().unwrap()).unwrap());
            let refused = sent.iter().find(|message| message["id"] == "node-1").unwrap();
            assert_eq!(refused["error"]["code"], "bad-params");
            let request = sent.iter().find(|message| message["method"] == "ping").unwrap();
            writeln!(host_writes, "{}", json!({ "jsonrpc": "2.0", "id": request["id"], "result": "fine" })).unwrap();
        });
        let started = Instant::now();
        for _ in 0..2 {
            let result = rpc.call("list", Value::Null, Duration::from_secs(30));
            assert!(matches!(&result, Err(RpcError::Remote { code, .. }) if code == "unreadable"), "{result:?}");
        }
        assert_eq!(rpc.call("ping", Value::Null, Duration::from_secs(30)).unwrap(), json!("fine"));
        assert!(started.elapsed() < Duration::from_secs(10), "took {:?}", started.elapsed());
        host.join().unwrap();
    }

    #[test]
    fn a_waiting_call_fails_at_once_when_the_host_goes_away() {
        let (_host_reads, rust_writes) = pipe();
        let (rust_reads, host_writes) = pipe();
        let rpc = Rpc::start(rust_reads, rust_writes, |_, _| {});
        let started = Instant::now();
        let closer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(100));
            drop(host_writes);
        });
        let result = rpc.call("slow", Value::Null, Duration::from_secs(30));
        closer.join().unwrap();
        assert!(matches!(result, Err(RpcError::PeerGone(_))), "{result:?}");
        assert!(started.elapsed() < Duration::from_secs(10), "noticed after {:?}, the call waits 30 s", started.elapsed());
        assert!(rpc.gone().is_some());
        assert!(matches!(rpc.call("again", Value::Null, Duration::from_secs(1)), Err(RpcError::PeerGone(_))));
    }

    #[test]
    fn a_call_without_an_answer_times_out() {
        let (_host_reads, rust_writes) = pipe();
        let (rust_reads, _host_writes) = pipe();
        let rpc = Rpc::start(rust_reads, rust_writes, |_, _| {});
        let result = rpc.call("slow", Value::Null, Duration::from_millis(50));
        assert!(matches!(result, Err(RpcError::Timeout { .. })), "{result:?}");
    }

    #[test]
    fn close_hooks_fire_on_disconnect_or_at_once_after_close() {
        let (_host_reads, rust_writes) = pipe();
        let (rust_reads, host_writes) = pipe();
        let rpc = Rpc::start(rust_reads, rust_writes, |_, _| {});
        let (_other_reads, other_writes) = pipe();
        let (other_rust_reads, _other_host_writes) = pipe();
        let other = Rpc::start(other_rust_reads, other_writes, |_, _| {});
        assert_ne!(rpc.connection_id(), other.connection_id());
        let (tx, rx) = mpsc::channel();
        let tx_before = tx.clone();
        rpc.on_close(move || {
            let _ = tx_before.send("before");
        });
        drop(host_writes);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), "before");
        rpc.on_close(move || {
            let _ = tx.send("after");
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), "after");
    }
}
