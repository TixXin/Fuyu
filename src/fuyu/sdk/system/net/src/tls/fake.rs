use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure};
use fuyu_system_base::{Bytes, blob::FakeBlob};

use super::{Close, Connect, Connected, Decoder, Got, Keep, Kept, MAX_READ, Read, Tls, Write};

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;
type Server = Arc<Mutex<dyn FnMut(u64, &[u8]) -> Vec<u8> + Send>>;

#[derive(Default)]
struct State {
    next: u64,
    servers: HashMap<String, Server>,
    refusals: HashMap<String, Failure>,
    open: HashMap<u64, (String, Vec<u8>)>,
    asked: Vec<Connect>,
}

/// Connections for plugin tests: each host is a made-up server that answers at once. Reading when
/// it has nothing to say fails with `timeout`.
#[derive(Default)]
pub struct FakeTls {
    state: Mutex<State>,
    blobs: Arc<FakeBlob>,
}

impl FakeTls {
    /// Puts what is kept into these blobs.
    pub fn keeping(blobs: Arc<FakeBlob>) -> Self {
        Self {
            state: Mutex::default(),
            blobs,
        }
    }

    /// Runs a server at `host`. It is told the connection and what was written, nothing at first,
    /// and answers what it sends back.
    pub fn serve(&self, host: &str, server: impl FnMut(u64, &[u8]) -> Vec<u8> + Send + 'static) {
        let mut state = self.lock();
        state.refusals.remove(host);
        state
            .servers
            .insert(host.to_owned(), Arc::new(Mutex::new(server)));
    }

    /// Fails to connect to `host` from here on.
    pub fn refuse(&self, host: &str, failure: Failure) {
        self.lock().refusals.insert(host.to_owned(), failure);
    }

    /// The server says something by itself on every connection to `host`.
    pub fn say(&self, host: &str, data: &[u8]) {
        for (to, inbox) in self.lock().open.values_mut() {
            if to == host {
                inbox.extend_from_slice(data);
            }
        }
    }

    /// Breaks every connection to `host`.
    pub fn cut(&self, host: &str) {
        self.lock().open.retain(|_, (to, _)| to != host);
    }

    /// Every connection asked for so far.
    pub fn asked(&self) -> Vec<Connect> {
        self.lock().asked.clone()
    }

    /// How many are open.
    pub fn open(&self) -> usize {
        self.lock().open.len()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self, id: u64, host: &str, data: &[u8]) -> Result<(), Failure> {
        let server = self.lock().servers.get(host).cloned().ok_or_else(gone)?;
        let said = server.lock().unwrap_or_else(PoisonError::into_inner)(id, data);
        let mut state = self.lock();
        state
            .open
            .get_mut(&id)
            .ok_or_else(gone)?
            .1
            .extend_from_slice(&said);
        Ok(())
    }

    fn begin(&self, request: Connect) -> Result<Connected, Failure> {
        let host = request.host.clone();
        let id = {
            let mut state = self.lock();
            state.asked.push(request);
            if let Some(failure) = state.refusals.get(&host) {
                return Err(failure.clone());
            }
            if !state.servers.contains_key(&host) {
                return Err(Failure::new("unreachable", "no such server"));
            }
            state.next += 1;
            let id = state.next;
            state.open.insert(id, (host.clone(), Vec::new()));
            id
        };
        self.tell(id, &host, &[])?;
        Ok(Connected { id, proxied: false })
    }

    fn take(&self, request: Read) -> Result<Got, Failure> {
        let mut state = self.lock();
        let inbox = &mut state.open.get_mut(&request.id).ok_or_else(gone)?.1;
        let most = match request.most {
            0 => MAX_READ,
            most => most.min(MAX_READ),
        } as usize;
        let length = if request.line {
            let end = inbox.iter().position(|byte| *byte == b'\n');
            end.map(|end| end + 1).ok_or_else(silent)?
        } else {
            inbox.len().min(most)
        };
        match length {
            0 => Err(silent()),
            length if length > most => Err(Failure::new("failed", "the line is too long")),
            length => Ok(Got {
                data: Bytes(inbox.drain(..length).collect()),
                end: false,
            }),
        }
    }

    fn put(&self, owner: &str, request: Keep) -> Result<Kept, Failure> {
        let length = usize::try_from(request.length).unwrap_or(usize::MAX);
        let raw: Vec<u8> = {
            let mut state = self.lock();
            let inbox = &mut state.open.get_mut(&request.id).ok_or_else(gone)?.1;
            if inbox.len() < length {
                state.open.remove(&request.id);
                return Err(silent());
            }
            inbox.drain(..length).collect()
        };
        let mut decoder = Decoder::new(request.decode);
        let mut out = Vec::new();
        decoder.push(&raw, &mut out);
        decoder.finish(&mut out);
        let size = out.len() as u64;
        Ok(Kept {
            blob: self.blobs.put(owner, out),
            size,
        })
    }
}

fn gone() -> Failure {
    Failure::new("gone", "the connection is closed")
}

fn silent() -> Failure {
    Failure::new("timeout", "the server said nothing")
}

impl Tls for FakeTls {
    fn connect(&self, _caller: Caller, request: Connect) -> Reply<'_, Connected> {
        Box::pin(async move { self.begin(request) })
    }

    fn read(&self, _caller: Caller, request: Read) -> Reply<'_, Got> {
        Box::pin(async move { self.take(request) })
    }

    fn write(&self, _caller: Caller, request: Write) -> Reply<'_, ()> {
        Box::pin(async move {
            let open = self.lock().open.get(&request.id).cloned();
            let (host, _) = open.ok_or_else(gone)?;
            self.tell(request.id, &host, &request.data.0)
        })
    }

    fn keep(&self, caller: Caller, request: Keep) -> Reply<'_, Kept> {
        Box::pin(async move { self.put(caller.plugin().unwrap_or(""), request) })
    }

    fn close(&self, _caller: Caller, request: Close) -> Reply<'_, ()> {
        Box::pin(async move {
            self.lock().open.remove(&request.id);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{
        pin::pin,
        task::{Context, Poll, Waker},
    };

    use super::*;
    use crate::tls::Decode;

    fn now<T>(work: impl Future<Output = Result<T, Failure>>) -> Result<T, String> {
        match pin!(work).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(done) => done.map_err(|failure| failure.code),
            Poll::Pending => panic!("the fake answers at once"),
        }
    }

    #[test]
    fn a_made_up_server_answers_what_is_written() {
        let tls = FakeTls::default();
        let me = Caller::default;
        tls.serve("mail.test", |_, heard| match heard {
            [] => b"* OK hi\r\n".to_vec(),
            _ => b"aGk=\r\nrest".to_vec(),
        });
        let request = Connect {
            host: "mail.test".to_owned(),
            ..Connect::default()
        };
        let id = now(tls.connect(me(), request.clone())).unwrap().id;
        let line = Read {
            id,
            line: true,
            ..Read::default()
        };
        assert_eq!(now(tls.read(me(), line)).unwrap().data.0, b"* OK hi\r\n");
        assert_eq!(now(tls.read(me(), line)), Err("timeout".to_owned()));
        let hello = Write {
            id,
            data: Bytes(b"hello".to_vec()),
        };
        now(tls.write(me(), hello)).unwrap();
        let keep = Keep {
            id,
            length: 6,
            decode: Decode::Base64,
            ..Keep::default()
        };
        assert_eq!(now(tls.keep(me(), keep)).unwrap().size, 2);
        assert_eq!(now(tls.read(me(), line)), Err("timeout".to_owned()));
        let some = Read {
            id,
            most: 3,
            ..Read::default()
        };
        assert_eq!(now(tls.read(me(), some)).unwrap().data.0, b"res");
        assert_eq!((tls.open(), tls.asked().len()), (1, 1));
        now(tls.close(me(), Close { id })).unwrap();
        assert_eq!(now(tls.read(me(), some)), Err("gone".to_owned()));
        tls.refuse("mail.test", Failure::new("certificate", "not trusted"));
        assert_eq!(
            now(tls.connect(me(), request)),
            Err("certificate".to_owned())
        );
    }
}
