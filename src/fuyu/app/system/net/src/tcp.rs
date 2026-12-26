use std::{
    collections::BTreeMap,
    io::ErrorKind,
    net::IpAddr,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use fuyu_system_base::{BoxFuture, Bytes, Caller, Error, Failure};
use fuyu_system_net::tcp::{
    Close, FIRST_USE_MS, Got, MAX_OPEN, Open, Opened, Read, Tcp, WRITE_MS, Write,
};
use reqwest::Url;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{
        TcpStream, lookup_host,
        tcp::{OwnedReadHalf, OwnedWriteHalf},
    },
    sync::{Mutex as BufferLock, Semaphore, watch},
    task::AbortHandle,
    time::{Instant, sleep, sleep_until},
};

use crate::Net;

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;
type Closed = watch::Receiver<()>;

struct Task(AbortHandle);

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct Socket {
    reader: Arc<Semaphore>,
    incoming: Arc<BufferLock<BufReader<OwnedReadHalf>>>,
    outgoing: Option<OwnedWriteHalf>,
    unclaimed: Option<Task>,
}

struct Entry {
    owner: String,
    close: watch::Sender<()>,
    socket: Option<Socket>,
}

#[derive(Default)]
struct Book {
    next: u64,
    entries: BTreeMap<u64, Entry>,
}

pub struct TcpService {
    net: Net,
    book: Arc<Mutex<Book>>,
}

struct Pending<'a> {
    service: &'a TcpService,
    id: u64,
    done: bool,
}

impl Drop for Pending<'_> {
    fn drop(&mut self) {
        if !self.done {
            self.service.book().entries.remove(&self.id);
        }
    }
}

impl TcpService {
    pub fn new(net: Net) -> Self {
        Self { net, book: Arc::default() }
    }

    pub fn release(&self, owner: &str) {
        self.book().entries.retain(|_, entry| entry.owner != owner);
    }

    fn book(&self) -> MutexGuard<'_, Book> {
        self.book.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn reserve(&self, owner: &str) -> Result<(Pending<'_>, Closed), Failure> {
        let mut book = self.book();
        if book.entries.values().filter(|entry| entry.owner == owner).count() >= MAX_OPEN {
            return Err(Error::busy("too many TCP connections").into());
        }
        book.next += 1;
        let id = book.next;
        let (close, closed) = watch::channel(());
        book.entries.insert(id, Entry { owner: owner.to_owned(), close, socket: None });
        Ok((Pending { service: self, id, done: false }, closed))
    }

    fn install(&self, id: u64, stream: TcpStream) -> Result<(), Failure> {
        let weak = Arc::downgrade(&self.book);
        let expiry = self.net.runtime()?.spawn(async move {
            sleep(millis(FIRST_USE_MS)).await;
            if let Some(book) = weak.upgrade() {
                let mut book = book.lock().unwrap_or_else(PoisonError::into_inner);
                let socket = book.entries.get(&id).and_then(|entry| entry.socket.as_ref());
                if socket.is_some_and(|socket| socket.unclaimed.is_some()) {
                    book.entries.remove(&id);
                }
            }
        });
        let (incoming, outgoing) = stream.into_split();
        let socket = Socket {
            reader: Arc::new(Semaphore::new(1)),
            incoming: Arc::new(BufferLock::new(BufReader::new(incoming))),
            outgoing: Some(outgoing),
            unclaimed: Some(Task(expiry.abort_handle())),
        };
        let mut book = self.book();
        let entry = book.entries.get_mut(&id).ok_or_else(gone)?;
        entry.socket = Some(socket);
        Ok(())
    }

    fn take<T>(
        &self,
        caller: &Caller,
        id: u64,
        half: impl FnOnce(&mut Socket) -> Option<T>,
    ) -> Result<(T, Closed), Failure> {
        let mut book = self.book();
        let entry = book.entries
            .get_mut(&id)
            .filter(|entry| entry.owner == caller.plugin().unwrap_or(""))
            .ok_or_else(gone)?;
        let socket = entry.socket.as_mut().ok_or_else(gone)?;
        let turn = half(socket).ok_or_else(|| Error::busy("TCP operation already in progress"))?;
        socket.unclaimed = None;
        Ok((turn, entry.close.subscribe()))
    }

    async fn run<T: Send + 'static>(
        &self,
        mut closed: Closed,
        timeout_ms: u32,
        work: impl Future<Output = Result<T, Failure>> + Send + 'static,
    ) -> Result<T, Failure> {
        let deadline = Instant::now() + millis(timeout_ms);
        let task = self.net.runtime()?.spawn(async move {
            tokio::select! {
                biased;
                _ = closed.changed() => Err(gone()),
                _ = sleep_until(deadline) => Err(Error::timeout("TCP operation timed out").into()),
                result = work => result,
            }
        });
        let _abort = Task(task.abort_handle());
        task.await.unwrap_or_else(|_| Err(gone()))
    }
}

impl Tcp for TcpService {
    fn open(&self, caller: Caller, request: Open) -> Reply<'_, Opened> {
        Box::pin(async move {
            let host = host_of(&request)?;
            let owner = caller.plugin().unwrap_or("");
            let (mut pending, closed) = self.reserve(owner)?;
            let id = pending.id;
            let work = connect(self.net.clone(), owner.to_owned(), host, request.port);
            let stream = self.run(closed, request.timeout_ms, work).await?;
            self.install(id, stream)?;
            pending.done = true;
            Ok(Opened::new(id))
        })
    }

    fn write(&self, caller: Caller, request: Write) -> Reply<'_, ()> {
        Box::pin(async move {
            request.validate()?;
            let id = request.id;
            let (mut outgoing, closed) = self.take(&caller, id, |socket| socket.outgoing.take())?;
            let mut pending = Pending { service: self, id, done: false };
            let send = async move {
                outgoing.write_all(&request.data.0).await.map_err(|_| gone())?;
                Ok(outgoing)
            };
            let outgoing = self.run(closed, WRITE_MS, send).await?;
            let mut book = self.book();
            let socket = book.entries.get_mut(&id)
                .and_then(|entry| entry.socket.as_mut())
                .ok_or_else(gone)?;
            socket.outgoing = Some(outgoing);
            pending.done = true;
            Ok(())
        })
    }

    fn read(&self, caller: Caller, request: Read) -> Reply<'_, Got> {
        Box::pin(async move {
            request.validate()?;
            let id = request.id;
            let ((_turn, incoming), closed) = self.take(&caller, id, |socket| {
                let turn = Arc::clone(&socket.reader).try_acquire_owned().ok()?;
                Some((turn, Arc::clone(&socket.incoming)))
            })?;
            let receive = async move {
                let mut incoming = incoming.lock_owned().await;
                incoming.fill_buf().await.map_err(|_| gone())?;
                Ok(incoming)
            };
            let received = self.run(closed, request.timeout_ms, receive).await;
            let mut book = self.book();
            if !book.entries.contains_key(&id) {
                return Err(gone());
            }
            let mut incoming = received.inspect_err(|error| {
                if error.is("gone") {
                    book.entries.remove(&id);
                }
            })?;
            let count = incoming.buffer().len().min(request.most as usize);
            if count == 0 {
                book.entries.remove(&id);
            }
            drop(book);
            let data = Bytes(incoming.buffer()[..count].to_vec());
            incoming.consume(count);
            Ok(Got::new(data))
        })
    }

    fn close(&self, caller: Caller, request: Close) -> Reply<'_, ()> {
        Box::pin(async move {
            let mut book = self.book();
            let owner = caller.plugin().unwrap_or("");
            if book.entries.get(&request.id).is_some_and(|entry| entry.owner == owner) {
                book.entries.remove(&request.id);
            }
            Ok(())
        })
    }
}

fn millis(ms: u32) -> Duration {
    Duration::from_millis(ms.into())
}

fn gone() -> Failure {
    Error::gone("TCP connection closed").into()
}

fn host_of(request: &Open) -> Result<String, Failure> {
    let host = request.checked_host()?;
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(ip.to_string());
    }
    let invalid = || Error::invalid("invalid TCP host name");
    let url = Url::parse(&format!("https://{host}/")).map_err(|_| invalid())?;
    let name = url.domain().ok_or_else(invalid)?;
    Open::new(name, request.port, request.timeout_ms).checked_host()?;
    Ok(name.to_owned())
}

async fn connect(net: Net, owner: String, host: String, port: u16) -> Result<TcpStream, Failure> {
    let place = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    tokio::task::spawn_blocking(move || net.note(&owner, place))
        .await
        .map_err(|_| Error::failed("could not record TCP endpoint"))?;
    let missing = || Failure::new("no-host", "cannot resolve TCP host");
    let addresses: Vec<_> = lookup_host((host.as_str(), port))
        .await
        .map_err(|_| missing())?
        .collect();
    if addresses.is_empty() {
        return Err(missing());
    }
    TcpStream::connect(addresses.as_slice())
        .await
        .map_err(|error| match error.kind() {
            ErrorKind::ConnectionRefused => Failure::new("refused", "TCP connection refused"),
            ErrorKind::TimedOut => Error::timeout("TCP connection timed out").into(),
            _ => Error::unreachable("cannot reach TCP endpoint").into(),
        })
}

#[cfg(test)]
mod tests;
