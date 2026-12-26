use std::{sync::Arc, time::Duration};

use app_system_base::Error;
use fuyu_system_base::Failure;
use fuyu_system_net::links::{Dial, FIRST_WAIT_MS, Happened, LAST_WAIT_MS};
use reqwest::Url;
use tokio::{
    sync::watch,
    time::{Instant, sleep, timeout},
};
use tokio_tungstenite::{WebSocketStream, client_async_with_config};

use super::{
    book::{Book, Way},
    talk::{Manner, Talk, config},
};
use crate::tls::{Plain, Tls};

const CONNECT: Duration = Duration::from_secs(20);
const LONGEST_URL: usize = 2048;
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

pub struct Line {
    pub book: Arc<Book>,
    pub tls: Tls,
    pub owner: String,
    pub address: Address,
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
                let failed = Happened::Failed { name };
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
        let first = Happened::Dialed {
            link: ends.id,
            name,
        };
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
        } = &self.address;
        let plain = self.tls.wire(&self.owner, host, *port, *encrypted).await?;
        let config = config(self.max_bytes);
        let shaken = client_async_with_config(url.as_str(), plain, Some(config)).await;
        let (stream, _) = shaken.map_err(|error| Error::failed(error.to_string()))?;
        Ok(stream)
    }
}
