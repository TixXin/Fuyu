mod secretbox;

use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure};
use fuyu_system_base::Bytes;

use super::{
    Hmac, Input, MAX_DATA, MAX_RANDOM,
    Agree, Boxed, Check, Crypto, Erase, FORGED, Keep, Load, LoadSecret, Open, PUBLIC_LENGTH, Pair,
    Opened, Passphrase, REPLAYED, Seal, Sealed, Sign, Stage, Unwrap, Use, Wrap, XOpen, XSeal,
    frame_iv,
};

const TAG: usize = 16;

fn mix(parts: &[&[u8]]) -> [u8; 32] {
    let mut out = [0; 32];
    for (at, eight) in out.chunks_mut(8).enumerate() {
        let mut sum = 0xcbf2_9ce4_8422_2325_u64 ^ (at as u64 + 1);
        for part in parts {
            for byte in part.len().to_be_bytes().iter().chain(*part) {
                sum = (sum ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
                sum ^= sum >> 29;
            }
        }
        eight.copy_from_slice(&sum.to_be_bytes());
    }
    out
}

/// The public half the fake gives a private key. Nothing here protects
/// anything: it only behaves like the real thing in a test.
pub fn public_of(secret: &[u8]) -> Vec<u8> {
    [&[4][..], &mix(&[b"x", secret]), &mix(&[b"y", secret])].concat()
}

/// What two public keys agree on in the fake, whichever comes first.
pub fn shared(one: &[u8], other: &[u8]) -> Vec<u8> {
    let (low, high) = if one <= other {
        (one, other)
    } else {
        (other, one)
    };
    mix(&[b"dh", low, high]).to_vec()
}

/// The key number `at` the fake cuts from an agreement.
pub fn derive(material: &[u8], salt: &[u8], info: &str, at: u8) -> Vec<u8> {
    mix(&[material, salt, info.as_bytes(), &[at]]).to_vec()
}

fn tag(key: &[u8], iv: &[u8], bound: &str, plain: &[u8]) -> Vec<u8> {
    mix(&[key, iv, bound.as_bytes(), plain])[..TAG].to_vec()
}

/// Seals the way the fake does.
pub fn lock(key: &[u8], iv: &[u8], bound: &str, plain: &[u8]) -> Vec<u8> {
    let hidden: Vec<u8> = plain.iter().map(|byte| byte ^ 0x5a).collect();
    [hidden, tag(key, iv, bound, plain)].concat()
}

/// Opens what [`lock`] sealed.
pub fn unlock(key: &[u8], iv: &[u8], bound: &str, data: &[u8]) -> Option<Vec<u8>> {
    let (hidden, told) = data.split_at(data.len().checked_sub(TAG)?);
    let plain: Vec<u8> = hidden.iter().map(|byte| byte ^ 0x5a).collect();
    (tag(key, iv, bound, &plain) == told).then_some(plain)
}

enum Key {
    Private {
        secret: Vec<u8>,
        fresh: bool,
    },
    Once {
        key: Vec<u8>,
        sealed: bool,
        opened: bool,
    },
    Send {
        key: Vec<u8>,
        prefix: u32,
        next: u64,
    },
    Receive {
        key: Vec<u8>,
        prefix: u32,
        last: Option<u64>,
    },
}

/// What the fake holds, for a test to look at and to break.
#[derive(Default)]
pub struct Fakes {
    keys: BTreeMap<u64, Key>,
    last: u64,
    random: u64,
    /// 测试用的文件内容。
    pub files: BTreeMap<String, Vec<u8>>,
    /// 测试用的大块数据。
    pub blobs: BTreeMap<u64, Vec<u8>>,
    held: Vec<u64>,
    boxes: BTreeMap<u64, (bool, Vec<u8>)>,
    jobs: BTreeMap<u64, Vec<u8>>,
    /// The private keys kept, by name.
    pub kept: BTreeMap<String, Vec<u8>>,
    /// Makes loading fail, as a locked credential store does.
    pub unreadable: bool,
    /// Makes loading fail, as when the user tells the system not to allow it.
    pub refused: bool,
    /// Makes loading answer `damaged`.
    pub damaged: bool,
    /// Makes keeping fail.
    pub refuses_to_keep: bool,
}

/// A crypto service for plugin tests. It keeps the numbers, the order and the
/// refusals of the real one, but protects nothing.
#[derive(Default)]
pub struct FakeCrypto {
    all: Mutex<Fakes>,
}

fn gone() -> Failure {
    Failure::new("gone", "no such key")
}

fn other_kind() -> Failure {
    Failure::new(Failure::BAD_PARAMS, "that key is not for this")
}

fn forged() -> Failure {
    Failure::new(FORGED, "not sealed with this key")
}

impl Fakes {
    fn add(&mut self, key: Key) -> u64 {
        self.last += 1;
        self.keys.insert(self.last, key);
        self.last
    }

    fn pair(&mut self, secret: Vec<u8>, fresh: bool) -> Pair {
        let public = Bytes(public_of(&secret));
        Pair {
            key: self.add(Key::Private { secret, fresh }),
            public,
        }
    }

    fn secret(&self, key: u64) -> Result<Vec<u8>, Failure> {
        match self.keys.get(&key) {
            Some(Key::Private { secret, .. }) => Ok(secret.clone()),
            Some(_) => Err(other_kind()),
            None => Err(gone()),
        }
    }

    fn agree(&mut self, agree: &Agree) -> Result<Vec<u64>, Failure> {
        let mut material = Vec::new();
        for with in &agree.with {
            if with.peer.0.len() != PUBLIC_LENGTH {
                return Err(Failure::new(Failure::BAD_PARAMS, "not a public key"));
            }
            material.extend(shared(&public_of(&self.secret(with.key)?), &with.peer.0));
        }
        let made = agree.keys.iter().enumerate().map(|(at, how)| {
            let key = derive(&material, &agree.salt.0, &agree.info, at as u8);
            match how {
                Use::Once => Key::Once {
                    key,
                    sealed: false,
                    opened: false,
                },
                Use::Send { prefix } => Key::Send {
                    key,
                    prefix: *prefix,
                    next: 0,
                },
                Use::Receive { prefix } => Key::Receive {
                    key,
                    prefix: *prefix,
                    last: None,
                },
            }
        });
        let made: Vec<Key> = made.collect();
        let count = self.keys.len();
        self.keys.retain(|number, key| {
            !(matches!(key, Key::Private { fresh: true, .. })
                && agree.with.iter().any(|with| with.key == *number))
        });
        let numbered = agree.keys.iter().any(|how| *how != Use::Once);
        if numbered && self.keys.len() == count {
            return Err(Failure::new(
                Failure::BAD_PARAMS,
                "that needs a key that was just made",
            ));
        }
        Ok(made.into_iter().map(|key| self.add(key)).collect())
    }

    fn seal(&mut self, seal: &Seal) -> Result<Sealed, Failure> {
        let salt = self.last;
        let (key, seq, iv, bound) = match self.keys.get_mut(&seal.key) {
            Some(Key::Once { key, sealed, .. }) if !*sealed => {
                *sealed = true;
                let iv = mix(&[b"iv", &salt.to_be_bytes()])[..12].to_vec();
                (key, 0, iv, seal.bound.whole(None))
            }
            Some(Key::Send { key, prefix, next }) => {
                let seq = *next;
                *next += 1;
                (
                    key,
                    seq,
                    frame_iv(*prefix, seq).to_vec(),
                    seal.bound.whole(Some(seq)),
                )
            }
            Some(Key::Private { .. } | Key::Receive { .. }) => return Err(other_kind()),
            _ => return Err(gone()),
        };
        let data = lock(key, &iv, &bound, &seal.data.0);
        Ok(Sealed {
            seq,
            iv: Bytes(iv),
            data: Bytes(data),
        })
    }

    fn open(&mut self, open: &Open) -> Result<Bytes, Failure> {
        match self.keys.get_mut(&open.key) {
            Some(Key::Once { key, opened, .. }) if !*opened => {
                let bound = open.bound.whole(None);
                let plain = unlock(key, &open.iv.0, &bound, &open.data.0).ok_or_else(forged)?;
                *opened = true;
                Ok(Bytes(plain))
            }
            Some(Key::Receive { key, prefix, last }) => {
                if last.is_some_and(|last| open.seq <= last) {
                    return Err(Failure::new(REPLAYED, "an old number"));
                }
                if open.iv.0 != frame_iv(*prefix, open.seq) {
                    return Err(forged());
                }
                let bound = open.bound.whole(Some(open.seq));
                let plain = unlock(key, &open.iv.0, &bound, &open.data.0).ok_or_else(forged)?;
                *last = Some(open.seq);
                Ok(Bytes(plain))
            }
            Some(Key::Private { .. } | Key::Send { .. }) => Err(other_kind()),
            _ => Err(gone()),
        }
    }
}

impl FakeCrypto {
    /// What it holds.
    pub fn all(&self) -> MutexGuard<'_, Fakes> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How many keys are in memory.
    pub fn count(&self) -> usize {
        let all = self.all();
        all.keys.len() + all.boxes.len()
    }

    /// Ends the run of the plugin, as the host does when it crashes or is
    /// replaced: only the keys it holds stay.
    pub fn end_run(&self) {
        let mut all = self.all();
        let held = std::mem::take(&mut all.held);
        all.keys.retain(|key, _| held.contains(key));
        all.held = held;
    }

    /// Turns the plugin off: every key in memory goes.
    pub fn turn_off(&self) {
        let mut all = self.all();
        all.keys.clear();
        all.held.clear();
    }
}

fn ready<T: Send + 'static>(done: Result<T, Failure>) -> BoxFuture<'static, Result<T, Failure>> {
    Box::pin(std::future::ready(done))
}

impl Fakes {
    fn digest(&self, source: Input, key: Option<u64>) -> Result<Bytes, Failure> {
        let data = match source {
            Input::Bytes(bytes) if bytes.0.len() <= MAX_DATA => bytes.0,
            Input::Bytes(_) => return Err(Failure::new("bad-params", "input too large")),
            Input::Blob(id) => self.blobs.get(&id).cloned().ok_or_else(|| Failure::new("not-found", "blob"))?,
            Input::Path(path) => self.files.get(&path).cloned().ok_or_else(|| Failure::new("not-found", "file"))?,
        };
        let answer = match key {
            Some(id) => match self.boxes.get(&id) {
                Some((false, secret)) => mix(&[b"hmac", secret, &data]),
                Some(_) => return Err(other_kind()),
                None => return Err(gone()),
            },
            None => mix(&[b"hash", &data]),
        };
        Ok(Bytes(answer.to_vec()))
    }
}

impl Crypto for FakeCrypto {
    fn hash(&self, _: Caller, input: Input) -> BoxFuture<'_, Result<Bytes, Failure>> {
        ready(self.all().digest(input, None))
    }

    fn hmac(&self, _: Caller, ask: Hmac) -> BoxFuture<'_, Result<Bytes, Failure>> {
        ready(self.all().digest(ask.data, Some(ask.key)))
    }

    fn random(&self, _: Caller, count: u32) -> BoxFuture<'_, Result<Bytes, Failure>> {
        if !(1..=MAX_RANDOM).contains(&count) {
            return ready(Err(Failure::new("bad-params", "invalid length")));
        }
        let mut all = self.all();
        let mut bytes = vec![0; count as usize];
        for chunk in bytes.chunks_mut(32) {
            all.random += 1;
            let next = mix(&[b"random", &all.random.to_be_bytes()]);
            chunk.copy_from_slice(&next[..chunk.len()]);
        }
        ready(Ok(Bytes(bytes)))
    }

    fn load(&self, _: Caller, load: Load) -> BoxFuture<'_, Result<Option<Pair>, Failure>> {
        let mut all = self.all();
        if all.unreadable {
            return ready(Err(Failure::new("failed", "the store does not answer")));
        }
        if all.refused {
            return ready(Err(Failure::new("os-permission", "the user said no")));
        }
        if all.damaged {
            return ready(Err(Failure::new("damaged", "not a key")));
        }
        let mut kept = all.kept.get(&load.name).cloned();
        if kept.is_none() && load.create {
            let made = mix(&[b"secret of", load.name.as_bytes()]).to_vec();
            all.kept.insert(load.name, made.clone());
            kept = Some(made);
        }
        ready(Ok(kept.map(|secret| all.pair(secret, false))))
    }

    fn make(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Pair, Failure>> {
        let mut all = self.all();
        let secret = mix(&[b"made", &all.last.to_be_bytes()]).to_vec();
        ready(Ok(all.pair(secret, true)))
    }

    fn keep(&self, _: Caller, keep: Keep) -> BoxFuture<'_, Result<(), Failure>> {
        let mut all = self.all();
        if all.refuses_to_keep {
            return ready(Err(Failure::new("failed", "the store is full")));
        }
        if let Some((false, key)) = all.boxes.get(&keep.key).cloned() {
            all.kept.insert(keep.name, key);
            return ready(Ok(()));
        }
        if let Some(Key::Private { fresh, .. }) = all.keys.get_mut(&keep.key) {
            *fresh = false;
        }
        let secret = all.secret(keep.key);
        ready(secret.map(|secret| drop(all.kept.insert(keep.name, secret))))
    }

    fn erase(&self, _: Caller, erase: Erase) -> BoxFuture<'_, Result<(), Failure>> {
        self.all().kept.remove(&erase.name);
        ready(Ok(()))
    }

    fn agree(&self, _: Caller, agree: Agree) -> BoxFuture<'_, Result<Vec<u64>, Failure>> {
        ready(self.all().agree(&agree))
    }

    fn seal(&self, _: Caller, seal: Seal) -> BoxFuture<'_, Result<Sealed, Failure>> {
        ready(self.all().seal(&seal))
    }

    fn open(&self, _: Caller, open: Open) -> BoxFuture<'_, Result<Bytes, Failure>> {
        ready(self.all().open(&open))
    }

    fn sign(&self, _: Caller, sign: Sign) -> BoxFuture<'_, Result<Bytes, Failure>> {
        let secret = self.all().secret(sign.key);
        let half = |of: &[u8], secret: &[u8]| mix(&[of, &public_of(secret), &sign.data.0]);
        ready(secret.map(|secret| Bytes([half(b"r", &secret), half(b"s", &secret)].concat())))
    }

    fn derive_passphrase(&self, _: Caller, asked: Passphrase) -> BoxFuture<'_, Result<u64, Failure>> {
        let key = mix(&[asked.passphrase.as_bytes(), &asked.salt.0]).to_vec();
        ready(Ok(self.all().boxed(true, key)))
    }

    fn make_secret(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<u64, Failure>> {
        let mut all = self.all();
        let key = mix(&[b"secret", &all.last.to_be_bytes()]).to_vec();
        ready(Ok(all.boxed(false, key)))
    }

    fn xchacha20_seal(&self, _: Caller, seal: XSeal) -> BoxFuture<'_, Result<Boxed, Failure>> {
        ready(self.all().xseal(&seal))
    }

    fn xchacha20_open(&self, _: Caller, open: XOpen) -> BoxFuture<'_, Result<Opened, Failure>> {
        ready(self.all().xopen(&open))
    }

    fn stage(&self, _: Caller, stage: Stage) -> BoxFuture<'_, Result<u64, Failure>> {
        ready(Ok(self.all().stage(stage)))
    }

    fn fetch(&self, _: Caller, job: u64) -> BoxFuture<'_, Result<Bytes, Failure>> {
        ready(self.all().fetch(job))
    }

    fn wrap_secret(&self, _: Caller, wrap: Wrap) -> BoxFuture<'_, Result<Boxed, Failure>> {
        ready(self.all().wrap(&wrap))
    }

    fn unwrap_secret(&self, _: Caller, unwrap: Unwrap) -> BoxFuture<'_, Result<u64, Failure>> {
        ready(self.all().unwrap(&unwrap))
    }

    fn load_secret(&self, _: Caller, load: LoadSecret) -> BoxFuture<'_, Result<Option<u64>, Failure>> {
        let mut all = self.all();
        if all.unreadable {
            return ready(Err(Failure::new("failed", "the store does not answer")));
        }
        let kept = all.kept.get(&load.name).cloned();
        ready(Ok(kept.map(|key| all.boxed(false, key))))
    }

    fn export_recovery(&self, _: Caller, key: u64) -> BoxFuture<'_, Result<String, Failure>> {
        ready(self.all().export(key))
    }

    fn import_recovery(&self, _: Caller, text: String) -> BoxFuture<'_, Result<u64, Failure>> {
        ready(self.all().import(&text))
    }

    fn check_value(&self, _: Caller, check: Check) -> BoxFuture<'_, Result<Bytes, Failure>> {
        ready(self.all().check(&check))
    }

    fn hold(&self, _: Caller, keys: Vec<u64>) -> BoxFuture<'_, Result<(), Failure>> {
        self.all().held = keys;
        ready(Ok(()))
    }

    fn forget(&self, _: Caller, keys: Vec<u64>) -> BoxFuture<'_, Result<(), Failure>> {
        let mut all = self.all();
        all.keys.retain(|key, _| !keys.contains(key));
        all.boxes.retain(|key, _| !keys.contains(key));
        ready(Ok(()))
    }
}
