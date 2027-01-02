#[cfg(target_os = "macos")]
mod mac;
mod rules;
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub(crate) use win::watch as watch_status;

pub use rules::{bare as bare_host, explicit, is_loopback_address, without_account};

use std::{
    collections::HashMap,
    io,
    net::{SocketAddr, ToSocketAddrs},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use app_system_base::subscription::Subscription;
use fuyu_system_net::net::ProxyChoice;

use crate::network::Changed;

const MAX_ANSWERS: usize = 512;
const ANSWER_TTL: Duration = Duration::from_secs(300);
const SCRIPT_FAILURE_TTL: Duration = Duration::from_secs(30);
const DISCOVER_FAILURE_TTL: Duration = Duration::from_secs(1800);

#[derive(Clone, Default, PartialEq, Eq)]
pub enum ProxySettings {
    #[default]
    System,
    Direct,
    Manual {
        url: String,
        bypass: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PacSource {
    Script(String),
    Discover,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OsProxy {
    pub server: Option<String>,
    pub bypass: Option<String>,
    pub script: Option<String>,
    pub auto_detect: bool,
}

pub trait SystemSource: Send + Sync {
    fn environment(&self, name: &str) -> Option<String>;
    fn detect(&self) -> OsProxy;
    fn evaluate(&self, source: &PacSource, url: &str) -> Option<String>;

    fn resolve(&self, host: &str) -> io::Result<Vec<SocketAddr>> {
        (host, 0).to_socket_addrs().map(Iterator::collect)
    }

    fn watch(&self, _changed: Changed) -> app_system_base::Result<Option<Subscription>> {
        Ok(None)
    }
}

pub struct Os {
    agent: String,
}

impl Os {
    pub fn new(agent: &str) -> Self {
        Self {
            agent: agent.to_owned(),
        }
    }
}

impl SystemSource for Os {
    fn environment(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    fn detect(&self) -> OsProxy {
        #[cfg(windows)]
        return win::detect();
        #[cfg(target_os = "macos")]
        return mac::detect();
        #[cfg(not(any(windows, target_os = "macos")))]
        return OsProxy::default();
    }

    fn evaluate(&self, source: &PacSource, url: &str) -> Option<String> {
        #[cfg(windows)]
        return win::evaluate(&self.agent, source, url);
        #[cfg(target_os = "macos")]
        {
            let _ = &self.agent;
            mac::evaluate(source, url)
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let _ = (&self.agent, source, url);
            None
        }
    }

    #[cfg(any(windows, target_os = "macos"))]
    fn watch(&self, changed: Changed) -> app_system_base::Result<Option<Subscription>> {
        #[cfg(windows)]
        return win::watch(changed).map(Some);
        #[cfg(target_os = "macos")]
        return mac::watch(changed).map(Some);
    }
}

#[derive(Default)]
struct Answers {
    routes: HashMap<(PacSource, String), (Instant, String)>,
    failures: HashMap<PacSource, Instant>,
    network: u64,
}

impl Answers {
    fn forget(&mut self) {
        self.routes.clear();
        self.failures.clear();
        self.network += 1;
    }

    fn prune(&mut self, now: Instant) {
        self.routes
            .retain(|_, (at, _)| now.duration_since(*at) < ANSWER_TTL);
        self.failures.retain(|source, at| {
            let ttl = match source {
                PacSource::Script(_) => SCRIPT_FAILURE_TTL,
                PacSource::Discover => DISCOVER_FAILURE_TTL,
            };
            now.duration_since(*at) < ttl
        });
        while self.routes.len() + self.failures.len() > MAX_ANSWERS {
            let route = self.routes.iter().min_by_key(|(_, (at, _))| *at);
            let failed = self.failures.iter().min_by_key(|(_, at)| **at);
            match (route, failed) {
                (Some((_, (at, _))), Some((source, since))) if since < at => {
                    self.failures.remove(&source.clone());
                }
                (Some((key, _)), _) => {
                    self.routes.remove(&key.clone());
                }
                (None, Some((source, _))) => {
                    self.failures.remove(&source.clone());
                }
                (None, None) => break,
            }
        }
    }

    fn find(&mut self, key: &(PacSource, String)) -> Option<Result<String, ()>> {
        self.prune(Instant::now());
        if let Some((_, answer)) = self.routes.get(key) {
            return Some(Ok(answer.clone()));
        }
        self.failures.contains_key(&key.0).then_some(Err(()))
    }
}

pub struct Proxies {
    system: Arc<dyn SystemSource>,
    settings: Mutex<ProxySettings>,
    answers: Mutex<Answers>,
}

impl Proxies {
    pub fn new(system: Arc<dyn SystemSource>) -> Self {
        Self {
            system,
            settings: Mutex::default(),
            answers: Mutex::default(),
        }
    }

    pub fn set(&self, settings: ProxySettings) {
        *lock(&self.settings) = settings;
        lock(&self.answers).forget();
    }

    pub fn through(
        &self,
        choice: &ProxyChoice,
        scheme: &str,
        host: &str,
        port: u16,
    ) -> Option<String> {
        match choice {
            ProxyChoice::User => self.choose(scheme, host, port),
            ProxyChoice::Direct => None,
            ProxyChoice::Url { url } => (!rules::is_loopback(host)).then(|| url.clone()),
        }
    }

    pub fn choose(&self, scheme: &str, host: &str, port: u16) -> Option<String> {
        if rules::is_loopback(host) {
            return None;
        }
        let settings = lock(&self.settings).clone();
        match settings {
            ProxySettings::Direct => None,
            ProxySettings::Manual { url, bypass } => {
                (!rules::bypasses(&rules::parse_bypass(&bypass), host))
                    .then(|| rules::normalize_for(&url, scheme))
                    .flatten()
            }
            ProxySettings::System => self.system_choice(scheme, host, port),
        }
    }

    fn system_choice(&self, scheme: &str, host: &str, port: u16) -> Option<String> {
        let value = |names: &[&str]| {
            names
                .iter()
                .filter_map(|name| self.system.environment(name))
                .find(|value| !value.trim().is_empty())
        };
        let env_names: &[&str] = match scheme {
            "http" | "ws" => &["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"],
            "https" | "wss" => &["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"],
            _ => &["ALL_PROXY", "all_proxy"],
        };
        if let Some(server) = value(env_names) {
            let skipped = value(&["NO_PROXY", "no_proxy"])
                .map(|raw| rules::parse_bypass(&raw))
                .unwrap_or_default();
            return (!rules::bypasses(&skipped, host))
                .then(|| rules::normalize_for(&server, scheme))
                .flatten();
        }
        let os = self.system.detect();
        let manual = || {
            let server = os.server.as_deref()?;
            let skipped = os
                .bypass
                .as_deref()
                .map(rules::parse_bypass)
                .unwrap_or_default();
            (!rules::bypasses(&skipped, host))
                .then(|| rules::normalize_for(server, scheme))
                .flatten()
        };
        let source = match &os.script {
            Some(script) => PacSource::Script(script.clone()),
            None if os.server.is_none() && os.auto_detect => PacSource::Discover,
            None => return manual(),
        };
        let pac_scheme = if scheme.eq_ignore_ascii_case("ws") {
            "http"
        } else if scheme.eq_ignore_ascii_case("wss") {
            "https"
        } else {
            scheme
        };
        let target = format!(
            "{pac_scheme}://{}:{port}/",
            if host.contains(':') && !host.starts_with('[') {
                format!("[{host}]")
            } else {
                host.to_owned()
            }
        );
        match self.answer(source, target) {
            Ok(answer) => rules::first_hop(&answer),
            Err(()) => manual(),
        }
    }

    fn answer(&self, source: PacSource, url: String) -> Result<String, ()> {
        let key = (source, url);
        let network = {
            let mut answers = lock(&self.answers);
            if let Some(known) = answers.find(&key) {
                return known;
            }
            answers.network
        };
        let answer = self.system.evaluate(&key.0, &key.1).ok_or(());
        let mut answers = lock(&self.answers);
        if answers.network == network {
            let now = Instant::now();
            if let Ok(answer) = &answer {
                answers.failures.remove(&key.0);
                answers.routes.insert(key, (now, answer.clone()));
            } else {
                answers.failures.insert(key.0, now);
            }
            answers.prune(now);
        }
        answer
    }

    pub fn system(&self) -> Arc<dyn SystemSource> {
        Arc::clone(&self.system)
    }

    pub fn network_changed(&self) {
        lock(&self.answers).forget();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
