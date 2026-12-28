mod book;
mod dial;
mod listen;
mod service;
mod talk;

pub use service::LinksService;

use std::{net::Ipv4Addr, sync::Arc, time::Duration};

use app_system_base::Error;
use fuyu_system_base::Failure;
use fuyu_system_net::links::{
    Close, Dial, HangUp, Hold, LEAST_PING_MS, Listen, Listening, MAX_ACCEPTED, MAX_DIALS,
    MAX_HOLD_MS, MAX_MESSAGE, Send,
};
use tokio::{sync::watch, time::Instant};

use crate::{Net, Tls};
use book::{Book, Bye, Dialing, Frame, Port};
use dial::{Handshake, Line};
use listen::{Rules, bind, is_path, serve};

const USUAL_BYTES: u32 = 256 * 1024;
const USUAL_ACCEPTED: u32 = 16;
const USUAL_HOLD_MS: u32 = 10_000;
const USUAL_PING_MS: u32 = 30_000;
const USUAL_DIAL_PING_MS: u32 = 25_000;
const LONGEST_PING_MS: u32 = 10 * 60 * 1000;
const LONGEST_NAME: usize = 256;
const LONGEST_SAID: usize = 4 * 1024;
const LETS_GO_WITHIN: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub struct Links {
    net: Net,
    tls: Tls,
    host: Ipv4Addr,
    book: Arc<Book>,
}

fn or(asked: u32, usual: u32, most: u32) -> u32 {
    if asked == 0 { usual } else { asked.min(most) }
}

fn millis(millis: u32) -> Duration {
    Duration::from_millis(millis.into())
}

fn ping(asked: u32, usual: u32) -> Duration {
    millis(or(asked, usual, LONGEST_PING_MS).max(LEAST_PING_MS))
}

fn bytes(asked: u32) -> usize {
    or(asked, USUAL_BYTES, MAX_MESSAGE) as usize
}

impl Links {
    pub fn new(net: Net, tls: Tls, host: Ipv4Addr) -> Self {
        Self {
            net,
            tls,
            host,
            book: Arc::default(),
        }
    }

    pub async fn listen(&self, owner: &str, listen: Listen) -> Result<Listening, Failure> {
        if owner.is_empty() || !is_path(&listen.path) || listen.health.len() > LONGEST_SAID {
            return Err(Error::invalid("not something a plugin can listen with").into());
        }
        self.unlisten(owner).await;
        let runtime = self.net.runtime()?;
        let (host, port) = (self.host, listen.port);
        let bound = runtime.spawn(bind(host, port)).await;
        let (listener, number) = bound.map_err(|error| Error::failed(error.to_string()))??;
        self.net.note(owner, format!("{host}:{number}"));
        let rules = Rules {
            owner: owner.to_owned(),
            path: listen.path,
            health: listen.health,
            most: or(listen.most, USUAL_ACCEPTED, MAX_ACCEPTED) as usize,
            max_bytes: bytes(listen.max_bytes),
            hold: millis(or(listen.hold_ms, USUAL_HOLD_MS, MAX_HOLD_MS)),
            ping: ping(listen.ping_ms, USUAL_PING_MS),
        };
        let (stop, stopped) = watch::channel(());
        let task = runtime.spawn(serve(listener, Arc::clone(&self.book), rules, stopped));
        let port = Port { number, task, stop };
        self.book.open_port(owner, port);
        Ok(Listening::new(number))
    }

    pub async fn unlisten(&self, owner: &str) {
        if let Some(task) = self.book.close_port(owner) {
            let _ = tokio::time::timeout(LETS_GO_WITHIN, task).await;
        }
    }

    pub fn dial(&self, owner: &str, dial: Dial) -> Result<(), Failure> {
        let fits = !dial.name.is_empty()
            && dial.name.len() <= LONGEST_NAME
            && dial.ping.len() <= LONGEST_SAID;
        if owner.is_empty() || !fits {
            return Err(Error::invalid("not something a plugin can dial").into());
        }
        let handshake = Handshake::of(&dial)?;
        let runtime = self.net.runtime()?;
        let (stop, stopped) = watch::channel(());
        let line = Line {
            book: Arc::clone(&self.book),
            tls: self.tls.clone(),
            owner: owner.to_owned(),
            handshake,
            ping: ping(dial.ping_ms, USUAL_DIAL_PING_MS),
            max_bytes: bytes(dial.max_bytes),
            dial: dial.clone(),
        };
        let dialing = Dialing { dial, stop };
        if self.book.start_dialing(owner, MAX_DIALS, dialing)? {
            runtime.spawn(line.keep(stopped));
        }
        Ok(())
    }

    pub fn hang_up(&self, owner: &str, request: &HangUp) {
        self.book.stop_dialing(owner, &request.name);
    }

    pub async fn send(&self, owner: &str, send: Send) -> Result<(), Failure> {
        let frame = match send.binary {
            Some(_) if !send.text.is_empty() => {
                return Err(Error::invalid("a message is either text or binary").into());
            }
            Some(data) => {
                if data.0.len() > MAX_MESSAGE as usize {
                    let most = format!("a message has at most {MAX_MESSAGE} bytes");
                    return Err(Error::invalid(most).into());
                }
                Frame::Binary(data.0)
            }
            None => {
                if send.text.len() > MAX_MESSAGE as usize {
                    let most = format!("a message has at most {MAX_MESSAGE} bytes");
                    return Err(Error::invalid(most).into());
                }
                Frame::Text(send.text)
            }
        };
        let out = self.book.sender(owner, send.link)?;
        let sent = out.send(frame).await;
        sent.map_err(|_| Error::gone("the link is closed").into())
    }

    pub fn hold(&self, owner: &str, hold: Hold) -> Result<(), Failure> {
        let until = (hold.for_ms > 0).then(|| {
            let at = Instant::now() + millis(hold.for_ms.min(MAX_HOLD_MS));
            (at, hold.reason)
        });
        Ok(self.book.hold(owner, hold.link, until)?)
    }

    pub fn close(&self, owner: &str, close: &Close) -> Result<(), Failure> {
        if !matches!(close.code, 1000 | 1001 | 1008 | 1011 | 3000..=4999) {
            return Err(Error::invalid("not a code a plugin can close with").into());
        }
        let bye = Bye::new(close.code, &close.reason);
        self.book.close(owner, close.link, bye);
        Ok(())
    }

    pub fn list(&self, owner: &str) -> Vec<u64> {
        self.book.list(owner)
    }

    pub fn port(&self, owner: &str) -> Option<u16> {
        self.book.port(owner)
    }

    pub fn release(&self, owner: &str) {
        self.book.release(owner);
    }
}

#[cfg(test)]
mod tests;
