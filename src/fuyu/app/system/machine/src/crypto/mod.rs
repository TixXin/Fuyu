mod cipher;
mod digest;
mod held;
mod kept;
mod secretbox;
mod staged;
mod service;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use app_system_base::{Code, Error, Result, contract::Failure};
use fuyu_system_base::Bytes;
use fuyu_system_machine::crypto::{
    Agree, Bound, MAX_CONTEXT, MAX_DATA, MAX_PARTS, Open, Pair, Seal, Sealed, Sign,
};

pub use digest::{Piece, ReadPart};
pub use service::CryptoService;

use crate::{
    secrets::{Secrets, room_for_keys},
    turns::{Turn, Turns},
};

use self::{cipher::Private, held::Book};

type Done<T> = std::result::Result<T, Failure>;

pub trait Hears: Send + Sync {
    fn opened(&self, plugin: &str, key: u64, peers: &[Vec<u8>], plain: &[u8]);
    fn dropped(&self, plugin: &str, keys: &[u64]);
    fn stopped(&self, plugin: &str);
}

struct Inner {
    hears: Option<Arc<dyn Hears>>,
    book: Mutex<Book>,
    secrets: Secrets,
    stores: Turns,
    derive: Mutex<()>,
    jobs: Mutex<staged::Jobs>,
}

#[derive(Clone)]
pub struct Crypto {
    reader: Option<ReadPart>,
    inner: Arc<Inner>,
}

impl Crypto {
    pub fn new(secrets: Secrets) -> Self {
        Self::heard_by(secrets, None)
    }

    pub fn heard_by(secrets: Secrets, hears: Option<Arc<dyn Hears>>) -> Self {
        let inner = Inner {
            hears,
            book: Mutex::default(),
            secrets,
            stores: Turns::default(),
            derive: Mutex::new(()),
            jobs: Mutex::default(),
        };
        Self {
            reader: None,
            inner: Arc::new(inner),
        }
    }

    pub fn end_run(&self, plugin: &str) {
        {
            let mut book = self.book();
            book.end_run(plugin);
            self.tell(|hears| hears.stopped(plugin));
        }
        self.jobs().drop_of(plugin);
    }

    pub fn release(&self, plugin: &str) {
        {
            let mut book = self.book();
            book.release(plugin);
            self.tell(|hears| hears.stopped(plugin));
        }
        self.jobs().drop_of(plugin);
    }

    pub fn purge(&self, plugin: &str) -> Result<()> {
        self.release(plugin);
        let store = self.store(plugin);
        let _store = store.take();
        self.inner.secrets.purge(&room_for_keys(plugin))
    }

    pub fn count(&self, plugin: &str) -> usize {
        self.book().count(plugin)
    }

    pub(crate) fn run(&self, plugin: &str) -> u64 {
        self.book().run(plugin)
    }

    pub(crate) fn load(
        &self,
        plugin: &str,
        run: u64,
        name: &str,
        create: bool,
    ) -> Done<Option<Pair>> {
        let key = {
            let store = self.store(plugin);
            let _store = store.take();
            self.still(plugin, run)?;
            match self.read(plugin, run, name)? {
                Some(key) => key,
                None if create => {
                    self.still(plugin, run)?;
                    let key = Private::new()?;
                    self.write(plugin, name, &key)?;
                    key
                }
                None => return Ok(None),
            }
        };
        let mut book = self.book();
        if book.run(plugin) != run {
            return Err(stopped().into());
        }
        book.add_private(plugin, key, false).map(Some)
    }

    pub(crate) fn make(&self, plugin: &str) -> Done<Pair> {
        let key = Private::new()?;
        self.book().add_private(plugin, key, true)
    }

    pub(crate) fn keep(&self, plugin: &str, run: u64, key: u64, name: &str) -> Done<()> {
        let store = self.store(plugin);
        let _store = store.take();
        self.still(plugin, run)?;
        let secret = self.book().secret(plugin, key).ok().cloned();
        if let Some(secret) = secret {
            return self.keep_secret(plugin, &secret, name);
        }
        let text = kept::write(self.book().stale(plugin, key)?)?;
        Ok(self
            .inner
            .secrets
            .set(&room_for_keys(plugin), name, &text)?)
    }

    pub(crate) fn erase(&self, plugin: &str, run: u64, name: &str) -> Done<()> {
        let store = self.store(plugin);
        let _store = store.take();
        self.still(plugin, run)?;
        self.inner.secrets.remove(&room_for_keys(plugin), name)?;
        if self
            .text(plugin, name)?
            .is_some_and(|text| kept::read(&text).is_some())
        {
            self.still(plugin, run)?;
            self.inner.secrets.remove(plugin, name)?;
        }
        Ok(())
    }

    pub(crate) fn agree(&self, plugin: &str, agree: &Agree) -> Done<Vec<u64>> {
        let fits = |count: usize| (1..=MAX_PARTS).contains(&count);
        if !fits(agree.with.len()) || !fits(agree.keys.len()) {
            return Err(Error::invalid(format!("1 to {MAX_PARTS} agreements and keys")).into());
        }
        short(agree.salt.0.len().max(agree.info.len()))?;
        self.book().agree(plugin, agree)
    }

    pub(crate) fn seal(&self, plugin: &str, seal: Seal) -> Done<Sealed> {
        fits(&seal.data, &seal.bound)?;
        self.book().seal(plugin, seal)
    }

    pub(crate) fn open(&self, plugin: &str, open: Open) -> Done<Bytes> {
        fits(&open.data, &open.bound)?;
        let key = open.key;
        let mut book = self.book();
        let plain = book.open(plugin, open)?;
        self.tell(|hears| hears.opened(plugin, key, book.peers(plugin, key), &plain.0));
        Ok(plain)
    }

    pub(crate) fn sign(&self, plugin: &str, sign: &Sign) -> Done<Bytes> {
        fits(&sign.data, &Bound::default())?;
        let signed = self.book().private(plugin, sign.key)?.sign(&sign.data.0)?;
        Ok(Bytes(signed))
    }

    pub(crate) fn hold(&self, plugin: &str, keys: Vec<u64>) {
        self.book().hold(plugin, keys);
    }

    pub(crate) fn forget(&self, plugin: &str, keys: &[u64]) {
        let mut book = self.book();
        book.forget(plugin, keys);
        self.tell(|hears| hears.dropped(plugin, keys));
    }

    fn tell(&self, say: impl FnOnce(&dyn Hears)) {
        if let Some(hears) = &self.inner.hears {
            say(&**hears);
        }
    }

    fn still(&self, plugin: &str, run: u64) -> Result<()> {
        if self.book().run(plugin) == run {
            Ok(())
        } else {
            Err(stopped())
        }
    }

    fn read(&self, plugin: &str, run: u64, name: &str) -> Result<Option<Private>> {
        let damaged = || Error::damaged("what is kept under that name is not a key");
        if let Some(text) = self.text(&room_for_keys(plugin), name)? {
            return kept::read(&text).map(Some).ok_or_else(damaged);
        }
        let Some(text) = self.text(plugin, name)? else {
            return Ok(None);
        };
        let key = kept::read(&text).ok_or_else(damaged)?;
        self.still(plugin, run)?;
        self.write(plugin, name, &key)?;
        Ok(Some(key))
    }

    fn write(&self, plugin: &str, name: &str, key: &Private) -> Result<()> {
        let text = kept::write(key)?;
        self.inner.secrets.set(&room_for_keys(plugin), name, &text)
    }

    fn text(&self, owner: &str, name: &str) -> Result<Option<zeroize::Zeroizing<String>>> {
        match self.inner.secrets.get(owner, None, name) {
            Ok(text) => Ok(Some(zeroize::Zeroizing::new(text))),
            Err(error) if error.code == Code::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn book(&self) -> MutexGuard<'_, Book> {
        self.inner
            .book
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn store(&self, plugin: &str) -> Turn {
        self.inner.stores.of(plugin)
    }
}

pub fn holds_a_key(text: &str) -> bool {
    kept::holds_one(text)
}

pub fn is_key(text: &str) -> bool {
    kept::read(text).is_some()
}

fn stopped() -> Error {
    Error::gone("the plugin stopped meanwhile")
}

fn short(length: usize) -> Result<()> {
    if length > MAX_CONTEXT {
        return Err(Error::invalid(format!(
            "at most {MAX_CONTEXT} bytes of context"
        )));
    }
    Ok(())
}

fn fits(data: &Bytes, bound: &Bound) -> Result<()> {
    if data.0.len() > MAX_DATA {
        return Err(Error::invalid(format!("at most {MAX_DATA} bytes at once")));
    }
    short(bound.before.len().max(bound.after.len()))
}

#[cfg(test)]
mod tests;
