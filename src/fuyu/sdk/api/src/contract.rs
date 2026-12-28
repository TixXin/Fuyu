use std::{
    future::Future,
    marker::PhantomData,
    pin::Pin,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// 主程序里的实现跨线程，插件里只有一个线程。
#[cfg(not(target_family = "wasm"))]
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
#[cfg(target_family = "wasm")]
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

#[cfg(not(target_family = "wasm"))]
pub trait Shared: Send + Sync {}
#[cfg(not(target_family = "wasm"))]
impl<T: Send + Sync + ?Sized> Shared for T {}
#[cfg(target_family = "wasm")]
pub trait Shared {}
#[cfg(target_family = "wasm")]
impl<T: ?Sized> Shared for T {}

/// 一次调用没做成。`code` 给程序看，`message` 给人看。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Failure {
    pub code: String,
    pub message: String,
    /// 缺少的系统权限。旧答复可以没有这个字段。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission: Option<String>,
}

impl Failure {
    /// 提供方关着。
    pub const NOT_READY: &str = "not-ready";
    /// 提供方中途停了。分不清做没做完，不要自动重来。
    pub const PEER_GONE: &str = "peer-gone";
    pub const NO_METHOD: &str = "no-method";
    pub const BAD_PARAMS: &str = "bad-params";
    pub const BAD_RESULT: &str = "bad-result";
    /// 对方不认识这种请求。
    pub const UNSUPPORTED: &str = "unsupported";
    pub const TIMEOUT: &str = "timeout";
    pub const CANCELLED: &str = "cancelled";
    pub const NOT_FOUND: &str = "not-found";
    /// 要改的东西在你看过之后又变了。重新读一遍再决定要不要改。
    pub const CONFLICT: &str = "conflict";
    /// 一条消息装不下，见 [`MESSAGE_LIMIT`](crate::MESSAGE_LIMIT)。
    pub const TOO_LARGE: &str = "too-large";

    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self { code: code.to_owned(), message: message.into(), permission: None }
    }

    pub fn is(&self, code: &str) -> bool {
        self.code == code
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for Failure {}

/// 谁在调。`path` 从最早发起的那个插件排到直接调你的那个。
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct Caller {
    pub path: Vec<Arc<str>>,
    /// 用户刚点了、按了什么才引起的这次调用。主程序判的，插件自己说的不算；只告诉系统能力，插件的服务里总是假。
    pub by_user: bool,
    /// 用户刚按下的那个带印记的按钮（见 `Button::seals`）。主程序给的，插件造不出来；只告诉系统能力，
    /// 只在按钮所在的插件自己直接调的时候有，10 秒内有效。
    pub click: Option<Click>,
}

impl Caller {
    pub fn new() -> Self {
        Self::default()
    }
}

crate::setters!(Caller {
    with_path => path: Vec<Arc<str>>,
    with_by_user => by_user: bool,
    with_click => click: Option<Click>,
});

/// 用户按了一下带印记的按钮，换来的一次性凭据。复制多少份都只能用一次。
#[derive(Debug, Clone)]
pub struct Click(Arc<Pressed>);

#[derive(Debug)]
struct Pressed {
    seal: String,
    used: AtomicBool,
}

impl Click {
    pub fn new(seal: impl Into<String>) -> Self {
        Self(Arc::new(Pressed { seal: seal.into(), used: AtomicBool::new(false) }))
    }

    /// 按的正是 `seal` 这一个，而且还没用过。对了就当场用掉，不对的不算用。
    pub fn take(&self, seal: &str) -> bool {
        !seal.is_empty() && self.0.seal == seal && !self.0.used.swap(true, Ordering::AcqRel)
    }
}

impl Caller {
    pub fn of(plugin: &Arc<str>) -> Self {
        Self { path: vec![Arc::clone(plugin)], ..Self::default() }
    }

    /// 直接调你的那个插件；主程序自己调的是 `None`。
    pub fn plugin(&self) -> Option<&str> {
        self.path.last().map(AsRef::as_ref)
    }
}

#[cfg(not(target_family = "wasm"))]
pub type Give = Arc<dyn Fn(Vec<u8>) + Send + Sync>;
#[cfg(target_family = "wasm")]
pub type Give = Arc<dyn Fn(Vec<u8>)>;

/// 接收方处理完事件后，主程序通知来源清掉待送记录。
pub type Confirmation = Arc<dyn Fn() + Send + Sync>;

#[cfg(not(target_family = "wasm"))]
type Checked = Arc<dyn Fn(Vec<u8>, Option<Confirmation>) -> Result<(), Failure> + Send + Sync>;
#[cfg(target_family = "wasm")]
type Checked = Arc<dyn Fn(Vec<u8>, Option<Confirmation>) -> Result<(), Failure>>;

type Delivery = BoxFuture<'static, Result<(), Failure>>;
#[cfg(not(target_family = "wasm"))]
type Waiting = Arc<dyn Fn(Vec<u8>) -> Delivery + Send + Sync>;
#[cfg(target_family = "wasm")]
type Waiting = Arc<dyn Fn(Vec<u8>) -> Delivery>;

/// 分段答复的出口。
#[derive(Clone, Default)]
pub struct Parts {
    send: Option<Checked>,
    wait: Option<Waiting>,
}

impl Parts {
    /// 每段给消息外层和批次留出空间。
    pub const BODY_LIMIT: usize = crate::MESSAGE_LIMIT - 16 - 4096;

    pub fn new(give: Give) -> Self {
        Self::checked(move |body| {
            give(body);
            Ok(())
        })
    }

    /// 系统订阅用这个出口把确认留到插件处理完。
    pub fn confirming(give: impl Fn(Vec<u8>, Option<Confirmation>) + Send + Sync + 'static) -> Self {
        Self {
            send: Some(Arc::new(move |body, done| {
                give(body, done);
                Ok(())
            })),
            wait: None,
        }
    }

    /// 接收端可以拒绝一段，发送方从 [`Out::send`] 得到原因。
    pub fn checked(send: impl Fn(Vec<u8>) -> Result<(), Failure> + Shared + 'static) -> Self {
        Self {
            send: Some(Arc::new(move |body, done| {
                send(body)?;
                if let Some(done) = done {
                    done();
                }
                Ok(())
            })),
            wait: None,
        }
    }

    /// 给能等待的发送方提供异步入口。
    pub fn with_wait(mut self, wait: impl Fn(Vec<u8>) -> Delivery + Shared + 'static) -> Self {
        self.wait = Some(Arc::new(wait));
        self
    }

    pub fn give(&self, body: Vec<u8>) {
        let _ = self.try_give(body);
    }

    /// 同步发送，队列满或调用已取消时返回错误。
    pub fn try_give(&self, body: Vec<u8>) -> Result<(), Failure> {
        match &self.send {
            Some(send) => send(body, None),
            None => Ok(()),
        }
    }

    /// 异步发送，等接收端腾出空间。
    pub async fn deliver(&self, body: Vec<u8>) -> Result<(), Failure> {
        match &self.wait {
            Some(wait) => wait(body).await,
            None => self.try_give(body),
        }
    }

    /// 没有分段接收端的本地调用仍直接返回整份结果。
    pub fn accepts_parts(&self) -> bool {
        self.send.is_some()
    }

    #[doc(hidden)]
    pub fn fitting<T: Serialize>(&self, value: &T) -> Result<Option<Vec<u8>>, Failure> {
        if !self.accepts_parts() {
            return encode(value).map(Some);
        }
        struct Limited(Vec<u8>);
        impl std::io::Write for Limited {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                if bytes.len() > Parts::BODY_LIMIT - self.0.len() {
                    return Err(std::io::ErrorKind::WriteZero.into());
                }
                self.0.extend_from_slice(bytes);
                Ok(bytes.len())
            }

            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut bytes = Limited(Vec::new());
        match serde_json::to_writer(&mut bytes, value) {
            Ok(()) => Ok(Some(bytes.0)),
            Err(error) if error.is_io() => Ok(None),
            Err(error) => Err(Failure::new(Failure::BAD_RESULT, error.to_string())),
        }
    }

    #[doc(hidden)]
    pub async fn collect_answer<T: Default + DeserializeOwned + Shared + 'static>(
        wire: &dyn Wire,
        caller: Caller,
        method: &str,
        body: Vec<u8>,
        join: fn(&mut T, T) -> Result<(), Failure>,
    ) -> Result<T, Failure> {
        let received = Arc::new(Mutex::new(Ok((0usize, T::default()))));
        let kept = Arc::clone(&received);
        let parts = Self::checked(move |body| {
            let mut held = kept.lock().unwrap_or_else(PoisonError::into_inner);
            let (count, whole) = held.as_mut().map_err(|error: &mut Failure| error.clone())?;
            match decode_result(&body).and_then(|part| join(whole, part)) {
                Ok(()) => {
                    *count += 1;
                    Ok(())
                }
                Err(error) => {
                    *held = Err(error.clone());
                    Err(error)
                }
            }
        });
        let answer = wire.call(caller, method, body, parts).await?;
        let mut held = received.lock().unwrap_or_else(PoisonError::into_inner);
        let (count, whole) = held.as_mut().map_err(|error| error.clone())?;
        if *count == 0 {
            return decode_result(&answer);
        }
        if decode_result::<usize>(&answer)? != *count {
            return Err(Failure::new(Failure::BAD_RESULT, "incomplete answer"));
        }
        Ok(std::mem::take(whole))
    }
}

/// `stream fn` 的实现用它一段一段交。
pub struct Out<T> {
    parts: Parts,
    kind: PhantomData<fn(T)>,
}

impl<T: Serialize> Out<T> {
    pub fn new(parts: Parts) -> Self {
        Self { parts, kind: PhantomData }
    }

    pub fn send(&self, part: &T) -> Result<(), Failure> {
        self.parts.try_give(encode(part)?)
    }

    /// 发送主程序已保存的事件。只有收到确认才能删掉原记录。同步出口在回调返回时确认。
    pub fn send_confirmed(&self, part: &T, done: Confirmation) -> Result<(), Failure> {
        let body = encode(part)?;
        let send = self.parts.send.as_ref()
            .ok_or_else(|| Failure::new(Failure::NOT_READY, "no subscriber"))?;
        send(body, Some(done))
    }

    pub fn into_parts(self) -> Parts {
        self.parts
    }
}

/// 不带类型的一头：按方法名和 JSON 分发。
pub trait Wire: Shared + 'static {
    fn call<'a>(&'a self, caller: Caller, method: &'a str, body: Vec<u8>, parts: Parts) -> BoxFuture<'a, Result<Vec<u8>, Failure>>;
}

/// 静态分派的客户端。只用到的方法才需要打进插件。
pub struct Client<C: Contract> {
    wire: Arc<dyn Wire>,
    contract: PhantomData<fn() -> C>,
}

impl<C: Contract> Clone for Client<C> {
    fn clone(&self) -> Self {
        Self::new(Arc::clone(&self.wire))
    }
}

impl<C: Contract> Client<C> {
    pub fn new(wire: Arc<dyn Wire>) -> Self {
        Self { wire, contract: PhantomData }
    }

    #[doc(hidden)]
    pub fn transport(&self) -> &Arc<dyn Wire> {
        &self.wire
    }
}

/// `service!` 生成的契约。
pub trait Contract: 'static {
    const NAME: &'static str;
    const METHODS: &'static [&'static str];
    const STATES: &'static [&'static str];
    const EVENTS: &'static [&'static str];
    /// 要等过 30 秒的方法和它最多等几秒。
    const WITHIN: &'static [(&'static str, u32)] = &[];
    type Api: ?Sized + Shared + 'static;
    fn proxy(wire: Arc<dyn Wire>) -> Arc<Self::Api>;
    fn serve(api: Arc<Self::Api>) -> Arc<dyn Wire>;
}

/// 把 [`Contract::WITHIN`] 里指定的秒数换成消息用的毫秒数。没写或写零时用默认时限。
pub fn method_budget_ms(within: &[(&str, u32)], method: &str) -> Option<u32> {
    let (_, secs) = within.iter().find(|(name, _)| *name == method)?;
    (*secs != 0).then(|| secs.saturating_mul(1_000))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum SignalKind {
    /// 状态一律发全量。每份都能独立使用，慢订阅者和换了提供方的订阅者直接收最新一份。
    State,
    /// 一次性的事，带序号，断开再接上时补没收到的。
    Event,
    #[serde(other)]
    Unknown,
}

type Reader<T> = fn(&[u8]) -> Result<T, Failure>;

/// 一路能订阅的东西。`P` 是订阅时带的参数，`T` 是每次收到的内容。
#[non_exhaustive]
pub struct Signal<P, T> {
    pub service: &'static str,
    pub name: &'static str,
    pub kind: SignalKind,
    types: PhantomData<fn(P) -> T>,
    reader: Option<Reader<T>>,
}

impl<P, T> Signal<P, T> {
    pub const fn new(service: &'static str, name: &'static str, kind: SignalKind) -> Self {
        Self { service, name, kind, types: PhantomData, reader: None }
    }

    pub const fn with_reader(mut self, reader: Reader<T>) -> Self {
        self.reader = Some(reader);
        self
    }

    pub fn reader(self) -> Reader<T>
    where
        T: DeserializeOwned,
    {
        self.reader.unwrap_or(decode)
    }
}

impl<P, T> Clone for Signal<P, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P, T> Copy for Signal<P, T> {}

pub fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, Failure> {
    serde_json::to_vec(value).map_err(|error| Failure::new(Failure::BAD_RESULT, error.to_string()))
}

/// 请求写不成 JSON 时通知调用方检查参数。
pub fn encode_request<T: Serialize>(value: &T) -> Result<Vec<u8>, Failure> {
    serde_json::to_vec(value).map_err(|error| Failure::new(Failure::BAD_PARAMS, error.to_string()))
}

/// 读服务答复、分段或事件。格式不对是提供方的错误。
pub fn decode_result<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Failure> {
    decode(bytes).map_err(|error| Failure::new(Failure::BAD_RESULT, error.message))
}

/// 读调用参数。
pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Failure> {
    let bad = |why: String| Failure::new(Failure::BAD_PARAMS, why);
    let text = std::str::from_utf8(bytes).map_err(|error| bad(error.to_string()))?;
    serde_json::from_str(text).map_err(|error| bad(error.to_string()))
}
