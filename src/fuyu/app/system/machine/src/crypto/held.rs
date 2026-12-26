use std::collections::HashMap;

use app_system_base::{Error, contract::Failure};
use aws_lc_rs::aead::LessSafeKey;
use fuyu_system_base::Bytes;
use fuyu_system_machine::crypto::{
    Agree, FORGED, LAST_SEQ, MAX_KEYS, Open, Pair, REPLAYED, Seal, Sealed, Use, frame_iv,
};
use zeroize::Zeroizing;

use super::{
    cipher::{self, Private},
    secretbox::Symmetric,
};

type Done<T> = std::result::Result<T, Failure>;

pub(super) enum Key {
    Wrapper(Symmetric),
    Secret(Symmetric),
    Private {
        key: Private,
        fresh: bool,
    },
    Once {
        key: LessSafeKey,
        sealed: bool,
        opened: bool,
    },
    Send {
        key: LessSafeKey,
        prefix: u32,
        next: u64,
    },
    Receive {
        key: LessSafeKey,
        prefix: u32,
        last: Option<u64>,
        peers: Vec<Vec<u8>>,
    },
}

impl Key {
    fn of(key: LessSafeKey, good_for: Use, peers: &[Vec<u8>]) -> Self {
        match good_for {
            Use::Once => Self::Once {
                key,
                sealed: false,
                opened: false,
            },
            Use::Send { prefix } => Self::Send {
                key,
                prefix,
                next: 0,
            },
            Use::Receive { prefix } => Self::Receive {
                key,
                prefix,
                last: None,
                peers: peers.to_vec(),
            },
        }
    }
}

#[derive(Default)]
struct Owner {
    keys: HashMap<u64, Key>,
    held: Vec<u64>,
    run: u64,
}

#[derive(Default)]
pub(super) struct Book {
    owners: HashMap<String, Owner>,
    last: u64,
}

fn gone() -> Failure {
    Error::gone("no such key").into()
}

fn other_kind() -> Failure {
    Error::invalid("that key is not for this").into()
}

fn forged() -> Failure {
    Failure::new(FORGED, "not sealed with this key")
}

impl Book {
    pub fn run(&mut self, plugin: &str) -> u64 {
        self.owners.entry(plugin.to_owned()).or_default().run
    }

    pub fn end_run(&mut self, plugin: &str) {
        if let Some(owner) = self.owners.get_mut(plugin) {
            owner.run += 1;
            let held = &owner.held;
            owner.keys.retain(|key, _| held.contains(key));
        }
    }

    pub fn release(&mut self, plugin: &str) {
        if let Some(owner) = self.owners.get_mut(plugin) {
            owner.run += 1;
            owner.keys.clear();
            owner.held.clear();
        }
    }

    pub fn count(&self, plugin: &str) -> usize {
        self.owners.get(plugin).map_or(0, |owner| owner.keys.len())
    }

    pub fn hold(&mut self, plugin: &str, mut keys: Vec<u64>) {
        let owner = self.owners.entry(plugin.to_owned()).or_default();
        keys.retain(|key| owner.keys.contains_key(key));
        keys.sort_unstable();
        keys.dedup();
        owner.held = keys;
    }

    pub fn forget(&mut self, plugin: &str, keys: &[u64]) {
        if let Some(owner) = self.owners.get_mut(plugin) {
            for key in keys {
                owner.keys.remove(key);
            }
            let left = &owner.keys;
            owner.held.retain(|key| left.contains_key(key));
        }
    }

    pub fn add(&mut self, plugin: &str, keys: Vec<Key>) -> Done<Vec<u64>> {
        let owner = self.owners.entry(plugin.to_owned()).or_default();
        if owner.keys.len() + keys.len() > MAX_KEYS {
            let error = Error::busy(format!("a plugin has at most {MAX_KEYS} keys at a time"));
            return Err(error.into());
        }
        let mut numbers = Vec::new();
        for key in keys {
            self.last += 1;
            owner.keys.insert(self.last, key);
            numbers.push(self.last);
        }
        Ok(numbers)
    }

    pub fn add_private(&mut self, plugin: &str, key: Private, fresh: bool) -> Done<Pair> {
        let public = Bytes(key.public().to_vec());
        let numbers = self.add(plugin, vec![Key::Private { key, fresh }])?;
        Ok(Pair {
            key: numbers[0],
            public,
        })
    }

    pub fn private(&self, plugin: &str, key: u64) -> Done<&Private> {
        match self
            .owners
            .get(plugin)
            .and_then(|owner| owner.keys.get(&key))
        {
            Some(Key::Private { key, .. }) => Ok(key),
            Some(_) => Err(other_kind()),
            None => Err(gone()),
        }
    }

    pub fn peers(&self, plugin: &str, key: u64) -> &[Vec<u8>] {
        match self
            .owners
            .get(plugin)
            .and_then(|owner| owner.keys.get(&key))
        {
            Some(Key::Receive { peers, .. }) => peers,
            _ => &[],
        }
    }

    pub fn stale(&mut self, plugin: &str, key: u64) -> Done<&Private> {
        match self.key(plugin, key)? {
            Key::Private { key, fresh } => {
                *fresh = false;
                Ok(key)
            }
            _ => Err(other_kind()),
        }
    }

    pub fn find(&self, plugin: &str, key: u64) -> Done<&Key> {
        let owner = self.owners.get(plugin).ok_or_else(gone)?;
        owner.keys.get(&key).ok_or_else(gone)
    }

    fn fresh_in(&self, plugin: &str, agree: &Agree) -> Vec<u64> {
        let keys = self.owners.get(plugin).map(|owner| &owner.keys);
        let is_fresh = |key: &u64| {
            keys.and_then(|keys| keys.get(key))
                .is_some_and(|key| matches!(key, Key::Private { fresh: true, .. }))
        };
        agree
            .with
            .iter()
            .map(|with| with.key)
            .filter(is_fresh)
            .collect()
    }

    fn key(&mut self, plugin: &str, key: u64) -> Done<&mut Key> {
        let owner = self.owners.get_mut(plugin).ok_or_else(gone)?;
        owner.keys.get_mut(&key).ok_or_else(gone)
    }

    pub fn agree(&mut self, plugin: &str, agree: &Agree) -> Done<Vec<u64>> {
        let mut material = Zeroizing::new(Vec::with_capacity(agree.with.len() * 32));
        for with in &agree.with {
            self.private(plugin, with.key)?
                .agree(&with.peer.0, &mut material)?;
        }
        let numbered = agree.keys.iter().any(|good_for| *good_for != Use::Once);
        let used_up = self.fresh_in(plugin, agree);
        if numbered && used_up.is_empty() {
            return Err(
                Error::invalid("numbered keys need a private key that was just made").into(),
            );
        }
        let fresh = agree.with.iter().filter(|with| used_up.contains(&with.key));
        let peers: Vec<Vec<u8>> = fresh.map(|with| with.peer.0.clone()).collect();
        let made = cipher::derive(
            &material,
            &agree.salt.0,
            agree.info.as_bytes(),
            agree.keys.len(),
        )?;
        let keys = made.into_iter().zip(&agree.keys);
        let keys = keys
            .map(|(key, good_for)| Key::of(key, *good_for, &peers))
            .collect();
        let numbers = self.add(plugin, keys)?;
        self.forget(plugin, &used_up);
        Ok(numbers)
    }

    pub fn seal(&mut self, plugin: &str, seal: Seal) -> Done<Sealed> {
        let (key, seq, iv, bound) = match self.key(plugin, seal.key)? {
            Key::Once { sealed: true, .. } => return Err(gone()),
            Key::Once { key, sealed, .. } => {
                let iv = cipher::random_iv()?;
                *sealed = true;
                (&*key, 0, iv, seal.bound.whole(None))
            }
            Key::Send { next, .. } if *next >= LAST_SEQ => return Err(gone()),
            Key::Send { key, prefix, next } => {
                let seq = *next;
                *next += 1;
                (
                    &*key,
                    seq,
                    frame_iv(*prefix, seq),
                    seal.bound.whole(Some(seq)),
                )
            }
            Key::Private { .. } | Key::Receive { .. } => return Err(other_kind()),
            Key::Wrapper(_) | Key::Secret(_) => return Err(other_kind()),
        };
        let data = cipher::seal(key, iv, &bound, seal.data.0)?;
        Ok(Sealed {
            seq,
            iv: Bytes(iv.to_vec()),
            data: Bytes(data),
        })
    }

    pub fn open(&mut self, plugin: &str, open: Open) -> Done<Bytes> {
        match self.key(plugin, open.key)? {
            Key::Once { opened: true, .. } => Err(gone()),
            Key::Once { key, opened, .. } => {
                let bound = open.bound.whole(None);
                let plain =
                    cipher::open(key, &open.iv.0, &bound, open.data.0).ok_or_else(forged)?;
                *opened = true;
                Ok(Bytes(plain))
            }
            Key::Receive {
                key, prefix, last, ..
            } => {
                if last.is_some_and(|last| open.seq <= last) {
                    return Err(Failure::new(REPLAYED, "an old number"));
                }
                if open.seq >= LAST_SEQ || open.iv.0 != frame_iv(*prefix, open.seq) {
                    return Err(forged());
                }
                let bound = open.bound.whole(Some(open.seq));
                let plain =
                    cipher::open(key, &open.iv.0, &bound, open.data.0).ok_or_else(forged)?;
                *last = Some(open.seq);
                Ok(Bytes(plain))
            }
            Key::Private { .. } | Key::Send { .. } | Key::Wrapper(_) | Key::Secret(_) => {
                Err(other_kind())
            }
        }
    }
}
