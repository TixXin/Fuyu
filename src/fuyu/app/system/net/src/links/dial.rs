use std::{collections::HashSet, sync::Arc, time::Duration};

use app_system_base::Error;
use fuyu_system_base::Failure;
use fuyu_system_net::{
    links::{Dial, FIRST_WAIT_MS, Happened, LAST_WAIT_MS},
    net::ProxyChoice,
};
use reqwest::Url;
use tokio::{
    sync::watch,
    time::{Instant, sleep, timeout},
};
use tokio_tungstenite::{
    WebSocketStream, client_async_with_config,
    tungstenite::{
        client::IntoClientRequest,
        http::header::{HeaderMap, HeaderName, HeaderValue, SEC_WEBSOCKET_PROTOCOL},
    },
};

use super::{
    book::{Book, Way},
    talk::{Manner, Talk, config},
};
use crate::{
    proxy::explicit,
    tls::{Plain, Tls},
};

const CONNECT: Duration = Duration::from_secs(20);
const LONGEST_URL: usize = 2048;
const MAX_HEADERS: usize = 32;
const MAX_HEADER_BYTES: usize = 8 * 1024;
const MAX_PROTOCOLS: usize = 16;
const LONGEST_PROTOCOL: usize = 128;
const FIRST_WAIT: Duration = Duration::from_millis(FIRST_WAIT_MS as u64);
const LAST_WAIT: Duration = Duration::from_millis(LAST_WAIT_MS as u64);

#[derive(Debug, Clone)]
pub struct Address {
    url: String,
    host: String,
    port: u16,
    encrypted: bool,
}

impl Address {
    pub fn of(url: &str) -> Result<Self, Error> {
        let invalid = || Error::invalid("links dial ws:// and wss:// addresses");
        if url.len() > LONGEST_URL {
            return Err(invalid());
        }
        let mut url = Url::parse(url).map_err(|_| invalid())?;
        url.set_fragment(None);
        let encrypted = match url.scheme() {
            "wss" => true,
            "ws" => false,
            _ => return Err(invalid()),
        };
        if !url.username().is_empty() || url.password().is_some() {
            return Err(Error::invalid("no account in an address that is dialed"));
        }
        let host = url.host_str().ok_or_else(invalid)?.to_owned();
        let port = url.port_or_known_default().ok_or_else(invalid)?;
        Ok(Self {
            url: url.to_string(),
            host,
            port,
            encrypted,
        })
    }
}

pub struct Handshake {
    address: Address,
    headers: HeaderMap,
    proxy: ProxyChoice,
}

impl Handshake {
    pub fn of(dial: &Dial) -> Result<Self, Error> {
        let address = Address::of(&dial.url)?;
        let proxy = match &dial.proxy {
            ProxyChoice::Url { url } => ProxyChoice::Url {
                url: explicit(url)
                    .ok_or_else(|| Error::invalid("not a proxy address that can be used"))?,
            },
            choice => choice.clone(),
        };
        let headers = headers_of(&dial.headers, &dial.protocols)?;
        Ok(Self {
            address,
            headers,
            proxy,
        })
    }
}

fn is_token(byte: u8) -> bool {
    byte.is_ascii_graphic() && !b"\"(),/:;<=>?@[\\]{}".contains(&byte)
}

fn is_reserved_header(name: &str) -> bool {
    matches!(
        name,
        "host" | "upgrade" | "connection" | "content-length" | "transfer-encoding"
    ) || name.starts_with("sec-websocket-")
}

fn headers_of(pairs: &[(String, String)], protocols: &[String]) -> Result<HeaderMap, Error> {
    if pairs.len() > MAX_HEADERS {
        return Err(Error::invalid("too many headers to dial with"));
    }
    let mut total = 0usize;
    let mut headers = HeaderMap::new();
    for (raw_name, raw_value) in pairs {
        total = total.saturating_add(raw_name.len()).saturating_add(raw_value.len());
        if total > MAX_HEADER_BYTES {
            return Err(Error::invalid("dial headers are too large"));
        }
        let invalid = || Error::invalid(format!("{raw_name} is not a header that can be dialed"));
        let name = HeaderName::from_bytes(raw_name.as_bytes()).map_err(|_| invalid())?;
        if is_reserved_header(name.as_str()) {
            return Err(invalid());
        }
        let value = HeaderValue::from_str(raw_value).map_err(|_| invalid())?;
        headers.append(name, value);
    }
    if protocols.len() > MAX_PROTOCOLS {
        return Err(Error::invalid("too many subprotocols to dial with"));
    }
    let mut seen = HashSet::new();
    for protocol in protocols {
        let valid = (1..=LONGEST_PROTOCOL).contains(&protocol.len())
            && protocol.bytes().all(is_token)
            && seen.insert(protocol.as_str());
        if !valid {
            return Err(Error::invalid("not a WebSocket subprotocol"));
        }
    }
    if !protocols.is_empty() {
        let joined = protocols.join(", ");
        let value = HeaderValue::from_bytes(joined.as_bytes())
            .map_err(|_| Error::invalid("not a WebSocket subprotocol"))?;
        headers.insert(SEC_WEBSOCKET_PROTOCOL, value);
    }
    Ok(headers)
}

pub struct Line {
    pub book: Arc<Book>,
    pub tls: Tls,
    pub owner: String,
    pub handshake: Handshake,
    pub dial: Dial,
    pub ping: Duration,
    pub max_bytes: usize,
}

impl Line {
    pub async fn keep(self, mut stopped: watch::Receiver<()>) {
        let mut wait = FIRST_WAIT;
        loop {
            let connected = tokio::select! {
                _ = stopped.changed() => return,
                connected = timeout(CONNECT, self.connect()) => connected,
            };
            if let Ok(Ok(stream)) = connected {
                if self.talk(stream, &stopped).await {
                    wait = FIRST_WAIT;
                }
            } else {
                let name = self.dial.name.clone();
                let failed = Happened::failed(name);
                tokio::select! {
                    _ = stopped.changed() => return,
                    () = self.book.tell(&self.owner, &failed) => {}
                }
            }
            tokio::select! {
                _ = stopped.changed() => return,
                () = sleep(wait) => {}
            }
            wait = (wait * 2).min(LAST_WAIT);
        }
    }

    async fn talk(&self, stream: WebSocketStream<Plain>, stopped: &watch::Receiver<()>) -> bool {
        let name = self.dial.name.clone();
        let ends = self.book.add(&self.owner, Way::Dialed(name.clone()), None);
        if stopped.has_changed().is_err() {
            self.book.forget(ends.id);
            return false;
        }
        let kept = Arc::clone(&ends.kept);
        let first = Happened::dialed(ends.id, name);
        let talk = Talk {
            book: Arc::clone(&self.book),
            owner: self.owner.clone(),
            manner: Manner {
                ping: self.ping,
                says: self.dial.ping.clone(),
                strange: false,
            },
            ends,
        };
        let began = Instant::now();
        talk.run(stream, first).await;
        kept.load(std::sync::atomic::Ordering::SeqCst) || began.elapsed() >= LAST_WAIT
    }

    async fn connect(&self) -> Result<WebSocketStream<Plain>, Failure> {
        let Address {
            url,
            host,
            port,
            encrypted,
        } = &self.handshake.address;
        let mut request = url
            .as_str()
            .into_client_request()
            .map_err(|error| Error::failed(error.to_string()))?;
        for (name, value) in &self.handshake.headers {
            request.headers_mut().append(name.clone(), value.clone());
        }
        let plain = self
            .tls
            .wire(
                &self.owner,
                host,
                *port,
                *encrypted,
                self.handshake.proxy.clone(),
            )
            .await?;
        let config = config(self.max_bytes);
        let shaken = client_async_with_config(request, plain, Some(config)).await;
        let (stream, _) = shaken.map_err(|error| Error::failed(error.to_string()))?;
        Ok(stream)
    }
}
