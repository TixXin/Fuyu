use std::{
    collections::{BTreeMap, HashMap},
    time::Duration,
};

use fuyu_system_net::http_server::Request;
use tokio::sync::oneshot;

use super::{gate::Gate, listen::Listening, reply::Reply};

pub(super) struct Mounting {
    pub owner: String,
    pub gate: Gate,
    pub hold: Duration,
    pub fallback: Reply,
}

pub(super) struct Port {
    pub owner: Option<String>,
    pub open: Listening,
    pub mounts: BTreeMap<String, Mounting>,
}

impl Port {
    pub fn new(owner: Option<String>, open: Listening) -> Self {
        Self {
            owner,
            open,
            mounts: BTreeMap::new(),
        }
    }

    pub fn under(&self, path: &str) -> Option<(&str, &Mounting)> {
        let below = |mount: &str| {
            mount == "/"
                || path
                    .strip_prefix(mount)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        self.mounts
            .iter()
            .filter(|(mount, _)| below(mount))
            .max_by_key(|(mount, _)| mount.len())
            .map(|(mount, mounting)| (mount.as_str(), mounting))
    }
}

pub(super) struct Held {
    pub owner: String,
    pub port: u16,
    pub request: Request,
    pub blob: Option<u64>,
    pub fallback: Reply,
    pub answer: oneshot::Sender<Reply>,
}

#[derive(Default)]
pub(super) struct Ended {
    pub held: Vec<Held>,
    pub closed: Vec<Listening>,
}

#[derive(Default)]
pub(super) struct State {
    pub turns: HashMap<String, u64>,
    pub ports: HashMap<u16, Port>,
    pub shared: Option<u16>,
    pub held: BTreeMap<u64, Held>,
    pub last: u64,
}

impl State {
    pub fn mounts_of(&self, owner: &str) -> usize {
        let all = self.ports.values().flat_map(|port| port.mounts.values());
        all.filter(|one| one.owner == owner).count()
    }

    pub fn waiting_for(&self, owner: &str) -> usize {
        self.held.values().filter(|one| one.owner == owner).count()
    }

    pub fn end(&mut self, which: impl Fn(&Held) -> bool) -> Ended {
        let ids: Vec<u64> = self
            .held
            .iter()
            .filter(|(_, held)| which(held))
            .map(|(id, _)| *id)
            .collect();
        Ended {
            held: ids.iter().filter_map(|id| self.held.remove(id)).collect(),
            closed: Vec::new(),
        }
    }

    pub fn close_unused(&mut self) -> Option<Listening> {
        let port = self.shared?;
        if !self.ports.get(&port)?.mounts.is_empty() {
            return None;
        }
        self.shared = None;
        self.ports.remove(&port).map(|one| one.open)
    }
}
