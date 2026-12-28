use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    net::IpAddr,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use app_system_base::{Error, Result, flow::PerPlugin};
use fuyu_system_net::links::{Dial, Happened, MAX_ACCEPTED, MAX_DIALS};
use tokio::{
    sync::{Notify, mpsc, watch},
    task::JoinHandle,
    time::Instant,
};

const WAITING: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Way {
    Accepted(IpAddr),
    Dialed(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bye {
    pub code: u16,
    pub reason: String,
}

impl Bye {
    pub fn new(code: u16, reason: &str) -> Self {
        Self {
            code,
            reason: reason.to_owned(),
        }
    }
}

pub type Until = Option<(Instant, String)>;

#[derive(Debug, Clone)]
pub enum Frame {
    Text(String),
    Binary(Vec<u8>),
}

struct Link {
    owner: String,
    way: Way,
    out: mpsc::Sender<Frame>,
    until: watch::Sender<Until>,
    kept: Arc<AtomicBool>,
    bye: Arc<Mutex<Bye>>,
}

pub struct Ends {
    pub id: u64,
    pub out: mpsc::Receiver<Frame>,
    pub until: watch::Receiver<Until>,
    pub kept: Arc<AtomicBool>,
    pub bye: Arc<Mutex<Bye>>,
}

pub struct Port {
    pub number: u16,
    pub task: JoinHandle<()>,
    pub stop: watch::Sender<()>,
}

pub struct Dialing {
    pub dial: Dial,
    pub stop: watch::Sender<()>,
}

#[derive(Default)]
struct State {
    next: u64,
    links: BTreeMap<u64, Link>,
    closed: HashMap<String, VecDeque<u64>>,
    ports: HashMap<String, Port>,
    dials: HashMap<(String, String), Dialing>,
}

#[derive(Default)]
pub struct Book {
    state: Mutex<State>,
    pub hearing: PerPlugin<Happened>,
    pub hears: Notify,
    delivering: Mutex<()>,
}

fn gone() -> Error {
    Error::gone("the link is closed")
}

impl Book {
    pub fn add(&self, owner: &str, way: Way, hold: Option<Duration>) -> Ends {
        let mut state = self.state();
        state.next += 1;
        let id = state.next;
        let (out, waiting) = mpsc::channel(WAITING);
        let until = hold.map(|hold| (Instant::now() + hold, "join timeout".to_owned()));
        let (until, held) = watch::channel(until);
        let kept = Arc::new(AtomicBool::new(false));
        let bye = Arc::new(Mutex::new(Bye::new(1001, "bridge stopped")));
        let link = Link {
            owner: owner.to_owned(),
            way,
            out,
            until,
            kept: Arc::clone(&kept),
            bye: Arc::clone(&bye),
        };
        state.links.insert(id, link);
        Ends {
            id,
            out: waiting,
            until: held,
            kept,
            bye,
        }
    }

    pub fn forget(&self, id: u64) -> bool {
        self.state().links.remove(&id).is_some()
    }

    pub fn finished(&self, id: u64) {
        let owner = {
            let mut state = self.state();
            let Some(link) = state.links.remove(&id) else { return };
            let waiting = state.closed.entry(link.owner.clone()).or_default();
            if waiting.len() >= MAX_ACCEPTED as usize + MAX_DIALS {
                waiting.pop_front();
            }
            waiting.push_back(id);
            link.owner
        };
        self.flush(&owner);
    }

    pub fn flush(&self, owner: &str) {
        let _alone = lock(&self.delivering);
        loop {
            let next = self.state().closed.get(owner).and_then(|ids| ids.front().copied());
            let Some(link) = next else { return };
            if !self.hearing.send(owner, &Happened::closed(link)) {
                return;
            }
            if let Some(ids) = self.state().closed.get_mut(owner)
                && ids.front() == Some(&link)
            {
                ids.pop_front();
            }
        }
    }

    pub fn is_open(&self, id: u64) -> bool {
        self.state().links.contains_key(&id)
    }

    pub fn accepted(&self, owner: &str) -> usize {
        let state = self.state();
        let mine = state.links.values().filter(|link| link.owner == owner);
        mine.filter(|link| matches!(link.way, Way::Accepted(_)))
            .count()
    }

    pub fn strangers(&self, owner: &str, from: IpAddr) -> usize {
        let state = self.state();
        let mine = state.links.values().filter(|link| link.owner == owner);
        mine.filter(|link| link.way == Way::Accepted(from) && !link.kept.load(Ordering::SeqCst))
            .count()
    }

    pub fn list(&self, owner: &str) -> Vec<u64> {
        let state = self.state();
        let mine = state.links.iter().filter(|(_, link)| link.owner == owner);
        mine.map(|(id, _)| *id).collect()
    }

    pub fn sender(&self, owner: &str, id: u64) -> Result<mpsc::Sender<Frame>> {
        let state = self.state();
        let link = state.links.get(&id).filter(|link| link.owner == owner);
        link.map(|link| link.out.clone()).ok_or_else(gone)
    }

    pub fn hold(&self, owner: &str, id: u64, until: Until) -> Result<()> {
        let state = self.state();
        let link = state.links.get(&id).filter(|link| link.owner == owner);
        let link = link.ok_or_else(gone)?;
        link.kept.store(until.is_none(), Ordering::SeqCst);
        link.until.send_replace(until);
        Ok(())
    }

    pub fn close(&self, owner: &str, id: u64, bye: Bye) {
        self.close_all(bye, |at, link| at == id && link.owner == owner);
    }

    fn close_all(&self, bye: Bye, which: impl Fn(u64, &Link) -> bool) {
        self.state().links.retain(|id, link| {
            let ends = which(*id, link);
            if ends {
                *lock(&link.bye) = bye.clone();
            }
            !ends
        });
    }

    pub fn port(&self, owner: &str) -> Option<u16> {
        self.state().ports.get(owner).map(|port| port.number)
    }

    pub fn open_port(&self, owner: &str, port: Port) {
        self.state().ports.insert(owner.to_owned(), port);
    }

    pub fn close_port(&self, owner: &str) -> Option<JoinHandle<()>> {
        let Port { task, stop, .. } = self.state().ports.remove(owner)?;
        drop(stop);
        self.close_all(Bye::new(1001, "bridge stopped"), |_, link| {
            link.owner == owner && matches!(link.way, Way::Accepted(_))
        });
        Some(task)
    }

    pub fn start_dialing(&self, owner: &str, most: usize, dialing: Dialing) -> Result<bool> {
        let key = (owner.to_owned(), dialing.dial.name.clone());
        {
            let mut state = self.state();
            if let Some(now) = state.dials.get(&key) {
                if now.dial == dialing.dial {
                    return Ok(false);
                }
            } else if state.dials.keys().filter(|(by, _)| by == owner).count() >= most {
                return Err(Error::busy(format!("a plugin can dial {most} names")));
            }
            state.dials.insert(key.clone(), dialing);
        }
        self.close_dialed(owner, &key.1);
        Ok(true)
    }

    pub fn stop_dialing(&self, owner: &str, name: &str) {
        let key = (owner.to_owned(), name.to_owned());
        let ended = self.state().dials.remove(&key);
        if let Some(Dialing { stop, .. }) = ended {
            drop(stop);
            self.close_dialed(owner, name);
        }
    }

    fn close_dialed(&self, owner: &str, name: &str) {
        self.close_all(Bye::new(1000, ""), |_, link| {
            link.owner == owner && matches!(&link.way, Way::Dialed(by) if by == name)
        });
    }

    pub fn release(&self, owner: &str) {
        let (ports, dials) = {
            let mut state = self.state();
            state.closed.remove(owner);
            state.links.retain(|_, link| link.owner != owner);
            let port = state.ports.remove(owner);
            let mine = state.dials.keys().filter(|(by, _)| by == owner);
            let mine: Vec<_> = mine.cloned().collect();
            let dials: Vec<_> = mine.iter().map(|key| state.dials.remove(key)).collect();
            (port, dials)
        };
        drop((ports, dials));
        self.hears.notify_waiters();
    }

    pub async fn tell(&self, owner: &str, happened: &Happened) {
        loop {
            let mut hears = std::pin::pin!(self.hears.notified());
            hears.as_mut().enable();
            if let Happened::Accepted { link, .. }
                | Happened::Dialed { link, .. }
                | Happened::Message { link, .. }
                | Happened::Binary { link, .. } = happened
                && !self.is_open(*link)
            {
                return;
            }
            if self.hearing.send(owner, happened) {
                return;
            }
            hears.await;
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }
}

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
