mod answer;
mod gate;
mod listen;
mod reply;
mod service;
mod state;

use std::{
    net::{Ipv4Addr, SocketAddr, TcpListener},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use app_system_base::{Error, Result, blob::Blobs, events::Events};
use fuyu_system_net::http_server::{
    HOLD_MS, Listening, MAX_BODY, MAX_FALLBACK, MAX_HOLD_MS, MAX_MOUNTS, MAX_PORTS, Mount, Mounted,
    Request, Respond,
};

pub use service::HttpServerService;

use gate::Gate;
use listen::Listening as Open;
use reply::Reply;
use state::{Ended, Mounting, Port, State};

const LONGEST_PATH: usize = 256;

struct Inner {
    events: Arc<dyn Events>,
    blobs: Blobs,
    preferred: u16,
    state: Mutex<State>,
}

#[derive(Clone)]
pub struct HttpServer {
    inner: Arc<Inner>,
}

fn bind(port: u16) -> Result<(TcpListener, u16)> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let failed = |error: std::io::Error| match error.kind() {
        std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied => {
            Error::busy(format!("port {port} is taken: {error}"))
        }
        _ => Error::failed(format!("port {port} could not be opened: {error}")),
    };
    let listener = TcpListener::bind(address).map_err(failed)?;
    listener.set_nonblocking(true).map_err(failed)?;
    let port = listener.local_addr().map_err(failed)?.port();
    Ok((listener, port))
}

fn mount_path(written: &str) -> Result<String> {
    let fine = written.starts_with('/')
        && written.len() <= LONGEST_PATH
        && written
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && byte != b'?' && byte != b'#');
    if !fine {
        return Err(Error::invalid(
            "a mounted path starts with / and has no spaces, ? or #",
        ));
    }
    let trimmed = written.trim_end_matches('/');
    Ok(if trimmed.is_empty() { "/" } else { trimmed }.to_owned())
}

fn token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|error| Error::failed(format!("no random numbers: {error}")))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn who(owner: &str) -> Result<()> {
    if owner.is_empty() {
        return Err(Error::invalid("only plugins mount and listen"));
    }
    Ok(())
}

impl HttpServer {
    pub fn new(events: Arc<dyn Events>, blobs: Blobs, preferred: u16) -> Self {
        let inner = Inner {
            events,
            blobs,
            preferred,
            state: Mutex::default(),
        };
        Self {
            inner: Arc::new(inner),
        }
    }

    fn turn(&self, owner: &str) -> u64 {
        self.state().turns.get(owner).copied().unwrap_or_default()
    }

    fn current(&self, owner: &str, turn: u64) -> Result<MutexGuard<'_, State>> {
        let state = self.state();
        if state.turns.get(owner).copied().unwrap_or_default() != turn {
            return Err(Error::gone("the plugin was turned off"));
        }
        Ok(state)
    }

    pub fn listen(&self, owner: &str, port: u16) -> Result<Listening> {
        self.listen_at(owner, self.turn(owner), port)
    }

    fn listen_at(&self, owner: &str, turn: u64, port: u16) -> Result<Listening> {
        who(owner)?;
        let mut state = self.current(owner, turn)?;
        if let Some(held) = state.ports.get(&port) {
            return match &held.owner {
                Some(by) if by == owner => Ok(Listening::new(port)),
                _ => Err(Error::busy(format!("port {port} is taken"))),
            };
        }
        let mine = state
            .ports
            .values()
            .filter(|one| one.owner.as_deref() == Some(owner));
        if mine.count() >= MAX_PORTS {
            return Err(Error::busy(format!(
                "a plugin can listen on {MAX_PORTS} ports"
            )));
        }
        let (listener, port) = bind(port)?;
        let open = Open::start(self.clone(), listener, port)?;
        state
            .ports
            .insert(port, Port::new(Some(owner.to_owned()), open));
        Ok(Listening::new(port))
    }

    pub fn mount(&self, owner: &str, request: Mount) -> Result<Mounted> {
        self.mount_at(owner, self.turn(owner), request)
    }

    fn mount_at(&self, owner: &str, turn: u64, request: Mount) -> Result<Mounted> {
        who(owner)?;
        let path = mount_path(&request.path)?;
        if request.hold_ms > MAX_HOLD_MS {
            return Err(Error::invalid(format!(
                "a request is held at most {MAX_HOLD_MS} ms"
            )));
        }
        let hold = match request.hold_ms {
            0 => HOLD_MS,
            asked => asked,
        };
        let fallback = Reply::read(owner, request.fallback, &self.inner.blobs, MAX_FALLBACK)?;
        request
            .auth
            .validate()
            .map_err(|failure| Error::invalid(failure.message))?;
        let mut state = self.current(owner, turn)?;
        let existing = match request.port {
            0 => state.shared,
            port => {
                let usable = state
                    .ports
                    .get(&port)
                    .is_some_and(|one| one.owner.as_deref().is_none_or(|by| by == owner));
                if !usable {
                    return Err(Error::not_found(format!(
                        "you do not listen on port {port}"
                    )));
                }
                Some(port)
            }
        };
        let port_entry = existing.and_then(|port| state.ports.get(&port));
        let theirs = port_entry.and_then(|one| one.mounts.get(&path));
        if theirs.is_some_and(|one| one.owner != owner) {
            return Err(Error::busy(format!("{path} is taken")));
        }
        if let Some(one) = port_entry {
            let collides = one.mounts.iter().any(|(mounted, m)| {
                m.owner != owner
                    && m.gate.path_prefix(mounted).is_some_and(|secret_path| {
                        path == secret_path
                            || path
                                .strip_prefix(&secret_path)
                                .is_some_and(|rest| rest.starts_with('/'))
                    })
            });
            if collides {
                return Err(Error::busy(format!("{path} is taken")));
            }
        }
        if theirs.is_none() && state.mounts_of(owner) >= MAX_MOUNTS {
            return Err(Error::busy(format!(
                "a plugin can mount {MAX_MOUNTS} paths"
            )));
        }
        let kept_session = theirs
            .and_then(|one| one.gate.session_token())
            .map(str::to_owned);
        let (gate, token) = Gate::compile(request.auth, kept_session.as_deref(), token)?;
        if let Some(secret_path) = gate.path_prefix(&path)
            && port_entry.is_some_and(|one| {
                one.mounts.iter().any(|(mounted, m)| {
                    m.owner != owner
                        && (*mounted == secret_path
                            || mounted
                                .strip_prefix(&secret_path)
                                .is_some_and(|rest| rest.starts_with('/')))
                })
            })
        {
            return Err(Error::busy(format!("{path} is taken")));
        }
        let port = match existing {
            Some(port) => port,
            None => self.open_shared(&mut state)?,
        };
        let url = gate.url(&path, port);
        let mounting = Mounting {
            owner: owner.to_owned(),
            gate,
            hold: Duration::from_millis(u64::from(hold)),
            fallback,
        };
        if let Some(one) = state.ports.get_mut(&port) {
            one.mounts.insert(path, mounting);
        }
        Ok(Mounted::new(url, port, token))
    }

    pub fn unmount(&self, owner: &str, port: u16, path: &str) -> Result<()> {
        self.unmount_at(owner, self.turn(owner), port, path)
    }

    fn unmount_at(&self, owner: &str, turn: u64, port: u16, path: &str) -> Result<()> {
        let path = mount_path(path)?;
        let ended = {
            let mut state = self.current(owner, turn)?;
            let port = match port {
                0 => state.shared.unwrap_or(0),
                port => port,
            };
            let mounted = state
                .ports
                .get_mut(&port)
                .filter(|one| one.mounts.get(&path).is_some_and(|one| one.owner == owner));
            let Some(mounted) = mounted else {
                return Err(Error::not_found(format!("{path} is not mounted by you")));
            };
            mounted.mounts.remove(&path);
            let mut ended = state.end(|held| held.port == port && held.request.mount == path);
            ended.closed.extend(state.close_unused());
            ended
        };
        self.finish(ended);
        Ok(())
    }

    pub fn close(&self, owner: &str, port: u16) -> Result<()> {
        self.close_at(owner, self.turn(owner), port)
    }

    fn close_at(&self, owner: &str, turn: u64, port: u16) -> Result<()> {
        let ended = {
            let mut state = self.current(owner, turn)?;
            let mine = state
                .ports
                .get(&port)
                .is_some_and(|one| one.owner.as_deref() == Some(owner));
            if !mine {
                return Err(Error::not_found(format!(
                    "you do not listen on port {port}"
                )));
            }
            let mut ended = state.end(|held| held.port == port);
            ended
                .closed
                .extend(state.ports.remove(&port).map(|one| one.open));
            ended
        };
        self.finish(ended);
        Ok(())
    }

    pub fn respond(&self, owner: &str, request: Respond) -> Result<()> {
        let reply = Reply::read(owner, request.response, &self.inner.blobs, MAX_BODY)?;
        let id = request.id;
        let gone = || Error::gone(format!("nobody waits for request {id}"));
        let (blob, told) = {
            let mut state = self.state();
            let theirs = state.held.get(&id).is_some_and(|held| held.owner != owner);
            let held = if theirs { None } else { state.held.remove(&id) };
            match held {
                Some(held) => (held.blob, held.answer.send(reply).is_ok()),
                None if !theirs && id > 0 && id <= state.last => return Err(gone()),
                None => return Err(Error::not_found(format!("there is no request {id}"))),
            }
        };
        self.drop_body(owner, blob);
        if told { Ok(()) } else { Err(gone()) }
    }

    pub fn pending(&self, owner: &str) -> Vec<Request> {
        let state = self.state();
        let mine = state.held.values().filter(|held| held.owner == owner);
        mine.map(|held| held.request.clone()).collect()
    }

    pub fn release(&self, owner: &str) {
        let ended = {
            let mut state = self.state();
            *state.turns.entry(owner.to_owned()).or_default() += 1;
            for port in state.ports.values_mut() {
                port.mounts.retain(|_, one| one.owner != owner);
            }
            let mut ended = state.end(|held| held.owner == owner);
            let owned: Vec<u16> = state
                .ports
                .iter()
                .filter(|(_, one)| one.owner.as_deref() == Some(owner))
                .map(|(port, _)| *port)
                .collect();
            let closed = owned.iter().filter_map(|port| state.ports.remove(port));
            ended.closed.extend(closed.map(|one| one.open));
            ended.closed.extend(state.close_unused());
            ended
        };
        self.finish(ended);
    }

    fn open_shared(&self, state: &mut State) -> Result<u16> {
        let (listener, port) = bind(self.inner.preferred).or_else(|_| bind(0))?;
        let open = Open::start(self.clone(), listener, port)?;
        state.ports.insert(port, Port::new(None, open));
        state.shared = Some(port);
        Ok(port)
    }

    fn finish(&self, ended: Ended) {
        for held in ended.held {
            self.drop_body(&held.owner, held.blob);
            let _ = held.answer.send(held.fallback);
        }
        for open in ended.closed {
            open.stop();
        }
    }

    fn drop_body(&self, owner: &str, blob: Option<u64>) {
        if let Some(id) = blob {
            self.inner.blobs.remove(owner, id);
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests;
