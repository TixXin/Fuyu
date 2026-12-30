#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::notification_access;
#[cfg(windows)]
mod win;

mod cover;

pub use cover::Plugins;

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use app_system_base::{
    Error, Result,
    contract::Out,
    flow::{Flow, PerPlugin},
    main_thread::MainThread,
    path::from_slash,
    trace::{Touch, Tracer, record_file},
};
use fuyu_system_integration::notify::{Access, Post, Pressed, Quiet};

trait Native: Send + Sync {
    fn prepare(&self) -> Result<()> {
        Ok(())
    }

    fn state(&self) -> Result<Quiet>;
    fn authorize(&self) -> Result<bool>;
    fn locked(&self) -> Option<bool>;
    fn words_when_locked(&self) -> bool;
    fn show(&self, tag: &str, post: &Post, passive: bool) -> Result<()>;
    fn close(&self, tag: &str) -> Result<()>;
    fn present(&self) -> Result<HashSet<String>>;
}

type Click = Arc<dyn Fn(&str, Option<usize>) + Send + Sync>;

const LOOK: Duration = Duration::from_millis(800);

struct Entry {
    tag: String,
    buttons: Vec<String>,
    installation: Option<String>,
    covered: Option<Post>,
}

type Key = (String, String);

#[derive(Default)]
struct Book {
    next: u64,
    entries: HashMap<Key, Entry>,
    pending: HashMap<Key, u64>,
    lifting: bool,
}

impl Book {
    fn is_full(&self, key: &Key) -> bool {
        let held = self.entries.keys().chain(self.pending.keys());
        held.filter(|other| other.0 == key.0).count() >= 64 && !self.entries.contains_key(key)
    }
}

struct Routes {
    book: Mutex<Book>,
    pressed: PerPlugin<Pressed>,
    native: Box<dyn Native>,
    plugins: Arc<dyn Plugins>,
    sending: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Routes {
    fn lock(&self) -> MutexGuard<'_, Book> {
        lock(&self.book)
    }

    fn clicked(&self, tag: &str, index: Option<usize>) {
        let found = self
            .lock()
            .entries
            .iter()
            .find(|(_, entry)| entry.tag == tag)
            .map(|(key, entry)| (key.clone(), entry.installation.clone()));
        let Some((key, installation)) = found else {
            return;
        };
        let current = self.plugins.installation(&key.0) == installation;
        if current && index.is_some() && self.native.locked() != Some(false) {
            return;
        }
        let mut book = self.lock();
        let Some(entry) = book.entries.get(&key).filter(|entry| entry.tag == tag) else {
            return;
        };
        if !current {
            book.entries.remove(&key);
            drop(book);
            let _ = self.native.close(tag);
            return;
        }
        let button = match index {
            Some(i) => match entry.buttons.get(i) {
                Some(id) => Some(id.clone()),
                None => return,
            },
            None => None,
        };
        book.entries.remove(&key);
        drop(book);
        self.pressed.send(&key.0, &Pressed { id: key.1, button });
    }

    fn uncover_later(self: &Arc<Self>) {
        if std::mem::replace(&mut self.lock().lifting, true) {
            return;
        }
        let weak = Arc::downgrade(self);
        let spawned = thread::Builder::new()
            .name("notify-uncover".into())
            .spawn(move || {
                loop {
                    thread::sleep(LOOK);
                    if !weak.upgrade().is_some_and(|routes| routes.look()) {
                        return;
                    }
                }
            });
        if spawned.is_err() {
            self.lock().lifting = false;
        }
    }

    fn look(&self) -> bool {
        let covered: Vec<(Key, String, Option<String>)> = {
            let mut book = self.lock();
            let covered: Vec<_> = book
                .entries
                .iter()
                .filter(|(_, entry)| entry.covered.is_some())
                .map(|(key, entry)| (key.clone(), entry.tag.clone(), entry.installation.clone()))
                .collect();
            if covered.is_empty() {
                book.lifting = false;
                return false;
            }
            covered
        };
        if self.native.locked() != Some(false) {
            return true;
        }
        for (key, tag, installation) in covered {
            if self.plugins.installation(&key.0) == installation {
                self.uncover(&key, &tag);
            } else {
                self.lock().entries.remove(&key);
                let _ = self.native.close(&tag);
            }
        }
        true
    }

    fn uncover(&self, key: &Key, tag: &str) {
        let _sending = lock(&self.sending);
        let post = {
            let mut book = self.lock();
            if book.pending.contains_key(key) {
                return;
            }
            let entry = book.entries.get_mut(key).filter(|entry| entry.tag == tag);
            entry.and_then(|entry| entry.covered.take())
        };
        let Some(mut post) = post else { return };
        post.silent = true;
        if self.native.show(tag, &post, true).is_err() && post.image.take().is_some() {
            let _ = self.native.show(tag, &post, true);
        }
    }
}

pub(super) struct Posting {
    routes: Arc<Routes>,
}

impl Posting {
    pub(super) fn system(main: MainThread, plugins: Arc<dyn Plugins>) -> Self {
        let routes = Arc::new_cyclic(|weak: &Weak<Routes>| {
            let weak = weak.clone();
            let click: Click = Arc::new(move |tag, button| {
                if let Some(routes) = weak.upgrade() {
                    routes.clicked(tag, button);
                }
            });
            #[cfg(windows)]
            let native = win::System::new(main, click);
            #[cfg(target_os = "macos")]
            let native = mac::System::new(main, click);
            Routes::new(Box::new(native), plugins)
        });
        Self { routes }
    }

    pub(super) fn watch(&self, owner: &str, out: Out<Pressed>) -> Flow {
        self.routes.pressed.listen(owner, out)
    }

    pub(super) fn state(&self) -> Result<Quiet> {
        self.routes.native.state()
    }

    pub(super) fn put(
        &self,
        owner: &str,
        post: Post,
        update: bool,
        by_user: bool,
        trace: &Tracer,
        cancelled: impl Fn() -> bool,
    ) -> Result<()> {
        if owner.is_empty() || !post.valid() {
            return Err(Error::invalid("invalid notification"));
        }
        if let Some(path) = &post.image {
            if !by_user || !from_slash(path).is_absolute() || path.contains('\0') {
                return Err(Error::invalid(
                    "a notification image needs a user action and a full path",
                ));
            }
            record_file(trace, owner, Touch::Read, path);
        }
        let key = (owner.to_owned(), post.id.clone());
        let installation = self.routes.plugins.installation(owner);
        if !update && self.routes.lock().is_full(&key) {
            self.make_room(owner);
        }
        let mut stale = Vec::new();
        let reserved = self.reserve(&key, update, &installation, &mut stale);
        for tag in stale {
            let _ = self.routes.native.close(&tag);
        }
        let (turn, tag) = reserved?;
        let native = &self.routes.native;
        let send = || {
            if cancelled() || self.routes.lock().pending.get(&key) != Some(&turn) {
                return Err(Error::gone("notification cancelled"));
            }
            native.prepare()?;
            let allowed = match native.state()?.access {
                Access::Allowed => true,
                Access::Undecided if !update && by_user && !cancelled() => native.authorize()?,
                Access::Unsupported => return Err(Error::unsupported("notifications unavailable")),
                _ => false,
            };
            if !allowed {
                return Err(Error::os_permission(
                    "notifications",
                    "cannot show a notification",
                ));
            }
            let shown = self.routes.covered(owner, &post);
            let _sending = lock(&self.routes.sending);
            if cancelled() || self.routes.lock().pending.get(&key) != Some(&turn) {
                return Err(Error::gone("notification cancelled"));
            }
            native.show(&tag, shown.as_ref().unwrap_or(&post), false)?;
            Ok(shown.is_some())
        };
        let sent = send();
        let mut book = self.routes.lock();
        if book.pending.get(&key) != Some(&turn) {
            drop(book);
            if sent.is_ok() {
                native.close(&tag)?;
            }
            return Err(Error::gone("notification cancelled"));
        }
        book.pending.remove(&key);
        let covered = sent?;
        let entry = Entry {
            tag,
            buttons: post.buttons.iter().map(|b| b.id.clone()).collect(),
            installation,
            covered: covered.then_some(post),
        };
        book.entries.insert(key, entry);
        drop(book);
        if covered {
            self.routes.uncover_later();
        }
        Ok(())
    }

    fn make_room(&self, owner: &str) {
        let _sending = lock(&self.routes.sending);
        let Ok(present) = self.routes.native.present() else {
            return;
        };
        let mut book = self.routes.lock();
        let oldest = book
            .entries
            .iter()
            .filter(|(key, entry)| {
                key.0 == owner && !book.pending.contains_key(*key) && !present.contains(&entry.tag)
            })
            .map(|(key, entry)| (&entry.tag, key))
            .min()
            .map(|(_, key)| key.clone());
        let gone = oldest.and_then(|key| book.entries.remove(&key));
        drop(book);
        if let Some(entry) = gone {
            let _ = self.routes.native.close(&entry.tag);
        }
    }

    fn reserve(
        &self,
        key: &Key,
        update: bool,
        installation: &Option<String>,
        stale: &mut Vec<String>,
    ) -> Result<(u64, String)> {
        let mut book = self.routes.lock();
        let replaced = book
            .entries
            .extract_if(|other, entry| other.0 == key.0 && entry.installation != *installation);
        stale.extend(replaced.map(|(_, entry)| entry.tag));
        if book.pending.contains_key(key) {
            return Err(Error::busy("notification pending"));
        }
        if update && !book.entries.contains_key(key) {
            return Err(Error::not_found("notification is gone"));
        }
        if book.is_full(key) {
            return Err(Error::busy("too many notifications"));
        }
        if book.next == 0 {
            book.next = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos() as u64;
        }
        book.next = book.next.wrapping_add(1);
        let turn = book.next;
        let tag = book
            .entries
            .get(key)
            .map_or_else(|| format!("{turn:016x}"), |entry| entry.tag.clone());
        book.pending.insert(key.clone(), turn);
        Ok((turn, tag))
    }

    pub(super) fn close(&self, owner: &str, id: String) -> Result<bool> {
        let key = (owner.to_owned(), id);
        let mut book = self.routes.lock();
        let pending = book.pending.remove(&key).is_some();
        let Some(entry) = book.entries.remove(&key) else {
            return Ok(pending);
        };
        drop(book);
        let _sending = lock(&self.routes.sending);
        self.routes.native.close(&entry.tag)?;
        Ok(true)
    }

    pub(super) fn release(&self, owner: &str) {
        let mut book = self.routes.lock();
        book.pending.retain(|key, _| key.0 != owner);
        let tags: Vec<_> = book
            .entries
            .extract_if(|key, _| key.0 == owner)
            .map(|(_, entry)| entry.tag)
            .collect();
        drop(book);
        let _sending = lock(&self.routes.sending);
        for tag in tags {
            let _ = self.routes.native.close(&tag);
        }
    }
}

#[cfg(test)]
mod tests;
