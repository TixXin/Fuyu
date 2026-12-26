use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_system_base::Bytes;
use mobile_bridge::services::Crypto;
use mobile_bridge::wanted::crypto::{Agree, Bound, DAMAGED, Keep, Load, Open, Pair, Seal, Sealed, Sign, Use};
use mobile_bridge::wire::{frame_iv, sha256_bytes};

const TAG: usize = 16;

pub fn public_of(secret: &[u8]) -> Vec<u8> {
    let first = sha256_bytes(&[b"x", secret]);
    let second = sha256_bytes(&[b"y", secret]);
    [&[4][..], &first, &second].concat()
}

pub fn shared(one: &[u8], other: &[u8]) -> Vec<u8> {
    let (low, high) = if one <= other { (one, other) } else { (other, one) };
    sha256_bytes(&[b"dh", low, high]).to_vec()
}

pub fn derive(material: &[u8], salt: &[u8], info: &str, at: u8) -> Vec<u8> {
    sha256_bytes(&[material, b"|", salt, b"|", info.as_bytes(), &[at]]).to_vec()
}

fn tag(key: &[u8], iv: &[u8], bound: &str, plain: &[u8]) -> Vec<u8> {
    sha256_bytes(&[key, b"|", iv, b"|", bound.as_bytes(), b"|", plain])[..TAG].to_vec()
}

pub fn lock(key: &[u8], iv: &[u8], bound: &str, plain: &[u8]) -> Vec<u8> {
    let hidden: Vec<u8> = plain.iter().map(|byte| byte ^ 0x5a).collect();
    [hidden, tag(key, iv, bound, plain)].concat()
}

pub fn unlock(key: &[u8], iv: &[u8], bound: &str, data: &[u8]) -> Option<Vec<u8>> {
    let (hidden, told) = data.split_at(data.len().checked_sub(TAG)?);
    let plain: Vec<u8> = hidden.iter().map(|byte| byte ^ 0x5a).collect();
    (tag(key, iv, bound, &plain) == told).then_some(plain)
}

enum Key {
    Private(Vec<u8>),
    Once(Vec<u8>),
    Send { key: Vec<u8>, prefix: u32, next: u64 },
    Receive { key: Vec<u8>, prefix: u32, last: Option<u64> },
}

#[derive(Default)]
pub struct Held {
    keys: BTreeMap<u64, Key>,
    pub kept: BTreeMap<String, Vec<u8>>,
    last: u64,
    pub unreadable: bool,
    pub damaged: bool,
    pub refuses_to_keep: bool,
}

#[derive(Default)]
pub struct FakeCrypto {
    held: Mutex<Held>,
}

fn gone() -> Failure {
    Failure::new("gone", "no such key")
}

impl Held {
    fn hold(&mut self, key: Key) -> u64 {
        self.last += 1;
        self.keys.insert(self.last, key);
        self.last
    }

    fn pair(&mut self, secret: Vec<u8>) -> Pair {
        let public = Bytes(public_of(&secret));
        Pair { key: self.hold(Key::Private(secret)), public }
    }

    fn secret(&self, key: u64) -> Result<Vec<u8>, Failure> {
        match self.keys.get(&key) {
            Some(Key::Private(secret)) => Ok(secret.clone()),
            _ => Err(gone()),
        }
    }

    fn agree(&mut self, agree: &Agree) -> Result<Vec<u64>, Failure> {
        let mut material = Vec::new();
        for with in &agree.with {
            material.extend(shared(&public_of(&self.secret(with.key)?), &with.peer.0));
        }
        let made = agree.keys.iter().enumerate().map(|(at, how)| {
            let key = derive(&material, &agree.salt.0, &agree.info, at as u8);
            match how {
                Use::Once => Key::Once(key),
                Use::Send { prefix } => Key::Send { key, prefix: *prefix, next: 0 },
                Use::Receive { prefix } => Key::Receive { key, prefix: *prefix, last: None },
            }
        });
        let made: Vec<Key> = made.collect();
        Ok(made.into_iter().map(|key| self.hold(key)).collect())
    }

    fn seal(&mut self, seal: &Seal) -> Result<Sealed, Failure> {
        let Bound { before, after } = &seal.bound;
        let salt = self.last;
        match self.keys.get_mut(&seal.key) {
            Some(Key::Once(key)) => {
                let iv = sha256_bytes(&[b"iv", &salt.to_be_bytes()])[..12].to_vec();
                let data = lock(key, &iv, &format!("{before}{after}"), &seal.data.0);
                Ok(Sealed { seq: 0, iv: Bytes(iv), data: Bytes(data) })
            }
            Some(Key::Send { key, prefix, next }) => {
                let seq = *next;
                *next += 1;
                let iv = frame_iv(*prefix, seq).to_vec();
                let data = lock(key, &iv, &format!("{before}{seq}{after}"), &seal.data.0);
                Ok(Sealed { seq, iv: Bytes(iv), data: Bytes(data) })
            }
            _ => Err(gone()),
        }
    }

    fn open(&mut self, open: &Open) -> Result<Bytes, Failure> {
        let Bound { before, after } = &open.bound;
        let forged = || Failure::new("forged", "not sealed with this key");
        match self.keys.get_mut(&open.key) {
            Some(Key::Once(key)) => unlock(key, &open.iv.0, &format!("{before}{after}"), &open.data.0).map(Bytes).ok_or_else(forged),
            Some(Key::Receive { key, prefix, last }) => {
                if last.is_some_and(|last| open.seq <= last) {
                    return Err(Failure::new("replayed", "an old number"));
                }
                if open.iv.0 != frame_iv(*prefix, open.seq) {
                    return Err(forged());
                }
                let plain = unlock(key, &open.iv.0, &format!("{before}{}{after}", open.seq), &open.data.0).ok_or_else(forged)?;
                *last = Some(open.seq);
                Ok(Bytes(plain))
            }
            _ => Err(gone()),
        }
    }
}

impl FakeCrypto {
    pub fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap()
    }

    pub fn count(&self) -> usize {
        self.held().keys.len()
    }
}

fn ready<T: Send + 'static>(done: Result<T, Failure>) -> BoxFuture<'static, Result<T, Failure>> {
    Box::pin(std::future::ready(done))
}

impl Crypto for FakeCrypto {
    fn load(&self, _caller: Caller, load: Load) -> BoxFuture<'_, Result<Option<Pair>, Failure>> {
        let mut held = self.held();
        if held.unreadable {
            return ready(Err(Failure::new("busy", "the store does not answer")));
        }
        if held.damaged {
            return ready(Err(Failure::new(DAMAGED, "not a key")));
        }
        let mut kept = held.kept.get(&load.name).cloned();
        if kept.is_none() && load.create {
            let made = sha256_bytes(&[b"secret of", load.name.as_bytes()]).to_vec();
            held.kept.insert(load.name, made.clone());
            kept = Some(made);
        }
        ready(Ok(kept.map(|secret| held.pair(secret))))
    }

    fn make(&self, _caller: Caller, _nothing: ()) -> BoxFuture<'_, Result<Pair, Failure>> {
        let mut held = self.held();
        let secret = sha256_bytes(&[b"made", &held.last.to_be_bytes()]).to_vec();
        ready(Ok(held.pair(secret)))
    }

    fn keep(&self, _caller: Caller, keep: Keep) -> BoxFuture<'_, Result<(), Failure>> {
        let mut held = self.held();
        if held.refuses_to_keep {
            return ready(Err(Failure::new("failed", "the store is full")));
        }
        ready(held.secret(keep.key).map(|secret| drop(held.kept.insert(keep.name, secret))))
    }

    fn agree(&self, _caller: Caller, agree: Agree) -> BoxFuture<'_, Result<Vec<u64>, Failure>> {
        ready(self.held().agree(&agree))
    }

    fn seal(&self, _caller: Caller, seal: Seal) -> BoxFuture<'_, Result<Sealed, Failure>> {
        ready(self.held().seal(&seal))
    }

    fn open(&self, _caller: Caller, open: Open) -> BoxFuture<'_, Result<Bytes, Failure>> {
        ready(self.held().open(&open))
    }

    fn sign(&self, _caller: Caller, sign: Sign) -> BoxFuture<'_, Result<Bytes, Failure>> {
        ready(self.held().secret(sign.key).map(|secret| Bytes(sha256_bytes(&[&public_of(&secret), &sign.data.0]).to_vec())))
    }

    fn forget(&self, _caller: Caller, keys: Vec<u64>) -> BoxFuture<'_, Result<(), Failure>> {
        let mut held = self.held();
        for key in keys {
            held.keys.remove(&key);
        }
        ready(Ok(()))
    }
}
