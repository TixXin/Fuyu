use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use app_system_base::{Error, Result, oneshot};
use fuyu_system_net::net::{Chunk, MAX_RUNNING, Request, Validators};
use reqwest::{Method, Url, header};
use tokio::{runtime::Runtime, task::AbortHandle, time::timeout};

use crate::{
    body::{Sources, assemble},
    proxy::{Os, Proxies, ProxySettings, SystemSource},
    receive::Cutter,
};

const CONNECT: Duration = Duration::from_secs(15);
const IDLE: Duration = Duration::from_secs(60);

struct Threads(Option<Runtime>);

impl Drop for Threads {
    fn drop(&mut self) {
        if let Some(runtime) = self.0.take() {
            runtime.shutdown_background();
        }
    }
}

type Clients = HashMap<(Duration, Option<String>), reqwest::Client>;

#[derive(Default)]
struct Running {
    tasks: HashMap<u64, (String, AbortHandle)>,
}

struct Inner {
    agent: String,
    sources: Arc<dyn Sources>,
    proxies: Arc<Proxies>,
    clients: Mutex<Clients>,
    running: Mutex<Running>,
    threads: Mutex<Option<Threads>>,
    next: AtomicU64,
}

#[derive(Clone)]
pub struct Net {
    inner: Arc<Inner>,
}

struct Ticket {
    inner: Arc<Inner>,
    id: u64,
    task: AbortHandle,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.task.abort();
        lock(&self.inner.running).tasks.remove(&self.id);
    }
}

impl Net {
    pub fn new(agent: &str, sources: Arc<dyn Sources>) -> Self {
        Self::with_system(agent, sources, Arc::new(Os::new(agent)))
    }

    pub fn with_system(
        agent: &str,
        sources: Arc<dyn Sources>,
        system: Arc<dyn SystemSource>,
    ) -> Self {
        let inner = Inner {
            agent: agent.to_owned(),
            sources,
            proxies: Arc::new(Proxies::new(system)),
            clients: Mutex::default(),
            running: Mutex::default(),
            threads: Mutex::default(),
            next: AtomicU64::new(1),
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
        self.inner.proxies.network_changed();
        lock(&self.inner.clients).clear();
    }

    pub fn running(&self) -> usize {
        lock(&self.inner.running).tasks.len()
    }

    pub fn release(&self, owner: &str) {
        for (held_by, task) in lock(&self.inner.running).tasks.values() {
            if held_by == owner {
                task.abort();
            }
        }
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
        request: Request,
        give: oneshot::Sender<Result<()>>,
        send: impl FnMut(Chunk) -> Result<()> + Send + 'static,
    ) -> Result<Ticket> {
        let url = Url::parse(&request.url)
            .map_err(|error| Error::invalid(format!("not an address: {error}")))?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(Error::invalid(
                "only http and https addresses can be requested",
            ));
        }
        let method = match request.method.as_str() {
            "" => Method::GET,
            name => Method::from_bytes(name.as_bytes())
                .map_err(|_| Error::invalid("not a request method"))?,
        };
        let handle = self.runtime()?;
        let mut running = lock(&self.inner.running);
        if running
            .tasks
            .values()
            .filter(|(held_by, _)| held_by == owner)
            .count()
            >= MAX_RUNNING
        {
            return Err(Error::busy(format!(
                "a plugin can have {MAX_RUNNING} requests running"
            )));
        }
        let id = self.inner.next.fetch_add(1, Ordering::SeqCst);
        let inner = Arc::clone(&self.inner);
        let who = owner.to_owned();
        let task = handle.spawn(async move {
            give.send(run(inner, who, url, method, request, send).await);
        });
        let task = task.abort_handle();
        running.tasks.insert(id, (owner.to_owned(), task.clone()));
        Ok(Ticket {
            inner: Arc::clone(&self.inner),
            id,
            task,
        })
    }

    fn runtime(&self) -> Result<tokio::runtime::Handle> {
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
    fn client(&self, connect: Duration, via: Option<String>) -> Result<reqwest::Client> {
        let key = (connect, via);
        let mut clients = lock(&self.clients);
        if let Some(client) = clients.get(&key) {
            return Ok(client.clone());
        }
        let proxies = Arc::clone(&self.proxies);
        let client = reqwest::Client::builder()
            .user_agent(&self.agent)
            .connect_timeout(connect)
            .proxy(reqwest::Proxy::custom(move |url| {
                proxies.choose(url.scheme(), url.host_str()?, url.port_or_known_default()?)
            }))
            .build()
            .map_err(failure)?;
        clients.insert(key, client.clone());
        Ok(client)
    }
}

async fn run(
    inner: Arc<Inner>,
    owner: String,
    url: Url,
    method: Method,
    request: Request,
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
        let prepare = Arc::clone(&inner);
        let parts = request.body;
        let target = url.clone();
        let (client, body) = tokio::task::spawn_blocking(move || {
            let via = target
                .host_str()
                .zip(target.port_or_known_default())
                .and_then(|(host, port)| prepare.proxies.choose(target.scheme(), host, port));
            let body = assemble(&owner, &parts, prepare.sources.as_ref())?;
            Ok::<_, Error>((prepare.client(connect, via)?, body))
        })
        .await
        .map_err(|error| Error::failed(error.to_string()))??;

        let mut builder = client.request(method, url);
        for (name, value) in &request.headers {
            builder = builder.header(name, value);
        }
        if let Some(etag) = &request.unless.etag {
            builder = builder.header(header::IF_NONE_MATCH, etag);
        }
        if let Some(date) = &request.unless.last_modified {
            builder = builder.header(header::IF_MODIFIED_SINCE, date);
        }
        if !body.is_empty() {
            builder = builder.body(body);
        }
        let silent = || Error::timeout("the server said nothing for too long");
        let mut response = timeout(idle, builder.send())
            .await
            .map_err(|_| silent())?
            .map_err(failure)?;
        send(head(&response))?;
        let mut cutter = Cutter::new(request.receive);
        let mut bytes = 0;
        while let Some(data) = timeout(idle, response.chunk())
            .await
            .map_err(|_| silent())?
            .map_err(failure)?
        {
            bytes += data.len() as u64;
            for chunk in cutter.push(&data)? {
                send(chunk)?;
            }
        }
        if let Some(chunk) = cutter.finish() {
            send(chunk)?;
        }
        send(Chunk::End { bytes })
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
    Chunk::Head {
        status: response.status().as_u16(),
        url: response.url().to_string(),
        headers: response
            .headers()
            .iter()
            .map(|(name, value)| {
                (
                    name.to_string(),
                    String::from_utf8_lossy(value.as_bytes()).into_owned(),
                )
            })
            .collect(),
        not_modified: response.status() == reqwest::StatusCode::NOT_MODIFIED,
        validators: Validators {
            etag: text(header::ETAG),
            last_modified: text(header::LAST_MODIFIED),
        },
    }
}

fn failure(error: reqwest::Error) -> Error {
    let error = error.without_url();
    let mut message = error.to_string();
    let mut source = std::error::Error::source(&error);
    while let Some(cause) = source {
        message = format!("{message}: {cause}");
        source = cause.source();
    }
    if error.is_timeout() {
        Error::timeout(message)
    } else if error.is_connect() {
        Error::unreachable(message)
    } else if error.is_builder() {
        Error::invalid(message)
    } else {
        Error::failed(message)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
