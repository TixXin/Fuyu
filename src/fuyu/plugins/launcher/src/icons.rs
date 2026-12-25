use std::collections::{BTreeMap, BTreeSet};

use fuyu_plugin::api::service;
use fuyu_system_base::blob::Id;
use fuyu_system_image::image::{IconOf, Made};

pub const MOST: usize = 128;
pub const AT_ONCE: usize = 2;
pub const SIDE: u32 = 64;

service! {
    pub trait Pictures as PicturesV1 = "image/v1" {
        async fn icon_of(IconOf) -> Made;
    }
}

service! {
    pub trait Held as HeldV1 = "blob/v1" {
        async fn release(Id) -> bool;
    }
}

struct Got {
    blob: Option<u64>,
    used: u64,
}

#[derive(Default)]
pub struct Icons {
    have: BTreeMap<String, Got>,
    asked: BTreeSet<String>,
    shares: BTreeMap<String, bool>,
    looking: BTreeSet<String>,
    turn: u64,
    clock: u64,
}

impl Icons {
    pub fn of(&self, path: &str) -> Option<u64> {
        self.have.get(path)?.blob
    }

    pub fn has(&self, path: &str) -> bool {
        self.have.contains_key(path)
    }

    pub fn on_share(&self, path: &str) -> Option<bool> {
        self.shares.get(path).copied()
    }

    pub fn look_at(&mut self, path: &str) -> bool {
        self.looking.insert(path.to_owned())
    }

    pub fn looked(&mut self, turn: u64, paths: Vec<String>, shares: Vec<bool>) -> bool {
        if turn != self.turn {
            return false;
        }
        for path in &paths {
            self.looking.remove(path);
        }
        let learnt = !shares.is_empty();
        self.shares.extend(paths.into_iter().zip(shares));
        learnt
    }

    pub fn forget_shares(&mut self) {
        self.shares.clear();
    }

    pub fn turn(&self) -> u64 {
        self.turn
    }

    pub fn next(&mut self, seen: &[String]) -> Vec<String> {
        self.clock += 1;
        let mut next = Vec::new();
        for path in seen {
            if let Some(got) = self.have.get_mut(path) {
                got.used = self.clock;
            } else if self.asked.len() < AT_ONCE && self.asked.insert(path.clone()) {
                next.push(path.clone());
            }
        }
        next
    }

    pub fn keep(&mut self, turn: u64, path: String, blob: Option<u64>, seen: &[String]) -> Vec<u64> {
        if turn != self.turn {
            return blob.into_iter().collect();
        }
        self.asked.remove(&path);
        let old = self.have.insert(path, Got { blob, used: self.clock });
        let mut gone: Vec<u64> = old.and_then(|got| got.blob).into_iter().collect();
        while self.have.len() > MOST {
            let unseen = self.have.iter().filter(|(path, _)| !seen.contains(path));
            let Some(oldest) = unseen.min_by_key(|(_, got)| got.used).map(|(path, _)| path.clone()) else { break };
            gone.extend(self.have.remove(&oldest).and_then(|got| got.blob));
        }
        gone
    }

    pub fn clear(&mut self) -> Vec<u64> {
        self.turn += 1;
        self.asked.clear();
        self.looking.clear();
        self.shares.clear();
        std::mem::take(&mut self.have).into_values().filter_map(|got| got.blob).collect()
    }
}
