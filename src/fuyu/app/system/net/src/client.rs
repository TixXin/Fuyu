mod download;

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use app_system_base::{
    Error, Result, oneshot,
    subscription::Subscription,
    trace::{Tracer, What, record},
};
use bytes::Bytes;
use fuyu_system_net::net::{Chunk, MAX_RUNNING, ProxyChoice, Request, Validators};
use reqwest::{Method, Proxy, Url, header, redirect};
use tokio::{runtime::Runtime, sync::OwnedSemaphorePermit, task::AbortHandle, time::timeout};

use crate::{
    body::{Budget, Sources, Upload},
    network::{QUIET, once_quiet},
    proxy::{Os, Proxies, ProxySettings, SystemSource, explicit, without_account},
    receive::Cutter,
    redirect as redirects, secret,
    unpack::Unpack,
};

const CONNECT: Duration = Duration::from_secs(15);
const IDLE: Duration = Duration::from_secs(60);
const MAX_REDIRECTS: usize = 10;
const MAX_CLIENTS: usize = 32;

struct Threads(Option<Runtime>);

impl Drop for Threads {
    fn drop(&mut self) {
        if let Some(runtime) = self.0.take() {
            runtime.shutdown_background();
        }
    }
}

type Clients = HashMap<(Duration, Option<String>, redirects::Scope), reqwest::Client>;

#[derive(Default)]
struct Running {
    tasks: HashMap<u64, Active>,
}

struct Active {
    owner: String,
    task: AbortHandle,
    slots: usize,
    download: Option<(String, Arc<AtomicBool>)>,
}

impl Active {
    fn downloading(&self, owner: &str, path: &str) -> bool {
        self.owner == owner && self.download.as_ref().is_some_and(|(file, _)| file == path)
    }

    fn stop(&self) -> bool {
        if let Some((_, flag)) = &self.download
            && flag.swap(true, Ordering::AcqRel)
        {
            return false;
        }
        self.task.abort();
        true
    }
}

struct Inner {
    agent: String,
    sources: Arc<dyn Sources>,
    uploads: Budget,
    proxies: Arc<Proxies>,
    trace: Tracer,
    clients: Mutex<Clients>,
    running: Mutex<Running>,
    threads: Mutex<Option<Threads>>,
    network: Mutex<Option<Subscription>>,
    next: AtomicU64,
    #[cfg(test)]
    simulated_public: Option<std::net::IpAddr>,
}

#[derive(Clone)]
pub struct Net {
    inner: Arc<Inner>,
}

struct Ticket {
    inner: Arc<Inner>,
    id: u64,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let active = lock(&self.inner.running).tasks.remove(&self.id);
        if let Some(active) = active {
            active.stop();
        }
    }
}

impl Net {
    pub fn new(agent: &str, sources: Arc<dyn Sources>, trace: Tracer) -> Self {
        Self::with_system(agent, sources, trace, Arc::new(Os::new(agent)))
    }

    pub fn with_system(
        agent: &str,
        sources: Arc<dyn Sources>,
        trace: Tracer,
        system: Arc<dyn SystemSource>,
    ) -> Self {
        let inner = Inner {
            agent: agent.to_owned(),
            sources,
            uploads: Budget::default(),
            proxies: Arc::new(Proxies::new(system)),
            trace,
            clients: Mutex::default(),
            running: Mutex::default(),
            threads: Mutex::default(),
            network: Mutex::default(),
            next: AtomicU64::new(1),
            #[cfg(test)]
            simulated_public: None,
        };
        Self {
            inner: Arc::new(inner),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_simulated_public(
        agent: &str,
        sources: Arc<dyn Sources>,
        trace: Tracer,
        system: Arc<dyn SystemSource>,
        simulated_public: std::net::IpAddr,
    ) -> Self {
        let inner = Inner {
            agent: agent.to_owned(),
            sources,
            uploads: Budget::default(),
            proxies: Arc::new(Proxies::new(system)),
            trace,
            clients: Mutex::default(),
            running: Mutex::default(),
            threads: Mutex::default(),
            network: Mutex::default(),
            next: AtomicU64::new(1),
            simulated_public: Some(simulated_public),
        };
        Self {
            inner: Arc::new(inner),
        }
    }

    pub fn set_proxy(&self, settings: ProxySettings) {
        self.inner.proxies.set(settings);
        lock(&self.inner.clients).clear();
    }

    pub fn network_changed(&self) {
        self.inner.network_changed();
    }

    pub fn follow_network(&self) -> Result<()> {
        self.follow_network_after(QUIET)
    }

    pub(crate) fn follow_network_after(&self, quiet: Duration) -> Result<()> {
        let inner = Arc::downgrade(&self.inner);
        let act = Arc::new(move || {
            if let Some(inner) = inner.upgrade() {
                inner.network_changed();
            }
        });
        let watch = self.inner.proxies.system().watch(once_quiet(quiet, act))?;
        *lock(&self.inner.network) = watch;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn connections(&self) -> usize {
        lock(&self.inner.clients).len()
    }

    pub fn running(&self) -> usize {
        lock(&self.inner.running).tasks.len()
    }

    pub fn release(&self, owner: &str) {
        for active in lock(&self.inner.running).tasks.values() {
            if active.owner == owner {
                active.stop();
            }
        }
    }

    pub async fn proxy_for(&self, address: &str) -> Result<Option<String>> {
        let url = address_of(address)?;
        let inner = Arc::clone(&self.inner);
        let chosen = self.runtime()?.spawn_blocking(move || {
            let (host, port) = url.host_str().zip(url.port_or_known_default())?;
            inner.proxies.choose(url.scheme(), host, port)
        });
        let chosen = chosen
            .await
            .map_err(|error| Error::failed(error.to_string()))?;
        Ok(chosen.map(|via| without_account(&via)))
    }

    pub async fn request(
        &self,
        owner: &str,
        request: Request,
        send: impl FnMut(Chunk) -> Result<()> + Send + 'static,
    ) -> Result<()> {
        let (give, take) = oneshot::channel();
        let ticket = self.start(owner, request, give, send)?;
        let outcome = take.await;
        drop(ticket);
        outcome.unwrap_or_else(|| Err(Error::gone("the request was cancelled")))
    }

    fn start(
        &self,
        owner: &str,
        mut request: Request,
        give: oneshot::Sender<Result<()>>,
        send: impl FnMut(Chunk) -> Result<()> + Send + 'static,
    ) -> Result<Ticket> {
        let url = address_of(&request.url)?;
        if request.public_only {
            if matches!(request.proxy, ProxyChoice::Url { .. }) {
                return Err(Error::invalid(
                    "a public-only request cannot use a named proxy",
                ));
            }
            redirects::check_public_url(&url)?;
        }
        if let ProxyChoice::Url { url } = &mut request.proxy {
            *url = explicit(url)
                .ok_or_else(|| Error::invalid("not a proxy address that can be used"))?;
        }
        secret::check(&url, &request.secret_headers, &request.headers)?;
        let method = match request.method.as_str() {
            "" => Method::GET,
            name => Method::from_bytes(name.as_bytes())
                .map_err(|_| Error::invalid("not a request method"))?,
        };
        let text = self.inner.uploads.reserve(&request.body)?;
        let inner = Arc::clone(&self.inner);
        let who = owner.to_owned();
        self.track(owner, 1, None, async move {
            give.send(run(inner, who, url, method, request, text, send).await);
        })
    }

    fn track(
        &self,
        owner: &str,
        slots: usize,
        download: Option<(String, Arc<AtomicBool>)>,
        work: impl Future<Output = ()> + Send + 'static,
    ) -> Result<Ticket> {
        let handle = self.runtime()?;
        let mut running = lock(&self.inner.running);
        if let Some((file, _)) = &download
            && running.tasks.values().any(|task| task.downloading(owner, file))
        {
            return Err(Error::busy("already downloading to that file"));
        }
        let used = running.tasks.values().filter(|task| task.owner == owner)
            .map(|task| task.slots).sum::<usize>();
        if used + slots > MAX_RUNNING {
            return Err(Error::busy(format!(
                "a plugin can have {MAX_RUNNING} requests running"
            )));
        }
        let id = self.inner.next.fetch_add(1, Ordering::SeqCst);
        let task = handle.spawn(work).abort_handle();
        running.tasks.insert(
            id,
            Active {
                owner: owner.to_owned(),
                task,
                slots,
                download,
            },
        );
        Ok(Ticket {
            inner: Arc::clone(&self.inner),
            id,
        })
    }

    pub(crate) fn way_to(
        &self,
        owner: &str,
        scheme: &str,
        host: &str,
        port: u16,
        choice: &ProxyChoice,
    ) -> Option<String> {
        self.inner.way_to(owner, scheme, host, port, choice)
    }

    pub(crate) fn note(&self, owner: &str, place: String) {
        record(&self.inner.trace, owner, What::Domain, place);
    }

    pub(crate) fn system(&self) -> Arc<dyn SystemSource> {
        self.inner.proxies.system()
    }

    pub(crate) fn runtime(&self) -> Result<tokio::runtime::Handle> {
        let mut threads = lock(&self.inner.threads);
        if threads.is_none() {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .thread_name("fuyu-net")
                .enable_all()
                .build()
                .map_err(|error| Error::failed(error.to_string()))?;
            *threads = Some(Threads(Some(runtime)));
        }
        threads
            .as_ref()
            .and_then(|threads| threads.0.as_ref())
            .map(|runtime| runtime.handle().clone())
            .ok_or_else(|| Error::failed("the network thread is not running"))
    }
}

impl Inner {
    fn network_changed(&self) {
        self.proxies.network_changed();
        lock(&self.clients).clear();
    }

    fn route(
        &self,
        owner: &str,
        url: &Url,
        connect: Duration,
        choice: &ProxyChoice,
        scope: redirects::Scope,
    ) -> Result<(reqwest::Client, bool)> {
        let target = url.host_str().zip(url.port_or_known_default());
        let via = if scope.is_public_only() {
            if let Some((host, port)) = target {
                record(&self.trace, owner, What::Domain, format!("{host}:{port}"));
            }
            None
        } else {
            target.and_then(|(host, port)| self.way_to(owner, url.scheme(), host, port, choice))
        };
        let is_direct = via.is_none();
        let client_scope = if is_direct {
            scope
        } else {
            redirects::Scope::Any
        };
        let client = self.client(connect, via, client_scope)?;
        Ok((client, is_direct))
    }

    fn way_to(
        &self,
        owner: &str,
        scheme: &str,
        host: &str,
        port: u16,
        choice: &ProxyChoice,
    ) -> Option<String> {
        record(&self.trace, owner, What::Domain, format!("{host}:{port}"));
        let via = self.proxies.through(choice, scheme, host, port);
        if let (ProxyChoice::Url { .. }, Some(via)) = (choice, &via) {
            self.note_proxy(owner, via);
        }
        via
    }

    fn note_proxy(&self, owner: &str, via: &str) {
        let Ok(via) = Url::parse(via) else { return };
        if let Some(host) = via.host_str() {
            let port = via.port_or_known_default().unwrap_or(1080);
            record(&self.trace, owner, What::Domain, format!("{host}:{port}"));
        }
    }

    fn client(
        &self,
        connect: Duration,
        via: Option<String>,
        scope: redirects::Scope,
    ) -> Result<reqwest::Client> {
        let key = (connect, via, scope);
        let mut clients = lock(&self.clients);
        if let Some(client) = clients.get(&key) {
            return Ok(client.clone());
        }
        let builder = reqwest::Client::builder()
            .user_agent(&self.agent)
            .connect_timeout(connect)
            .dns_resolver(Arc::new(redirects::Names {
                system: self.proxies.system(),
                scope,
                #[cfg(test)]
                simulated_public: self.simulated_public,
            }))
            .redirect(redirect::Policy::none());
        let builder = if scope.is_public_only() {
            builder.pool_max_idle_per_host(0)
        } else {
            builder
        };
        let builder = match key.1.as_deref() {
            Some(via) => builder.proxy(
                Proxy::all(via).map_err(|_| Error::invalid("the proxy address cannot be used"))?,
            ),
            None => builder.no_proxy(),
        };
        let client = builder.build().map_err(failure)?;
        if clients.len() >= MAX_CLIENTS {
            clients.clear();
        }
        clients.insert(key, client.clone());
        Ok(client)
    }
}

trait ReplayBody: Default {
    fn size(&self) -> usize;
    fn replay(&self) -> Option<reqwest::Body>;
}

impl ReplayBody for Bytes {
    fn size(&self) -> usize {
        self.len()
    }

    fn replay(&self) -> Option<reqwest::Body> {
        (!self.is_empty()).then(|| self.clone().into())
    }
}

impl ReplayBody for Option<Arc<Upload>> {
    fn size(&self) -> usize {
        self.as_ref().map_or(0, |upload| upload.total)
    }

    fn replay(&self) -> Option<reqwest::Body> {
        self.as_ref().map(Upload::body)
    }
}

struct Outgoing<B> {
    method: Method,
    url: Url,
    headers: header::HeaderMap,
    secrets: header::HeaderMap,
    body: B,
}

impl<B: ReplayBody> Outgoing<B> {
    fn sent_headers(&self) -> header::HeaderMap {
        let mut headers = self.headers.clone();
        for (name, value) in &self.secrets {
            headers.insert(name.clone(), value.clone());
        }
        let size = self.body.size();
        if size != 0 {
            headers.remove(header::TRANSFER_ENCODING);
            headers.insert(header::CONTENT_LENGTH, header::HeaderValue::from(size as u64));
        }
        headers
    }

    fn follow(&mut self, status: u16, to: Url, starts_here: bool) -> Result<()> {
        let becomes_get = (status == 303 && self.method != Method::HEAD)
            || (matches!(status, 301 | 302) && self.method == Method::POST);
        if becomes_get {
            self.method = Method::GET;
            self.body = B::default();
            for name in [header::CONTENT_TYPE, header::CONTENT_LENGTH] {
                self.headers.remove(name);
            }
        }
        redirects::check(&self.url, &to, starts_here, self.body.size() != 0)?;
        if to.origin() != self.url.origin() {
            let carried = [
                header::ACCEPT,
                header::ACCEPT_LANGUAGE,
                header::USER_AGENT,
                header::CONTENT_TYPE,
                header::CONTENT_LENGTH,
                header::RANGE,
                header::IF_NONE_MATCH,
                header::IF_MODIFIED_SINCE,
            ];
            let dropped: Vec<header::HeaderName> = self
                .headers
                .keys()
                .filter(|name| !carried.contains(name))
                .cloned()
                .collect();
            for name in dropped {
                self.headers.remove(name);
            }
            self.secrets.clear();
        }
        self.url = to;
        Ok(())
    }
}

fn address_of(address: &str) -> Result<Url> {
    let url =
        Url::parse(address).map_err(|error| Error::invalid(format!("not an address: {error}")))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Error::invalid(
            "only http and https addresses can be requested",
        ));
    }
    Ok(url)
}

fn headers_of(request: &Request) -> Result<header::HeaderMap> {
    let mut headers = header::HeaderMap::new();
    let conditions = [
        (header::IF_NONE_MATCH, &request.unless.etag),
        (header::IF_MODIFIED_SINCE, &request.unless.last_modified),
    ];
    let conditions = conditions
        .into_iter()
        .filter_map(|(name, value)| Some((name.to_string(), value.clone()?)));
    for (name, value) in request.headers.iter().cloned().chain(conditions) {
        let invalid = || Error::invalid(format!("{name} is not a header that can be sent"));
        headers.append(
            header::HeaderName::from_bytes(name.as_bytes()).map_err(|_| invalid())?,
            header::HeaderValue::from_bytes(value.as_bytes()).map_err(|_| invalid())?,
        );
    }
    Ok(headers)
}

fn redirected(response: &reqwest::Response, from: &Url) -> Result<Option<Url>> {
    if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
        return Ok(None);
    }
    let Some(location) = response.headers().get(header::LOCATION) else {
        return Ok(None);
    };
    std::str::from_utf8(location.as_bytes())
        .ok()
        .and_then(|location| from.join(location).ok())
        .filter(|to| matches!(to.scheme(), "http" | "https"))
        .map(Some)
        .ok_or_else(|| Error::failed("the server redirected to something that is not an address"))
}

pub(crate) struct SendPolicy {
    pub connect: Duration,
    pub idle: Duration,
    pub proxy: ProxyChoice,
    pub no_redirect: bool,
    pub public_only: bool,
}

async fn send_http(
    inner: &Arc<Inner>,
    owner: &str,
    mut outgoing: Outgoing<impl ReplayBody>,
    policy: SendPolicy,
) -> Result<reqwest::Response> {
    let silent = || Error::timeout("the server said nothing for too long");
    let mut hops = 0;
    let mut scope = if policy.public_only {
        redirects::check_public_url(&outgoing.url)?;
        redirects::Scope::public_only(&outgoing.url)
    } else {
        redirects::Scope::Any
    };
    loop {
        let prepare = Arc::clone(inner);
        let (who, target) = (owner.to_owned(), outgoing.url.clone());
        let choice = policy.proxy.clone();
        let connect = policy.connect;
        let (client, is_direct) = tokio::task::spawn_blocking(move || {
            prepare.route(&who, &target, connect, &choice, scope)
        })
        .await
        .map_err(|error| Error::failed(error.to_string()))??;
        let mut builder = client
            .request(outgoing.method.clone(), outgoing.url.clone())
            .headers(outgoing.sent_headers());
        if let Some(body) = outgoing.body.replay() {
            builder = builder.body(body);
        }
        let response = timeout(policy.idle, builder.send())
            .await
            .map_err(|_| silent())?
            .map_err(failure)?;
        if policy.no_redirect {
            return Ok(response);
        }
        let Some(to) = redirected(&response, &outgoing.url)? else {
            return Ok(response);
        };
        if hops == MAX_REDIRECTS {
            return Err(Error::failed("the server redirected too many times"));
        }
        hops += 1;
        if policy.public_only {
            redirects::check_public_url(&to)?;
        }
        let connected = response.remote_addr().filter(|_| is_direct);
        let starts_here = !policy.public_only && redirects::is_here(&outgoing.url, connected);
        outgoing.follow(response.status().as_u16(), to, starts_here)?;
        scope = if policy.public_only {
            redirects::Scope::public_only(&outgoing.url)
        } else if !starts_here {
            redirects::Scope::Elsewhere
        } else {
            redirects::Scope::Any
        };
    }
}

async fn run(
    inner: Arc<Inner>,
    owner: String,
    url: Url,
    method: Method,
    request: Request,
    text: OwnedSemaphorePermit,
    mut send: impl FnMut(Chunk) -> Result<()>,
) -> Result<()> {
    let millis = |value: u32, default: Duration| match value {
        0 => default,
        value => Duration::from_millis(value.into()),
    };
    let connect = millis(request.connect_timeout_ms, CONNECT);
    let idle = millis(request.idle_timeout_ms, IDLE);
    let total = request.total_timeout_ms;

    let work = async {
        let headers = headers_of(&request)?;
        let secrets = if request.secret_headers.is_empty() || !secret::may_carry(&url) {
            header::HeaderMap::new()
        } else {
            let prepare = Arc::clone(&inner);
            let (who, asked) = (owner.clone(), request.secret_headers);
            tokio::task::spawn_blocking(move || {
                secret::fill(&who, &asked, prepare.sources.as_ref())
            })
            .await
            .map_err(|error| Error::failed(error.to_string()))??
        };
        let prepare = Arc::clone(&inner);
        let parts = request.body;
        let who = owner.clone();
        let body = tokio::task::spawn_blocking(move || {
            prepare.uploads.plan(who, parts, Arc::clone(&prepare.sources), text)
        })
        .await
        .map_err(|error| Error::failed(error.to_string()))??;
        let outgoing = Outgoing {
            method,
            url,
            headers,
            secrets,
            body,
        };
        let silent = || Error::timeout("the server said nothing for too long");
        let mut response = send_http(
            &inner,
            &owner,
            outgoing,
            SendPolicy {
                connect,
                idle,
                proxy: request.proxy,
                no_redirect: request.no_redirect,
                public_only: request.public_only,
            },
        )
        .await?;
        send(head(&response))?;
        let encoding = response.headers().get(header::CONTENT_ENCODING);
        let mut unpack = Unpack::new(request.receive, encoding.map(|value| value.as_bytes()));
        let mut cutter = Cutter::new(request.receive);
        let mut bytes = 0;
        let mut cut = |data: &[u8]| {
            bytes += data.len() as u64;
            cutter.push(data)?.into_iter().try_for_each(&mut send)
        };
        while let Some(data) = timeout(idle, response.chunk())
            .await
            .map_err(|_| silent())?
            .map_err(failure)?
        {
            unpack.push(&data, &mut cut)?;
        }
        unpack.finish(&mut cut)?;
        if let Some(chunk) = cutter.finish() {
            send(chunk)?;
        }
        send(Chunk::end(bytes))
    };

    match total {
        0 => work.await,
        limit => timeout(Duration::from_millis(limit.into()), work)
            .await
            .unwrap_or_else(|_| Err(Error::timeout("the request took too long"))),
    }
}

fn head(response: &reqwest::Response) -> Chunk {
    let text = |name: header::HeaderName| {
        response
            .headers()
            .get(name)
            .map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned())
    };
    Chunk::head(response.status().as_u16(), response.url().to_string(), response
            .headers()
            .iter()
            .map(|(name, value)| {
                (
                    name.to_string(),
                    String::from_utf8_lossy(value.as_bytes()).into_owned(),
                )
            })
            .collect(), response.status() == reqwest::StatusCode::NOT_MODIFIED, Validators::new().with_etag(text(header::ETAG)).with_last_modified(text(header::LAST_MODIFIED)))
}

fn failure(error: reqwest::Error) -> Error {
    let error = error.without_url();
    let mut message = error.to_string();
    let mut source = std::error::Error::source(&error);
    while let Some(cause) = source {
        if cause.is::<redirects::NonPublic>() {
            return Error::protected(cause.to_string());
        }
        message = format!("{message}: {cause}");
        source = cause.source();
    }
    let kind = kind(error.is_connect(), error.is_timeout(), error.is_builder());
    kind(message)
}

pub(crate) fn kind(connect: bool, timeout: bool, builder: bool) -> fn(String) -> Error {
    if connect {
        Error::unreachable
    } else if timeout {
        Error::timeout
    } else if builder {
        Error::invalid
    } else {
        Error::failed
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
