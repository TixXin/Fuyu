mod announce;
mod cards;
mod dns;
#[cfg(target_os = "macos")]
mod mac;
mod service;
#[cfg(windows)]
mod win;

pub use service::LanService;

use std::{
    collections::HashMap,
    net::Ipv4Addr,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use app_system_base::{Error, Result, flow::Latest, subscription::Subscription};
use fuyu_system_base::Failure;
use fuyu_system_net::lan::{Announce, Card, Here, MAX_ENTRIES, MAX_TXT};
use tokio::{
    sync::{Notify, watch},
    task::JoinHandle,
    time::timeout,
};

use crate::{Net, network::once_quiet};
use announce::{Announcer, Reach, open};
use dns::{Service, is_label, is_service};

const LOOK_AGAIN: Duration = Duration::from_secs(30);
const QUIET: Duration = Duration::from_secs(1);
const LETS_GO_WITHIN: Duration = Duration::from_secs(2);

type Reading = Arc<dyn Fn() -> Result<Vec<Card>> + Send + Sync>;

struct Announced {
    what: Announce,
    stop: watch::Sender<()>,
    task: JoinHandle<()>,
    #[cfg(test)]
    port: u16,
}

struct Inner {
    net: Net,
    reach: Reach,
    cards: Reading,
    announced: Mutex<HashMap<String, Announced>>,
}

#[derive(Clone)]
pub struct Lan {
    inner: Arc<Inner>,
}

fn read_cards() -> Result<Vec<Card>> {
    #[cfg(windows)]
    return win::cards();
    #[cfg(target_os = "macos")]
    return mac::cards();
    #[cfg(not(any(windows, target_os = "macos")))]
    return Ok(Vec::new());
}

fn host() -> String {
    #[cfg(windows)]
    return win::host();
    #[cfg(target_os = "macos")]
    return mac::host();
    #[cfg(not(any(windows, target_os = "macos")))]
    return String::new();
}

fn is_fine(announce: &Announce) -> bool {
    is_service(&announce.service)
        && is_label(&announce.name)
        && announce.port > 0
        && announce.txt.len() <= MAX_ENTRIES
        && announce.txt.iter().all(|text| text.len() <= MAX_TXT)
}

impl Lan {
    pub fn new(net: Net, host: Ipv4Addr) -> Self {
        let reach = if host.is_loopback() {
            Reach::ThisComputer
        } else {
            Reach::Network
        };
        Self::reading(net, reach, Arc::new(read_cards))
    }

    fn reading(net: Net, reach: Reach, cards: Reading) -> Self {
        let inner = Inner {
            net,
            reach,
            cards,
            announced: Mutex::default(),
        };
        Self {
            inner: Arc::new(inner),
        }
    }

    fn here(&self) -> Option<Here> {
        let cards = (self.inner.cards)().ok()?;
        Some(Here {
            host: host(),
            cards,
        })
    }

    fn follow(&self, changed: &Arc<Notify>) -> Option<Subscription> {
        let changed = Arc::clone(changed);
        let act = once_quiet(QUIET, Arc::new(move || changed.notify_one()));
        self.inner.net.system().watch(act).ok().flatten()
    }

    pub async fn watch(self, latest: Arc<Latest<Here>>) {
        let changed = Arc::new(Notify::new());
        let _following = self.follow(&changed);
        loop {
            let lan = self.clone();
            let here = tokio::task::spawn_blocking(move || lan.here()).await;
            latest.publish_with(|| here.ok().flatten());
            let _ = timeout(LOOK_AGAIN, changed.notified()).await;
        }
    }

    pub async fn announce(
        &self,
        owner: &str,
        announce: Announce,
    ) -> std::result::Result<(), Failure> {
        if owner.is_empty() || !is_fine(&announce) {
            return Err(Error::invalid("not something that can be announced").into());
        }
        let same = self
            .lock()
            .get(owner)
            .is_some_and(|now| now.what == announce);
        if same {
            return Ok(());
        }
        self.quiet(owner).await;
        let runtime = self.inner.net.runtime()?;
        let reach = self.inner.reach;
        let socket = runtime.spawn(async move { open(reach) }).await;
        let socket = socket.map_err(|error| Error::failed(error.to_string()))??;
        #[cfg(test)]
        let port = socket.local_addr().map_or(0, |address| address.port());
        if reach == Reach::Network {
            let group = format!("{}:{}", dns::GROUP, dns::PORT);
            self.inner.net.note(owner, group);
        }
        let changed = Arc::new(Notify::new());
        let following = self.follow(&changed);
        let read = Arc::clone(&self.inner.cards);
        let announcer = Announcer {
            socket,
            reach,
            service: Service {
                kind: announce.service.clone(),
                instance: announce.name.clone(),
                host: format!("{}.local", announce.name),
                port: announce.port,
                txt: announce.txt.clone(),
            },
            addresses: Arc::new(move || cards::told_on(&read().unwrap_or_default())),
            changed,
        };
        let (stop, stopped) = watch::channel(());
        let task = runtime.spawn(async move {
            let _following = following;
            announcer.run(stopped).await;
        });
        let announced = Announced {
            what: announce,
            stop,
            task,
            #[cfg(test)]
            port,
        };
        self.lock().insert(owner.to_owned(), announced);
        Ok(())
    }

    pub async fn quiet(&self, owner: &str) {
        let ended = self.lock().remove(owner);
        if let Some(Announced { stop, task, .. }) = ended {
            drop(stop);
            let _ = timeout(LETS_GO_WITHIN, task).await;
        }
    }

    pub fn release(&self, owner: &str) {
        let ended = self.lock().remove(owner);
        drop(ended);
    }

    pub fn is_announcing(&self, owner: &str) -> bool {
        self.lock().contains_key(owner)
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, Announced>> {
        self.inner
            .announced
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests;
