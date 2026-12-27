use std::{
    collections::{BTreeMap, HashMap},
    mem,
    sync::{
        Arc, Mutex, PoisonError, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use app_kit::Lang;
use tokio::sync::watch;

use super::IslandError;

struct Item {
    number: u64,
    latest: Arc<AtomicU64>,
    title: [String; 2],
}

impl Item {
    fn current(&self) -> bool {
        self.latest.load(Ordering::Relaxed) <= self.number
    }

    fn name(&self, lang: Lang) -> &str {
        match lang {
            Lang::Zh => &self.title[0],
            Lang::En => &self.title[1],
        }
    }
}

enum Reason {
    Conflict,
    Invalid,
    Unavailable,
    WriteFailed,
    DiskFull,
    Other,
    Pending,
}

impl Reason {
    fn text(&self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Self::Conflict, Lang::Zh) => "改动有冲突，请核对当前值",
            (Self::Conflict, Lang::En) => "Conflicting changes. Check the current value.",
            (Self::Invalid, Lang::Zh) => "设置值无效，已保留原值",
            (Self::Invalid, Lang::En) => "Invalid setting. The original value was kept.",
            (Self::Unavailable, Lang::Zh) => "无法单独保存此项",
            (Self::Unavailable, Lang::En) => "Saving this setting separately is unavailable.",
            (Self::WriteFailed, Lang::Zh) => "写入失败，已保留原值",
            (Self::WriteFailed, Lang::En) => "Write failed. The original value was kept.",
            (Self::DiskFull, Lang::Zh) => "磁盘空间不足",
            (Self::DiskFull, Lang::En) => "disk full",
            (Self::Other, Lang::Zh) => "保存失败，请核对当前值",
            (Self::Other, Lang::En) => "Could not save this change. Check the current value.",
            (Self::Pending, Lang::Zh) => "前一笔尚未完成，本次未提交",
            (Self::Pending, Lang::En) => "Not submitted because an earlier change is still pending.",
        }
    }
}

pub(crate) struct Failure {
    first: Item,
    reason: Reason,
    blocked: Mutex<Vec<Item>>,
    read: AtomicBool,
}

impl Failure {
    pub(crate) fn new(
        number: u64,
        latest: Arc<AtomicU64>,
        title: [String; 2],
        error: Option<IslandError>,
    ) -> Self {
        let reason = match error {
            Some(IslandError::Conflict) => Reason::Conflict,
            Some(IslandError::Invalid) => Reason::Invalid,
            Some(IslandError::Unavailable) => Reason::Unavailable,
            Some(IslandError::Other(why)) if why.eq_ignore_ascii_case("disk full") => Reason::DiskFull,
            Some(IslandError::Other(_)) => Reason::Other,
            Some(IslandError::WriteFailed) => Reason::WriteFailed,
            None => Reason::Pending,
        };
        Self {
            first: Item { number, latest, title },
            reason,
            blocked: Mutex::default(),
            read: AtomicBool::new(false),
        }
    }

    pub(crate) fn number(&self) -> u64 {
        self.first.number
    }

    pub(crate) fn block(&self, number: u64, latest: Arc<AtomicU64>, title: [String; 2]) {
        let mut blocked = self.blocked.lock().unwrap_or_else(PoisonError::into_inner);
        if blocked.iter().any(|item| Arc::ptr_eq(&item.latest, &latest) && item.number >= number) {
            return;
        }
        blocked.retain(|item| !Arc::ptr_eq(&item.latest, &latest));
        blocked.push(Item { number, latest, title });
    }

    pub(crate) fn current(&self) -> bool {
        self.first.current() || self.blocked.lock().unwrap_or_else(PoisonError::into_inner)
            .iter().any(Item::current)
    }

    pub(crate) fn message(&self, lang: Lang, only: bool) -> String {
        let blocked = self.blocked.lock().unwrap_or_else(PoisonError::into_inner);
        let same = |item: &Item| Arc::ptr_eq(&self.first.latest, &item.latest);
        let current = self.first.current();
        let repeated = blocked.iter().any(|item| same(item) && item.current());
        let mut messages = Vec::new();
        if current {
            let title = self.first.name(lang);
            let reason = self.reason.text(lang);
            if only && matches!(self.reason, Reason::DiskFull) && blocked.is_empty() {
                return reason.to_owned();
            }
            messages.push(match (lang, repeated) {
                (Lang::Zh, true) => format!("{title} · 前一次{reason}。后续修改未提交"),
                (Lang::En, true) => format!("{title} · {reason} Later changes were not submitted."),
                (_, false) => format!("{title} · {reason}"),
            });
        }
        for item in blocked.iter().filter(|item| (!current || !same(item)) && item.current()) {
            let name = item.name(lang);
            messages.push(match lang {
                Lang::Zh => format!("{name} · 前一笔未保存，本次未提交"),
                Lang::En => format!("{name} · Not submitted because an earlier change was not saved."),
            });
        }
        messages.join(" / ")
    }
}

#[derive(Default)]
struct State {
    number: u64,
    fields: HashMap<String, Weak<AtomicU64>>,
    pending: BTreeMap<u64, Arc<Failure>>,
}

#[derive(Clone)]
pub struct IslandFailures {
    state: Arc<Mutex<State>>,
    changed: watch::Sender<()>,
}

impl Default for IslandFailures {
    fn default() -> Self {
        Self { state: Arc::default(), changed: watch::channel(()).0 }
    }
}

impl IslandFailures {
    pub(crate) fn begin(&self, key: &str) -> (u64, Arc<AtomicU64>) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.number += 1;
        state.fields.retain(|_, field| field.strong_count() != 0);
        let field = state.fields.entry(key.into()).or_default();
        let latest = field.upgrade().unwrap_or_else(|| {
            let latest = Arc::new(AtomicU64::new(0));
            *field = Arc::downgrade(&latest);
            latest
        });
        (state.number, latest)
    }

    pub(crate) fn subscribe(&self) -> watch::Receiver<()> {
        self.changed.subscribe()
    }

    pub(crate) fn publish(&self, failures: impl IntoIterator<Item = Arc<Failure>>) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.pending.retain(|_, failure| failure.current());
        for failure in failures {
            if !failure.read.load(Ordering::Relaxed) && failure.current() {
                state.pending.insert(failure.number(), failure);
            }
        }
        drop(state);
        self.changed.send_replace(());
    }

    pub(crate) fn take(&self) -> BTreeMap<u64, Arc<Failure>> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let mut pending = mem::take(&mut state.pending);
        pending.retain(|_, failure| failure.current());
        for failure in pending.values() {
            failure.read.store(true, Ordering::Relaxed);
        }
        pending
    }
}
