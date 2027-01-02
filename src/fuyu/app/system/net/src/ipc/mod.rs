#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

use std::{
    collections::BTreeMap,
    io::{self, Read as StdRead},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use app_system_base::blob::Blobs;
use fuyu_system_base::{BoxFuture, Bytes, Caller, Error, Failure};
use fuyu_system_net::ipc::{
    Address, Close, FIRST_USE_MS, Got, Ipc, Kept, MAX_BLOB, MAX_OPEN, Open, Opened, Read, ReadBlob,
    WRITE_BLOB_MS, WRITE_MS, Write, WriteBlob,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, ReadHalf, WriteHalf},
    sync::{Mutex as BufferLock, Semaphore, mpsc, watch},
    task::AbortHandle,
    time::{Instant, sleep, sleep_until, timeout},
};

use crate::Net;

#[cfg(windows)]
type Stream = win::Stream;
#[cfg(target_os = "macos")]
type Stream = mac::Stream;
#[cfg(not(any(windows, target_os = "macos")))]
type Stream = tokio::io::DuplexStream;

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;
type Closed = watch::Receiver<()>;

const BLOB_CHUNK: usize = 64 * 1024;
const AHEAD: usize = 8;

struct Task(AbortHandle);

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct Socket {
    reader: Arc<Semaphore>,
    incoming: Arc<BufferLock<BufReader<ReadHalf<Stream>>>>,
    outgoing: Option<WriteHalf<Stream>>,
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

pub struct IpcService {
    net: Net,
    blobs: Option<Blobs>,
    book: Arc<Mutex<Book>>,
}

struct Pending<'a> {
    service: &'a IpcService,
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

enum Piece {
    Some(Vec<u8>),
    Last,
}

struct Pieces {
    from: mpsc::Receiver<Piece>,
    now: io::Cursor<Vec<u8>>,
    done: bool,
}

impl StdRead for Pieces {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        loop {
            let read = self.now.read(into)?;
            if read > 0 || self.done || into.is_empty() {
                return Ok(read);
            }
            match self.from.blocking_recv() {
                Some(Piece::Some(data)) => self.now = io::Cursor::new(data),
                Some(Piece::Last) => self.done = true,
                None => return Err(io::ErrorKind::UnexpectedEof.into()),
            }
        }
    }
}

struct Fresh {
    blobs: Blobs,
    owner: String,
    id: u64,
    wanted: bool,
}

impl Drop for Fresh {
    fn drop(&mut self) {
        if !self.wanted {
            self.blobs.remove(&self.owner, self.id);
        }
    }
}

impl IpcService {
    pub fn new(net: Net, blobs: Option<Blobs>) -> Self {
        Self { net, blobs, book: Arc::default() }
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
            return Err(Error::busy("too many IPC connections").into());
        }
        book.next += 1;
        let id = book.next;
        let (close, closed) = watch::channel(());
        book.entries.insert(id, Entry { owner: owner.to_owned(), close, socket: None });
        Ok((Pending { service: self, id, done: false }, closed))
    }

    fn install(&self, id: u64, stream: Stream) -> Result<(), Failure> {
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
        let (incoming, outgoing) = tokio::io::split(stream);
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
        let entry = book
            .entries
            .get_mut(&id)
            .filter(|entry| entry.owner == caller.plugin().unwrap_or(""))
            .ok_or_else(gone)?;
        let socket = entry.socket.as_mut().ok_or_else(gone)?;
        let turn = half(socket).ok_or_else(|| Error::busy("IPC operation already in progress"))?;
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
                _ = sleep_until(deadline) => Err(Error::timeout("IPC operation timed out").into()),
                result = work => result,
            }
        });
        let _abort = Task(task.abort_handle());
        task.await.unwrap_or_else(|_| Err(gone()))
    }

    async fn run_cancellable<T: Send + 'static>(
        &self,
        mut closed: Closed,
        work: impl Future<Output = Result<T, Failure>> + Send + 'static,
    ) -> Result<T, Failure> {
        let task = self.net.runtime()?.spawn(async move {
            tokio::select! {
                biased;
                _ = closed.changed() => Err(gone()),
                result = work => result,
            }
        });
        let _abort = Task(task.abort_handle());
        task.await.unwrap_or_else(|_| Err(gone()))
    }
}

impl Ipc for IpcService {
    fn open(&self, caller: Caller, request: Open) -> Reply<'_, Opened> {
        Box::pin(async move {
            let address = request.validate()?;
            check_supported(&address)?;
            let owner = caller.plugin().unwrap_or("");
            let (mut pending, closed) = self.reserve(owner)?;
            let id = pending.id;
            let work = dial(self.net.clone(), owner.to_owned(), address, request.same_user);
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
            let socket = book
                .entries
                .get_mut(&id)
                .and_then(|entry| entry.socket.as_mut())
                .ok_or_else(gone)?;
            socket.outgoing = Some(outgoing);
            pending.done = true;
            Ok(())
        })
    }

    fn write_blob(&self, caller: Caller, request: WriteBlob) -> Reply<'_, ()> {
        Box::pin(async move {
            request.validate()?;
            let blobs = self
                .blobs
                .clone()
                .ok_or_else(|| Error::unsupported("blobs are not available"))?;
            let owner = caller.plugin().unwrap_or("").to_owned();
            let size = blobs.size(&owner, request.blob)?;
            if request.offset > size {
                return Err(Error::invalid("IPC blob offset is past end").into());
            }
            let avail = size - request.offset;
            let total = match request.length {
                Some(length) if length > avail => {
                    return Err(Error::invalid("IPC blob length exceeds remaining size").into());
                }
                Some(length) => length,
                None => avail,
            };
            if !(1..=MAX_BLOB).contains(&total) {
                return Err(Error::invalid("IPC blob write length is out of range").into());
            }
            let id = request.id;
            let (mut outgoing, closed) = self.take(&caller, id, |socket| socket.outgoing.take())?;
            let mut pending = Pending { service: self, id, done: false };
            let send = async move {
                let mut pos = request.offset;
                let mut left = total;
                while left > 0 {
                    let take = left.min(BLOB_CHUNK as u64);
                    let source = blobs.clone();
                    let who = owner.clone();
                    let chunk = tokio::task::spawn_blocking(move || {
                        source.read(&who, request.blob, pos, Some(take))
                    })
                    .await
                    .map_err(|_| Error::failed("could not read blob"))??;
                    if chunk.len() as u64 != take {
                        return Err(Error::failed("blob changed while writing").into());
                    }
                    outgoing.write_all(&chunk).await.map_err(|_| gone())?;
                    pos += take;
                    left -= take;
                }
                Ok(outgoing)
            };
            let outgoing = self.run(closed, WRITE_BLOB_MS, send).await?;
            let mut book = self.book();
            let socket = book
                .entries
                .get_mut(&id)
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

    fn read_blob(&self, caller: Caller, request: ReadBlob) -> Reply<'_, Kept> {
        Box::pin(async move {
            request.validate()?;
            let blobs = self
                .blobs
                .clone()
                .ok_or_else(|| Error::unsupported("blobs are not available"))?;
            let owner = caller.plugin().unwrap_or("").to_owned();
            let id = request.id;
            let ((_turn, incoming), closed) = self.take(&caller, id, |socket| {
                let turn = Arc::clone(&socket.reader).try_acquire_owned().ok()?;
                Some((turn, Arc::clone(&socket.incoming)))
            })?;
            let mut pending = Pending { service: self, id, done: false };
            let limit = millis(request.timeout_ms);
            let work = async move {
                let (to, from) = mpsc::channel(AHEAD);
                let storing = tokio::task::spawn_blocking(move || {
                    let mut pieces = Pieces {
                        from,
                        now: io::Cursor::default(),
                        done: false,
                    };
                    let blob_id = blobs.put_from(&owner, &mut pieces)?;
                    let fresh = Fresh { blobs, owner, id: blob_id, wanted: false };
                    let size = fresh.blobs.size(&fresh.owner, blob_id)?;
                    Ok::<_, Error>((fresh, size))
                });
                let mut incoming = incoming.lock_owned().await;
                let mut left = request.most;
                let mut end = false;
                while left > 0 {
                    let piece = timeout(limit, incoming.fill_buf())
                        .await
                        .map_err(|_| Failure::from(Error::timeout("IPC read timed out")))?
                        .map_err(|_| gone())?;
                    if piece.is_empty() {
                        end = true;
                        break;
                    }
                    let take = piece.len().min(BLOB_CHUNK).min(left as usize);
                    let data = piece[..take].to_vec();
                    incoming.consume(take);
                    left -= take as u64;
                    if to.send(Piece::Some(data)).await.is_err() {
                        break;
                    }
                }
                let _ = to.send(Piece::Last).await;
                drop(to);
                let (fresh, size) = storing
                    .await
                    .map_err(|error| Error::failed(error.to_string()))??;
                Ok((fresh, size, end))
            };
            let (mut fresh, size, end) = self.run_cancellable(closed, work).await?;
            let mut book = self.book();
            if !book.entries.contains_key(&id) {
                return Err(gone());
            }
            if end {
                book.entries.remove(&id);
            }
            drop(book);
            fresh.wanted = true;
            pending.done = true;
            Ok(Kept::new(fresh.id, size, end))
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
    Error::gone("IPC connection closed").into()
}

fn check_supported(address: &Address) -> Result<(), Failure> {
    #[cfg(windows)]
    {
        match address {
            Address::NamedPipe(_) => Ok(()),
            _ => Err(Error::unsupported("only Windows named pipes are supported on Windows").into()),
        }
    }
    #[cfg(target_os = "macos")]
    {
        match address {
            Address::UnixSocket(_) => Ok(()),
            _ => Err(Error::unsupported("only Unix domain sockets are supported on macOS").into()),
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = address;
        Err(Error::unsupported("IPC is only supported on Windows and macOS").into())
    }
}

async fn dial(net: Net, owner: String, address: Address, same_user: bool) -> Result<Stream, Failure> {
    let place = address.as_str().to_owned();
    tokio::task::spawn_blocking(move || net.note(&owner, place))
        .await
        .map_err(|_| Error::failed("could not record IPC endpoint"))?;
    #[cfg(windows)]
    {
        win::connect(&address, same_user).await
    }
    #[cfg(target_os = "macos")]
    {
        mac::connect(&address, same_user).await
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = same_user;
        Err(Error::unsupported("IPC is only supported on Windows and macOS").into())
    }
}

#[cfg(test)]
mod tests;
