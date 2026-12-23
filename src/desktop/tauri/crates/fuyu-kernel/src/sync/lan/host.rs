use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Instant,
};

use super::{
    identity::Identity,
    pairing::{new_code, Refusal, Window},
    peers::{self, Peer, Saved},
    wire::{reason, Entry},
};
use crate::{sync::stored_file::LoadError, todos::recovery::set_aside};

pub trait Serve: Send + Sync {
    fn list(&self, dir: &str) -> Result<Vec<Entry>, String>;
    fn read(&self, path: &str) -> Result<Option<Vec<u8>>, String>;
    fn clip(&self, from: &Peer, item: serde_json::Value) -> Result<(), String>;
    fn paired(&self, _peer: &Peer) {}
    fn poke(&self) {}
}

pub struct Host {
    pub identity: Identity,
    pub device_id: String,
    pub name: String,
    pub serve: Arc<dyn Serve>,
    peers_dir: PathBuf,
    saved: Mutex<Saved>,
    problem: Mutex<Option<LoadError>>,
    pairing: Mutex<Option<Window>>,
    nearby: Mutex<BTreeMap<String, Nearby>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nearby {
    pub name: String,
    pub address: String,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Host {
    pub fn new(identity: Identity, device_id: String, name: String, peers_dir: PathBuf, serve: Arc<dyn Serve>) -> Arc<Self> {
        let (saved, problem) = match peers::load(&peers_dir) {
            Ok(saved) => (saved, None),
            Err(error) => (Saved::default(), Some(error)),
        };
        Arc::new(Self {
            identity,
            device_id,
            name: peers::clean_name(&name),
            serve,
            peers_dir,
            saved: Mutex::new(saved),
            problem: Mutex::new(problem),
            pairing: Mutex::new(None),
            nearby: Mutex::new(BTreeMap::new()),
        })
    }

    fn saved(&self) -> MutexGuard<'_, Saved> {
        let mut saved = locked(&self.saved);
        let mut problem = locked(&self.problem);
        if matches!(*problem, Some(LoadError::Unreadable(_))) {
            *problem = match peers::load(&self.peers_dir) {
                Ok(found) => {
                    *saved = found;
                    None
                }
                Err(error) => Some(error),
            };
        }
        saved
    }

    pub fn problem(&self) -> Option<LoadError> {
        drop(self.saved());
        locked(&self.problem).clone()
    }

    fn change(&self, edit: impl FnOnce(&mut Saved) -> bool) -> Result<bool, String> {
        let mut saved = self.saved();
        let mut problem = locked(&self.problem);
        if let Some(LoadError::Unreadable(error)) = &*problem {
            return Err(error.clone());
        }
        let mut next = saved.clone();
        if !edit(&mut next) {
            return Ok(false);
        }
        if problem.is_some() {
            set_aside(&self.peers_dir.join(peers::FILE_NAME))?;
            *problem = None;
        }
        peers::save(&self.peers_dir, &next)?;
        *saved = next;
        Ok(true)
    }

    pub fn peers(&self) -> Vec<Peer> {
        self.saved().peers.clone()
    }

    pub fn peer(&self, fingerprint: &str) -> Option<Peer> {
        self.saved().peers.iter().find(|peer| peer.fingerprint == fingerprint).cloned()
    }

    pub fn clip_push(&self) -> bool {
        self.saved().clip_push
    }

    pub fn set_clip_push(&self, on: bool) -> Result<(), String> {
        self.change(|saved| std::mem::replace(&mut saved.clip_push, on) != on).map(|_| ())
    }

    pub fn add_peer(&self, peer: Peer) -> Result<(), String> {
        locked(&self.nearby).remove(&peer.device_id);
        self.change(|saved| {
            peers::upsert(&mut saved.peers, peer);
            true
        })
        .map(|_| ())
    }

    pub fn remove_peer(&self, fingerprint: &str) -> Result<bool, String> {
        self.change(|saved| {
            let before = saved.peers.len();
            saved.peers.retain(|peer| peer.fingerprint != fingerprint);
            saved.peers.len() != before
        })
    }

    pub fn remember_device(&self, device_id: &str, name: &str, address: &str) -> bool {
        let fingerprint = self.saved().peers.iter().find(|peer| peer.device_id == device_id).map(|peer| peer.fingerprint.clone());
        let Some(fingerprint) = fingerprint else {
            locked(&self.nearby).insert(device_id.to_string(), Nearby { name: peers::clean_name(name), address: address.to_string() });
            return false;
        };
        let _ = self.change(|saved| peers::remember_address(&mut saved.peers, &fingerprint, address));
        true
    }

    pub fn forget_nearby(&self, device_id: &str) {
        locked(&self.nearby).remove(device_id);
    }

    pub fn nearby(&self) -> Vec<(String, Nearby)> {
        locked(&self.nearby).iter().map(|(id, found)| (id.clone(), found.clone())).collect()
    }

    pub fn open_pairing(&self, now: Instant) -> Result<(String, u64), String> {
        let window = Window::open(new_code()?, now);
        let shown = (window.code().to_string(), window.seconds_left(now));
        *locked(&self.pairing) = Some(window);
        Ok(shown)
    }

    pub fn close_pairing(&self) {
        *locked(&self.pairing) = None;
    }

    pub fn pairing(&self, now: Instant) -> Option<(String, u64)> {
        let mut slot = locked(&self.pairing);
        match slot.as_ref() {
            Some(window) if window.seconds_left(now) > 0 && !window.spent() => Some((window.code().to_string(), window.seconds_left(now))),
            Some(_) => {
                *slot = None;
                None
            }
            None => None,
        }
    }

    pub fn admit(&self, now: Instant) -> Result<String, &'static str> {
        match locked(&self.pairing).as_mut() {
            None => Err(reason::NOT_PAIRING),
            Some(window) => window.admit(now).map_err(|refusal| match refusal {
                Refusal::Expired => reason::EXPIRED,
                Refusal::TooManyTries => reason::TOO_MANY_TRIES,
            }),
        }
    }

    pub fn admits(&self, fingerprint: &str) -> bool {
        self.saved().peers.iter().any(|peer| peer.fingerprint == fingerprint) || locked(&self.pairing).is_some()
    }
}
