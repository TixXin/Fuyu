mod keep;
mod line;
mod reach;
mod service;
mod switch;

pub use service::TlsService;

use std::{
    collections::BTreeMap,
    future::Future,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::Duration,
};

use app_system_base::{blob::Blobs, oneshot};
use fuyu_system_base::Failure;
use fuyu_system_base::Error;
use fuyu_system_net::{
    net::ProxyChoice,
    tls::{
        Close, Connect, Connected, Got, MAX_OPEN, MAX_WAIT_MS, MAX_WRITE, Read, UNUSED_MS, Write,
        codes,
    },
};
use rustls_platform_verifier::BuilderVerifierExt;
use tokio::{io::AsyncWriteExt, task::AbortHandle, time::timeout};
use tokio_rustls::{
    TlsConnector,
    rustls::{self, ClientConfig, crypto::aws_lc_rs},
};

use crate::{Net, proxy::explicit};
use line::{Halves, Line, Stream, broke};
pub(crate) use reach::Plain;
use reach::Target;

type Result<T> = std::result::Result<T, Failure>;

const CONNECT: Duration = Duration::from_secs(15);
const LONGEST_CONNECT: Duration = Duration::from_secs(120);
const SILENCE: Duration = Duration::from_secs(60);
const LONGEST_SILENCE: Duration = Duration::from_millis(MAX_WAIT_MS as u64);
const WRITE: Duration = Duration::from_secs(60);
const GOODBYE: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Book {
    next: u64,
    lines: BTreeMap<u64, Arc<Line>>,
}

struct Inner {
    net: Net,
    blobs: Option<Blobs>,
    config: OnceLock<Arc<ClientConfig>>,
    book: Mutex<Book>,
}

#[derive(Clone)]
pub struct Tls {
    inner: Arc<Inner>,
}

struct Place {
    tls: Tls,
    id: u64,
    line: Arc<Line>,
    stays: bool,
}

impl Drop for Place {
    fn drop(&mut self) {
        if !self.stays {
            self.tls.forget(self.id);
        }
    }
}

struct Task(AbortHandle);

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Tls {
    pub fn new(net: Net, blobs: Option<Blobs>) -> Self {
        Self {
            inner: Arc::new(Inner {
                net,
                blobs,
                config: OnceLock::new(),
                book: Mutex::default(),
            }),
        }
    }

    #[cfg(test)]
    fn trusting(net: Net, blobs: Option<Blobs>, config: ClientConfig) -> Self {
        let tls = Self::new(net, blobs);
        let _ = tls.inner.config.set(Arc::new(config));
        tls
    }

    pub fn open(&self) -> usize {
        self.book().lines.len()
    }

    pub fn release(&self, owner: &str) {
        let mut book = self.book();
        book.lines.retain(|_, line| {
            let stays = line.owner != owner;
            if !stays {
                line.closed.send_replace(true);
            }
            stays
        });
    }

    pub async fn connect(&self, owner: &str, request: Connect) -> Result<Connected> {
        let target = Target::of(&request.host, request.port)?;
        let choice = match request.proxy {
            ProxyChoice::Url { url } => ProxyChoice::Url {
                url: explicit(&url)
                    .ok_or_else(|| Error::invalid("not a proxy address that can be used"))?,
            },
            choice => choice,
        };
        let config = self.config()?;
        let limit = span(request.timeout_ms, CONNECT, LONGEST_CONNECT);
        let mut place = self.reserve(owner)?;
        let (net, who, start) = (self.inner.net.clone(), owner.to_owned(), request.start);
        let work = async move {
            let connecting = async {
                let reached = reach_out(net, who, "https", &target, choice, Arc::clone(&config));
                let (mut plain, proxied) = reached.await?;
                switch::encrypted_next(&mut plain, start).await?;
                Ok((shake(plain, &target, config).await?, proxied))
            };
            timeout(limit, connecting)
                .await
                .unwrap_or_else(|_| Err(Error::timeout("connecting took too long").into()))
        };
        let (stream, proxied) = self.run(&place.line, work).await?;
        place.line.fill(stream);
        if *place.line.closed.borrow() {
            return Err(gone());
        }
        place.stays = true;
        Ok(Connected::new().with_id(place.id).with_proxied(proxied))
    }

    pub(crate) async fn wire(
        &self,
        owner: &str,
        host: &str,
        port: u16,
        encrypted: bool,
        choice: ProxyChoice,
    ) -> Result<Plain> {
        let target = Target::of(host, port)?;
        let config = self.config()?;
        let (net, who) = (self.inner.net.clone(), owner.to_owned());
        let scheme = if encrypted { "wss" } else { "ws" };
        let reached = reach_out(net, who, scheme, &target, choice, Arc::clone(&config));
        let (plain, _) = reached.await?;
        if !encrypted {
            return Ok(plain);
        }
        Ok(Box::new(shake(plain, &target, config).await?))
    }

    pub async fn read(&self, owner: &str, wish: Read) -> Result<Got> {
        let line = self.find(owner, wish.id)?;
        let _turn = line.turn()?;
        let incoming = Arc::clone(&halves(&line)?.incoming);
        let limit = span(wish.timeout_ms, SILENCE, LONGEST_SILENCE);
        let work = async move {
            let mut incoming = incoming.lock_owned().await;
            let waiting = async {
                loop {
                    if let Some(length) = incoming.ready(&wish) {
                        return length;
                    }
                    incoming.more().await?;
                }
            };
            let length = timeout(limit, waiting)
                .await
                .unwrap_or_else(|_| Err(silent()))?;
            Ok((incoming, length))
        };
        let (mut incoming, length) = self
            .run(&line, work)
            .await
            .inspect_err(|failure| self.forget_if_gone(wish.id, failure))?;
        Ok(incoming.take(length))
    }

    pub async fn write(&self, owner: &str, request: Write) -> Result<()> {
        let data = request.data.0;
        if data.len() > MAX_WRITE {
            let most = format!("one write takes at most {MAX_WRITE} bytes");
            return Err(Error::invalid(most).into());
        }
        let line = self.find(owner, request.id)?;
        line.touch();
        let outgoing = Arc::clone(&halves(&line)?.outgoing);
        let mut place = self.at_risk(request.id, &line);
        let work = async move {
            let sending = async {
                let mut outgoing = outgoing.lock().await;
                outgoing.write_all(&data).await?;
                outgoing.flush().await
            };
            timeout(WRITE, sending)
                .await
                .map_err(|_| Failure::from(Error::timeout("the server takes no more")))?
                .map_err(|error| broke(&error))
        };
        self.run(&line, work).await?;
        place.stays = true;
        Ok(())
    }

    pub fn close(&self, owner: &str, request: Close) {
        let Ok(line) = self.find(owner, request.id) else {
            return;
        };
        self.forget(request.id);
        if let (Some(halves), Ok(runtime)) = (line.halves(), self.inner.net.runtime()) {
            let outgoing = Arc::clone(&halves.outgoing);
            runtime.spawn(async move {
                let goodbye = async { outgoing.lock().await.shutdown().await };
                let _ = timeout(GOODBYE, goodbye).await;
            });
        }
    }

    fn config(&self) -> Result<Arc<ClientConfig>> {
        if let Some(config) = self.inner.config.get() {
            return Ok(Arc::clone(config));
        }
        let failed = |error: rustls::Error| Error::failed(error.to_string());
        let provider = Arc::new(aws_lc_rs::default_provider());
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(failed)?
            .with_platform_verifier()
            .map_err(failed)?
            .with_no_client_auth();
        Ok(Arc::clone(
            self.inner.config.get_or_init(|| Arc::new(config)),
        ))
    }

    fn reserve(&self, owner: &str) -> Result<Place> {
        let mut book = self.book();
        let mine = book.lines.iter().filter(|(_, line)| line.owner == owner);
        if mine.clone().count() >= MAX_OPEN {
            let oldest = mine.max_by_key(|(_, line)| line.unused());
            let (id, line) = oldest
                .filter(|(_, line)| line.unused() >= Duration::from_millis(UNUSED_MS))
                .ok_or_else(|| {
                    Error::busy(format!("a plugin can have {MAX_OPEN} connections open"))
                })?;
            line.closed.send_replace(true);
            let id = *id;
            book.lines.remove(&id);
        }
        book.next += 1;
        let id = book.next;
        let line = Arc::new(Line::new(owner));
        book.lines.insert(id, Arc::clone(&line));
        drop(book);
        Ok(self.at_risk(id, &line))
    }

    fn at_risk(&self, id: u64, line: &Arc<Line>) -> Place {
        Place {
            tls: self.clone(),
            id,
            line: Arc::clone(line),
            stays: false,
        }
    }

    fn find(&self, owner: &str, id: u64) -> Result<Arc<Line>> {
        let book = self.book();
        let line = book.lines.get(&id).filter(|line| line.owner == owner);
        line.cloned().ok_or_else(gone)
    }

    fn forget(&self, id: u64) {
        if let Some(line) = self.book().lines.remove(&id) {
            line.closed.send_replace(true);
        }
    }

    fn forget_if_gone(&self, id: u64, failure: &Failure) {
        if failure.code == gone().code {
            self.forget(id);
        }
    }

    async fn run<T: Send + 'static>(
        &self,
        line: &Line,
        work: impl Future<Output = Result<T>> + Send + 'static,
    ) -> Result<T> {
        let mut closed = line.closed.subscribe();
        let (give, take) = oneshot::channel();
        let task = self.inner.net.runtime()?.spawn(async move {
            let closing = async move {
                let _ = closed.wait_for(|closed| *closed).await;
            };
            let outcome = tokio::select! {
                biased;
                () = closing => Err(gone()),
                outcome = work => outcome,
            };
            give.send(outcome);
        });
        let _task = Task(task.abort_handle());
        take.await.unwrap_or_else(|| Err(gone()))
    }

    fn book(&self) -> MutexGuard<'_, Book> {
        self.inner
            .book
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

async fn reach_out(
    net: Net,
    owner: String,
    scheme: &'static str,
    target: &Target,
    choice: ProxyChoice,
    config: Arc<ClientConfig>,
) -> Result<(Plain, bool)> {
    let asked = target.clone();
    let way = tokio::task::spawn_blocking(move || {
        net.way_to(&owner, scheme, &asked.host, asked.port, &choice)
    });
    let via = way
        .await
        .map_err(|error| Error::failed(error.to_string()))?;
    let plain = reach::open(target, via.as_deref(), config).await?;
    Ok((plain, via.is_some()))
}

async fn shake(plain: Plain, target: &Target, config: Arc<ClientConfig>) -> Result<Stream> {
    let name = target.name()?;
    let shaken = TlsConnector::from(config).connect(name, plain).await;
    shaken.map_err(|error| {
        let inner = error.get_ref().and_then(|inner| inner.downcast_ref());
        match inner {
            Some(rustls::Error::InvalidCertificate(_) | rustls::Error::NoCertificatesPresented) => {
                Failure::new(codes::CERTIFICATE, error.to_string())
            }
            Some(rustls::Error::InvalidMessage(_)) => {
                Failure::new(codes::NO_ENCRYPTION, error.to_string())
            }
            _ => Error::failed(error.to_string()).into(),
        }
    })
}

fn halves(line: &Line) -> Result<&Halves> {
    line.halves().ok_or_else(gone)
}

fn gone() -> Failure {
    Error::gone("the connection is closed").into()
}

fn silent() -> Failure {
    Error::timeout("the server said nothing for too long").into()
}

fn span(millis: u32, usual: Duration, longest: Duration) -> Duration {
    match millis {
        0 => usual,
        millis => Duration::from_millis(millis.into()).min(longest),
    }
}

#[cfg(test)]
mod tests;
