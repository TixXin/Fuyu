use std::{
    collections::HashSet,
    sync::{
        Arc, Mutex, PoisonError, TryLockError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use app_system_base::{Result, contract::Out, flow::Latest, subscription::Subscription};
use fuyu_system_integration::notify::{Access, MAX_TEXT, Notice, Notices, Rule, Sender};

use super::{known::Known, watchers::Watchers};

pub(super) const EVERY: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    pub id: u32,
    pub at_ms: i64,
}

pub trait Shown {
    fn key(&self) -> Option<Key>;
    fn sender(&self) -> Option<Sender>;
    fn texts(&self) -> Vec<String>;
}

pub trait Center: Send + Sync + 'static {
    fn access(&self) -> Result<Access>;
    fn ask(&self) -> Result<Access>;
    fn look(&self, see: &mut dyn FnMut(&dyn Shown)) -> Result<()>;
}

struct Watcher {
    from: Vec<Rule>,
    latest: Arc<Latest<Notices>>,
    told: AtomicBool,
}

impl Watcher {
    fn wants(&self, sender: &Sender) -> bool {
        self.from.iter().any(|rule| rule.means(sender))
    }

    fn tell(&self, notices: Notices) {
        self.told.store(true, Ordering::Relaxed);
        self.latest.publish(notices);
    }
}

pub(super) struct Others {
    center: Arc<dyn Center>,
    watchers: Watchers<Watcher>,
    known: Mutex<Known>,
    failing: AtomicBool,
}

impl Others {
    pub fn new(center: Arc<dyn Center>, every: Duration) -> Arc<Self> {
        Arc::new(Self {
            center,
            watchers: Watchers::new(every),
            known: Mutex::default(),
            failing: AtomicBool::new(false),
        })
    }

    pub fn access(&self) -> Result<Access> {
        self.center.access()
    }

    pub fn ask(&self) -> Result<Access> {
        match self.center.access()? {
            Access::Undecided => self.center.ask(),
            decided => Ok(decided),
        }
    }

    pub fn senders(&self) -> Result<Vec<Sender>> {
        if self.watchers.is_empty() {
            let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
            let looked = self.read(&[], &mut known);
            known.forget_shown();
            looked?;
            return Ok(known.recent());
        }
        let known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(known.recent())
    }

    pub fn watch(self: &Arc<Self>, from: Vec<Rule>, out: Out<Notices>) -> Subscription {
        let watcher = Watcher {
            from,
            latest: Latest::new(out),
            told: AtomicBool::new(false),
        };
        let looking = Arc::clone(self);
        let id = self.watchers.join(watcher, move || looking.look());
        let left = Arc::clone(self);
        Subscription::new(move || {
            left.watchers.leave(id);
            left.tidy();
        })
    }

    pub fn look(&self) {
        let watchers = self.watchers.all();
        let found = {
            let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
            self.read(&watchers, &mut known)
        };
        self.tidy();
        let failed = found.is_err();
        match found {
            Ok(found) => {
                for (watcher, notices) in watchers.iter().zip(found) {
                    watcher.tell(notices);
                }
            }
            Err(error) => {
                if !self.failing.load(Ordering::Relaxed) {
                    eprintln!("failed to look at the notifications of others: {error:?}");
                }
                let untold = |watcher: &&Arc<Watcher>| !watcher.told.load(Ordering::Relaxed);
                for watcher in watchers.iter().filter(untold) {
                    watcher.tell(Notices::default());
                }
            }
        }
        self.failing.store(failed, Ordering::Relaxed);
    }

    fn read(&self, watchers: &[Arc<Watcher>], known: &mut Known) -> Result<Vec<Notices>> {
        let access = self.center.access()?;
        let nothing = Notices::new().with_access(access).with_notices(Vec::new());
        let mut found = vec![nothing; watchers.len()];
        if access != Access::Allowed {
            known.forget_shown();
            return Ok(found);
        }
        let mut there = HashSet::new();
        self.center.look(&mut |shown| {
            let Some(key) = shown.key() else {
                return;
            };
            there.insert(key);
            let Some(sender) = known.sender(key, || shown.sender()) else {
                return;
            };
            let wanted = |index: &usize| watchers[*index].wants(&sender);
            let wanting: Vec<usize> = (0..watchers.len()).filter(wanted).collect();
            if wanting.is_empty() {
                return;
            }
            let read = || shown.texts().into_iter().map(shortened).collect();
            let notice = Notice::new()
                .with_id(key.id)
                .with_sender(sender)
                .with_at_ms(key.at_ms)
                .with_texts(known.texts(key, read));
            for index in wanting {
                found[index].notices.push(notice.clone());
            }
        })?;
        known.keep(&there);
        for heard in &mut found {
            let notices = &mut heard.notices;
            notices.sort_by_key(|notice| (notice.at_ms, notice.id));
        }
        Ok(found)
    }

    fn tidy(&self) {
        if !self.watchers.is_empty() {
            return;
        }
        match self.known.try_lock() {
            Ok(mut known) => known.forget_shown(),
            Err(TryLockError::Poisoned(known)) => known.into_inner().forget_shown(),
            Err(TryLockError::WouldBlock) => {}
        }
    }

    #[cfg(test)]
    pub fn is_polling(&self) -> bool {
        self.watchers.is_polling()
    }

    #[cfg(test)]
    pub fn cached(&self) -> usize {
        let known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        known.shown()
    }
}

fn shortened(mut text: String) -> String {
    text.truncate(text.floor_char_boundary(MAX_TEXT));
    text
}
