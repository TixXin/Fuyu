mod author;
mod batch;
mod choose;
mod family;
mod fetch;
mod index;
mod kept;
mod keeping;
mod offer;
mod pictures;
mod place;
mod putting;
mod revoked;
mod runtime;
mod seal;
mod shelf;
pub(crate) mod sign;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak},
};

use app_kernel::Kernel;
use app_system_net::Net;
use semver::Version;
use tokio::sync::Notify;

pub use author::Moved;
pub use batch::{BatchItem, BatchMode, Outcome, Skipped};
pub use family::{Because, Better, Company, Mate, Progress};
pub use index::Hosts;
pub use kept::{Chosen, FOLDER};
pub use offer::{Offer, OfferError, OfferedShelf};
pub use pictures::Picture;
pub use place::Place;
pub(crate) use place::MIRRORS;
pub use putting::Agreed;
pub use putting::ticket::{OfferOutcome, OfferStop, OfferTicket, StopStatus};
pub use runtime::NodeCache;
pub use shelf::{Item, Shelf, State};
pub use sign::{Key, Trust};

use choose::{Choice, Host, choose};
use fetch::Fetcher;
use index::{Index, Listing};
use kept::{Kept, Known, Seen};
use revoked::{List, Revoked};
use seal::{Document, Unsealed, unseal};

const INDEX: &str = "index.v4.json";
const REVOKED: &str = "revoked.v4.json";
const SYSTEM: &str = if cfg!(windows) { "windows" } else { "macos" };

pub fn is_older(version: &str, than: &str) -> bool {
    match (Version::parse(version), Version::parse(than)) {
        (Ok(version), Ok(than)) => version.cmp_precedence(&than).is_lt(),
        _ => false,
    }
}

pub struct Setup<'a> {
    pub kernel: Arc<Kernel>,
    pub net: Net,
    pub data: &'a Path,
    pub place: Place,
    pub version: &'a str,
    pub now: fn() -> i64,
    pub locale: Box<dyn Fn() -> String + Send + Sync>,
    pub tell: Box<dyn Fn() + Send + Sync>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stuck {
    Offline(String),
    NotTrusted(String),
    Behind(String),
    Expired,
    Withdrawn(String),
    NothingNewer,
    Moved(Moved),
    Busy,
    Damaged(String),
    Refused(String),
    Disk(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    Waiting,
    Downloading { have: u64, all: u64 },
    Installing,
}

#[derive(Clone)]
struct Previous {
    on: bool,
    settings: Vec<(&'static str, bool)>,
}

#[derive(Default)]
struct Now {
    previous: BTreeMap<String, Previous>,
    index: Option<Arc<Index>>,
    revoked: Arc<Revoked>,
    known: BTreeMap<String, Known>,
    chosen: Chosen,
    doing: BTreeMap<String, Doing>,
    cancels: BTreeMap<String, Arc<putting::Stop>>,
    retrying: BTreeSet<String>,
    using_node: BTreeSet<String>,
    node_failures: BTreeMap<String, runtime::NodeFailure>,
    stuck: BTreeMap<String, Stuck>,
    bundles: BTreeMap<String, Progress>,
    trouble: Option<Stuck>,
    checking: Option<tokio::sync::watch::Sender<Option<Result<(), Stuck>>>>,
    is_checking: bool,
    checked: Option<i64>,
}

impl Now {
    fn needed(&self) -> u64 {
        self.index.as_ref().map_or(0, |index| index.revoked_serial)
    }
}

pub struct Market {
    kernel: Arc<Kernel>,
    node: Result<crate::node::NodeRuntime, crate::node::Failure>,
    node_running: OnceLock<Box<dyn Fn() -> bool + Send + Sync>>,
    fetcher: Fetcher,
    kept: Kept,
    place: Place,
    version: Version,
    clock: fn() -> i64,
    locale: Box<dyn Fn() -> String + Send + Sync>,
    tell: Box<dyn Fn() + Send + Sync>,
    now: Mutex<Now>,
    again: Notify,
    queue: tokio::sync::Mutex<()>,
    pictures: tokio::sync::Semaphore,
    me: Weak<Self>,
}

impl std::fmt::Display for Stuck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Offline(why) => write!(f, "it did not come: {why}"),
            Self::NotTrusted(why) => write!(f, "the market is not trusted: {why}"),
            Self::Behind(why) => write!(f, "the list of the market is behind: {why}"),
            Self::Expired => f.write_str("the list of the market is too old"),
            Self::Withdrawn(why) => write!(f, "it was withdrawn: {why}"),
            Self::NothingNewer => f.write_str("there is nothing newer"),
            Self::Moved(Moved::Repository) => f.write_str("it comes from another repository now"),
            Self::Moved(Moved::Signer) => f.write_str("somebody else signs it now"),
            Self::Busy => f.write_str("it is already being installed"),
            Self::Damaged(why) | Self::Refused(why) | Self::Disk(why) => f.write_str(why),
        }
    }
}

impl Market {
    pub fn open(setup: Setup<'_>) -> Result<Arc<Self>, String> {
        Self::open_at(setup, None)
    }

    pub fn for_trying(setup: Setup<'_>, node_table: &str) -> Result<Arc<Self>, String> {
        let address = setup.place.folder.clone();
        let local = address.strip_prefix("http://127.0.0.1:").and_then(|port| port.parse::<u16>().ok());
        if local.is_none() || setup.place.hosts != Hosts::AlsoThisMachine {
            return Err("a trial Node distribution requires a local market".into());
        }
        Self::open_at(setup, Some((node_table, &address)))
    }

    fn open_at(setup: Setup<'_>, local: Option<(&str, &str)>) -> Result<Arc<Self>, String> {
        if !setup.place.trust.is_sound() {
            return Err("the keys of the market cannot be used".into());
        }
        let version = Version::parse(setup.version).map_err(|error| error.to_string())?;
        let (kept, trouble) = Kept::open(setup.data);
        if let Some(trouble) = trouble {
            log::warn!("the market: {trouble}");
        }
        let market = Arc::new_cyclic(|me| Self {
            me: me.clone(),
            node: Self::nodes(me.clone(), setup.data, setup.net.clone(), local),
            node_running: OnceLock::new(),
            kernel: setup.kernel,
            fetcher: Fetcher::new(setup.net, &setup.place),
            place: setup.place,
            version,
            clock: setup.now,
            locale: setup.locale,
            tell: setup.tell,
            now: Mutex::new(Now {
                revoked: Arc::new(kept.revoked()),
                known: kept.known(),
                chosen: kept.chosen(),
                ..Now::default()
            }),
            again: Notify::new(),
            queue: tokio::sync::Mutex::new(()),
            pictures: tokio::sync::Semaphore::new(2),
            kept,
        });
        market.note_present();
        if let Some(index) = market.last_time() {
            let mut now = market.now();
            now.index = Some(Arc::new(index));
            now.checked = Some(market.kept.seen().at);
        }
        Ok(market)
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn last_time(&self) -> Option<Index> {
        let (text, signature) = self.kept.sealed(INDEX)?;
        let seen = self.kept.seen().serial;
        let read = unseal::<Index>(&text, &signature, &self.place.trust.index, seen, self.place.hosts);
        read.inspect_err(|why| log::warn!("the last list of the market is not used: {why}")).ok()
    }

    fn index(&self) -> Result<(Arc<Index>, Arc<Revoked>), Stuck> {
        let (index, revoked) = {
            let now = self.now();
            (now.index.clone(), Arc::clone(&now.revoked))
        };
        let time = (self.clock)();
        let index = index.filter(|index| index.head().is_fresh(time, Index::DAYS)).ok_or(Stuck::Expired)?;
        if !revoked.is_fresh(time) || revoked.is_behind(index.revoked_serial) {
            return Err(Stuck::Expired);
        }
        Ok((index, revoked))
    }

    pub fn allows(&self, id: &str, version: &str) -> Result<(), Stuck> {
        let (revoked, needed) = {
            let now = self.now();
            (Arc::clone(&now.revoked), now.needed())
        };
        if !revoked.is_fresh((self.clock)()) || revoked.is_behind(needed) {
            return Err(Stuck::Expired);
        }
        let stopped = revoked.stops(id, version);
        stopped.map_or(Ok(()), |entry| Err(Stuck::Withdrawn(entry.reason.get(&(self.locale)()).to_owned())))
    }

    fn installed(&self, id: &str) -> Option<app_kernel::Plugin> {
        self.kernel.plugins().into_iter().find(|plugin| *plugin.id == *id)
    }

    fn choice<'l>(&self, index: &Index, listing: &'l Listing, revoked: &Revoked, installed: Option<&app_kernel::Plugin>, beta: bool) -> Choice<'l> {
        let plugins = self.kernel.plugins();
        let provided = |contract: &str| {
            index.provides(contract)
                || plugins.iter().filter_map(|plugin| plugin.manifest.as_ref()).any(|manifest| manifest.provides.iter().any(|name| name == contract))
        };
        let host = Host {
            version: &self.version,
            system: SYSTEM,
            offers: &|contract| self.kernel.offers(contract) || provided(contract),
        };
        let version = installed.map(|plugin| Version::parse(&plugin.version).map(|v| (v, plugin.runtime))).transpose();
        let Ok(version) = version else {
            return Choice::default();
        };
        choose(listing, &host, revoked, version, beta, (self.clock)())
    }

    pub fn trusted(&self) -> &[Key] {
        &self.place.trust.index
    }

    pub fn chosen(&self) -> Chosen {
        self.now().chosen.clone()
    }

    pub fn choose(&self, change: impl FnOnce(&mut Chosen)) -> Result<(), String> {
        let chosen = {
            let mut now = self.now();
            let mut chosen = now.chosen.clone();
            change(&mut chosen);
            self.kept.choose(&chosen)?;
            now.chosen = chosen.clone();
            chosen
        };
        if chosen.by_itself {
            self.again.notify_one();
        }
        (self.tell)();
        Ok(())
    }
}

#[cfg(test)]
mod tests;
