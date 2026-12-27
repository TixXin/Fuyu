#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::notification_access;
#[cfg(windows)]
mod win;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    time::{SystemTime, UNIX_EPOCH},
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
    fn show(&self, tag: &str, post: &Post) -> Result<()>;
    fn close(&self, tag: &str) -> Result<()>;
}

type Click = Arc<dyn Fn(&str, Option<usize>) + Send + Sync>;

struct Entry {
    tag: String,
    buttons: Vec<String>,
}

type Key = (String, String);

#[derive(Default)]
struct Book {
    next: u64,
    entries: HashMap<Key, Entry>,
    pending: HashMap<Key, u64>,
}

#[derive(Default)]
struct Routes {
    book: Mutex<Book>,
    pressed: PerPlugin<Pressed>,
}

impl Routes {
    fn lock(&self) -> MutexGuard<'_, Book> {
        self.book.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn clicked(&self, tag: &str, index: Option<usize>) {
        let mut book = self.lock();
        let Some((key, entry)) = book.entries.iter().find(|(_, entry)| entry.tag == tag) else {
            return;
        };
        let button = match index {
            Some(i) => match entry.buttons.get(i) {
                Some(id) => Some(id.clone()),
                None => return,
            },
            None => None,
        };
        let key = key.clone();
        book.entries.remove(&key);
        drop(book);
        self.pressed.send(&key.0, &Pressed { id: key.1, button });
    }
}

pub(super) struct Posting {
    routes: Arc<Routes>,
    native: Arc<dyn Native>,
}

impl Posting {
    pub(super) fn system(main: MainThread) -> Self {
        let routes = Arc::new(Routes::default());
        let weak: Weak<Routes> = Arc::downgrade(&routes);
        let click: Click = Arc::new(move |tag, button| {
            if let Some(routes) = weak.upgrade() {
                routes.clicked(tag, button);
            }
        });
        #[cfg(windows)]
        let native = win::System::new(main, click);
        #[cfg(target_os = "macos")]
        let native = mac::System::new(main, click);
        Self {
            routes,
            native: Arc::new(native),
        }
    }

    pub(super) fn watch(&self, owner: &str, out: Out<Pressed>) -> Flow {
        self.routes.pressed.listen(owner, out)
    }

    pub(super) fn state(&self) -> Result<Quiet> {
        self.native.state()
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
        let (turn, tag) = {
            let mut book = self.routes.lock();
            if book.pending.contains_key(&key) {
                return Err(Error::busy("notification pending"));
            }
            if update && !book.entries.contains_key(&key) {
                return Err(Error::not_found("notification is gone"));
            }
            if book
                .entries
                .keys()
                .chain(book.pending.keys())
                .filter(|k| k.0 == owner)
                .count()
                >= 64
                && !book.entries.contains_key(&key)
            {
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
                .get(&key)
                .map_or_else(|| format!("{turn:016x}"), |entry| entry.tag.clone());
            book.pending.insert(key.clone(), turn);
            (turn, tag)
        };
        let send = || {
            if cancelled() || self.routes.lock().pending.get(&key) != Some(&turn) {
                return Err(Error::gone("notification cancelled"));
            }
            self.native.prepare()?;
            let allowed = match self.native.state()?.access {
                Access::Allowed => true,
                Access::Undecided if !update && by_user && !cancelled() => {
                    self.native.authorize()?
                }
                Access::Unsupported => return Err(Error::unsupported("notifications unavailable")),
                _ => false,
            };
            if !allowed {
                return Err(Error::os_permission(
                    "notifications",
                    "cannot show a notification",
                ));
            }
            if cancelled() || self.routes.lock().pending.get(&key) != Some(&turn) {
                return Err(Error::gone("notification cancelled"));
            }
            self.native.show(&tag, &post)
        };
        let sent = send();
        let mut book = self.routes.lock();
        if book.pending.get(&key) != Some(&turn) {
            drop(book);
            if sent.is_ok() {
                self.native.close(&tag)?;
            }
            return Err(Error::gone("notification cancelled"));
        }
        book.pending.remove(&key);
        sent?;
        let buttons = post.buttons.into_iter().map(|b| b.id).collect();
        book.entries.insert(key, Entry { tag, buttons });
        Ok(())
    }

    pub(super) fn close(&self, owner: &str, id: String) -> Result<bool> {
        let key = (owner.to_owned(), id);
        let mut book = self.routes.lock();
        let pending = book.pending.remove(&key).is_some();
        let Some(entry) = book.entries.remove(&key) else {
            return Ok(pending);
        };
        drop(book);
        self.native.close(&entry.tag)?;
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
        for tag in tags {
            let _ = self.native.close(&tag);
        }
    }
}

#[cfg(test)]
mod tests;
