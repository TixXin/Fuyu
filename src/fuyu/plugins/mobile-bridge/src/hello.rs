use fuyu_plugin::api::{Caller, Failure};
use fuyu_system_base::Bytes;
use fuyu_system_machine::crypto::{Agree, Bound, Open, Seal, Use, With};
use serde::{Deserialize, Serialize};

use crate::services::Crypto;
use crate::wire::{Envelope, FRAME_ALG, HELLO_ALG, Header, TO_DESKTOP, TO_MOBILE, b64, cut, encode_json, is_id, is_public, read_json, unb64};

pub const MAX_CLOCK_SKEW_MS: u64 = 10 * 60 * 1000;
pub const MAX_NAME: usize = 64;

const GONE: &str = "gone";
const HELLO_INFO: &str = "fuyu-mobile/v1 hello";
const SESSION_INFO: &str = "fuyu-mobile/v1 session";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelloError {
    BadFrame,
    BadHello,
    Stale,
    KeyGone,
}

impl HelloError {
    pub fn code(self) -> &'static str {
        match self {
            HelloError::BadFrame => "BAD_FRAME",
            HelloError::BadHello | HelloError::KeyGone => "BAD_HELLO",
            HelloError::Stale => "STALE",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Asks {
    #[default]
    Nothing,
    OldPairing,
    Pairing,
}

#[derive(Debug, Clone, Default)]
pub struct Hello {
    pub device: String,
    pub public: String,
    pub nonce: String,
    pub name: String,
    pub token: Option<String>,
    pub asks: Asks,
    pub commit: Option<String>,
    pub(crate) phone_once: Vec<u8>,
    pub(crate) key: u64,
}

impl Hello {
    pub fn key(&self) -> u64 {
        self.key
    }

    pub fn label(&self) -> String {
        if self.name.is_empty() { cut(&self.device, 8) } else { self.name.clone() }
    }
}

#[derive(Deserialize)]
struct Body {
    #[serde(rename = "pub")]
    public: String,
    n: String,
    ts: f64,
    #[serde(default)]
    name: serde_json::Value,
    #[serde(default)]
    token: Option<serde_json::Value>,
    #[serde(default)]
    req: serde_json::Value,
    #[serde(default)]
    pc: serde_json::Value,
}

fn hello_bound(kind: &str, aad: &str) -> Bound {
    Bound::new().with_before(format!("fuyu-mobile/1|{kind}|{aad}")).with_after(String::new())
}

pub fn frame_bound(direction: u32, aad: &str) -> Bound {
    Bound::new().with_before(format!("fuyu-mobile/1|{direction}|")).with_after(format!("|{aad}"))
}

pub fn device_of(envelope: &Envelope) -> Option<String> {
    envelope.header()?.d.filter(|device| is_id(device))
}

pub async fn read_hello(crypto: &dyn Crypto, identity: u64, envelope: &Envelope, now_ms: u64) -> Result<Hello, HelloError> {
    let header = envelope.header().filter(|header| header.k == "hello").ok_or(HelloError::BadFrame)?;
    let device = header.d.filter(|device| is_id(device)).ok_or(HelloError::BadFrame)?;
    let phone_once = header.e.as_deref().and_then(unb64).filter(|bytes| is_public(bytes)).ok_or(HelloError::BadFrame)?;
    let agree = Agree::new()
        .with_with(vec![With::new().with_key(identity).with_peer(Bytes(phone_once.clone()))])
        .with_salt(Bytes::default())
        .with_info(HELLO_INFO.to_owned())
        .with_keys(vec![Use::Once]);
    let agreed = crypto.agree(Caller::default(), agree).await;
    let agreed = agreed.map_err(|failure| if failure.code == GONE { HelloError::KeyGone } else { HelloError::BadHello })?;
    let key = agreed.first().copied().ok_or(HelloError::BadHello)?;
    let read = read_body(crypto, key, envelope, now_ms).await;
    let body = match read {
        Ok(body) => body,
        Err(error) => {
            let _ = crypto.forget(Caller::default(), vec![key]).await;
            return Err(error);
        }
    };
    let asks = match body.req.as_f64() {
        Some(1.0) => Asks::OldPairing,
        Some(2.0) => Asks::Pairing,
        _ => Asks::Nothing,
    };
    Ok(Hello {
        device,
        public: body.public,
        nonce: body.n,
        name: cut(body.name.as_str().unwrap_or_default(), MAX_NAME),
        token: body.token.and_then(|token| token.as_str().map(str::to_owned)),
        asks,
        commit: body.pc.as_str().filter(|commit| commit.len() <= 64).map(str::to_owned),
        phone_once,
        key,
    })
}

async fn read_body(crypto: &dyn Crypto, key: u64, envelope: &Envelope, now_ms: u64) -> Result<Body, HelloError> {
    let (iv, data) = unb64(&envelope.iv).zip(unb64(&envelope.data)).ok_or(HelloError::BadHello)?;
    let bound = hello_bound("hello", envelope.aad.as_deref().unwrap_or_default());
    let open = Open::new().with_key(key).with_seq(0).with_iv(Bytes(iv)).with_data(Bytes(data)).with_bound(bound);
    let plain = crypto.open(Caller::default(), open).await.map_err(|_| HelloError::BadHello)?;
    let body: Body = read_json(&plain.0).ok_or(HelloError::BadHello)?;
    if unb64(&body.n).is_none_or(|nonce| nonce.len() != 16) || !unb64(&body.public).is_some_and(|public| is_public(&public)) {
        return Err(HelloError::BadHello);
    }
    if body.token.as_ref().is_some_and(|token| !token.is_string()) {
        return Err(HelloError::BadHello);
    }
    if (now_ms as f64 - body.ts).abs() > MAX_CLOCK_SKEW_MS as f64 {
        return Err(HelloError::Stale);
    }
    Ok(body)
}

#[derive(Serialize)]
struct Denied<'a> {
    reason: &'a str,
}

pub async fn deny(crypto: &dyn Crypto, hello: &Hello, reason: &str) -> Result<Envelope, Failure> {
    let aad = encode_json(&Header { v: 1, k: "denied".to_owned(), ..Header::default() });
    let data = Bytes(serde_json::to_vec(&Denied { reason }).unwrap_or_default());
    let sealed = crypto.seal(Caller::default(), Seal::new().with_key(hello.key).with_data(data).with_bound(hello_bound("denied", &aad))).await?;
    crypto.forget(Caller::default(), vec![hello.key]).await?;
    Ok(Envelope {
        kind: "cipher".to_owned(),
        alg: HELLO_ALG.to_owned(),
        seq: None,
        iv: b64(&sealed.iv.0),
        data: b64(&sealed.data.0),
        aad: Some(aad),
        to: Some(hello.device.clone()),
        from: None,
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keys {
    pub send: u64,
    pub receive: u64,
}

pub async fn greet(crypto: &dyn Crypto, identity: u64, hello: &Hello, welcome: Vec<u8>) -> Result<(Envelope, Keys), Failure> {
    let mut nonce = [0; 16];
    getrandom::fill(&mut nonce).map_err(|error| Failure::new("failed", error.to_string()))?;
    greet_with(crypto, identity, hello, welcome, nonce).await
}

pub async fn greet_with(
    crypto: &dyn Crypto,
    identity: u64,
    hello: &Hello,
    welcome: Vec<u8>,
    nonce: [u8; 16],
) -> Result<(Envelope, Keys), Failure> {
    let once = crypto.make(Caller::default(), ()).await?;
    let mut salt = unb64(&hello.nonce).unwrap_or_default();
    salt.extend_from_slice(&nonce);
    let phone_once = Bytes(hello.phone_once.clone());
    let agree = Agree::new()
        .with_with(vec![
            With::new().with_key(once.key).with_peer(phone_once.clone()),
            With::new().with_key(identity).with_peer(phone_once),
            With::new().with_key(once.key).with_peer(Bytes(unb64(&hello.public).unwrap_or_default())),
        ])
        .with_salt(Bytes(salt))
        .with_info(SESSION_INFO.to_owned())
        .with_keys(vec![Use::Receive { prefix: TO_DESKTOP }, Use::Send { prefix: TO_MOBILE }]);
    let agreed = crypto.agree(Caller::default(), agree).await;
    crypto.forget(Caller::default(), vec![once.key, hello.key]).await?;
    let [receive, send] = agreed?[..] else {
        return Err(Failure::new("failed", "two session keys were expected"));
    };
    let aad = encode_json(&Header { v: 1, k: "welcome".to_owned(), e: Some(b64(&once.public.0)), d: None, n: Some(b64(&nonce)) });
    let envelope = seal(crypto, send, welcome, Some(aad), Some(hello.device.clone())).await?;
    Ok((envelope, Keys { send, receive }))
}

pub async fn seal(crypto: &dyn Crypto, key: u64, body: Vec<u8>, aad: Option<String>, to: Option<String>) -> Result<Envelope, Failure> {
    let bound = frame_bound(TO_MOBILE, aad.as_deref().unwrap_or_default());
    let sealed = crypto.seal(Caller::default(), Seal::new().with_key(key).with_data(Bytes(body)).with_bound(bound)).await?;
    Ok(Envelope {
        kind: "cipher".to_owned(),
        alg: FRAME_ALG.to_owned(),
        seq: Some(sealed.seq),
        iv: b64(&sealed.iv.0),
        data: b64(&sealed.data.0),
        aad,
        to,
        from: None,
    })
}

pub async fn open(crypto: &dyn Crypto, key: u64, envelope: &Envelope) -> Option<Vec<u8>> {
    let seq = envelope.frame_seq(TO_DESKTOP)?;
    let open = Open::new()
        .with_key(key)
        .with_seq(seq)
        .with_iv(Bytes(unb64(&envelope.iv)?))
        .with_data(Bytes(unb64(&envelope.data)?))
        .with_bound(frame_bound(TO_DESKTOP, envelope.aad.as_deref().unwrap_or_default()));
    crypto.open(Caller::default(), open).await.ok().map(|plain| plain.0)
}
