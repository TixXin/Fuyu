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
    outcome: Outcome,
    read: AtomicBool,
}

enum Outcome {
    Failed(Reason),
    Blocked(Arc<AtomicU64>),
}

impl Item {
    fn current(&self) -> bool {
        self.latest.load(Ordering::Relaxed) <= self.number
            && match &self.outcome {
                Outcome::Failed(_) => true,
                Outcome::Blocked(newest) => newest.load(Ordering::Relaxed) == self.number,
            }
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
    number: u64,
    items: Mutex<Vec<Arc<Item>>>,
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
        let first = Item {
            number, latest, title,
            outcome: Outcome::Failed(reason),
            read: AtomicBool::new(false),
        };
        Self { number, items: Mutex::new(vec![Arc::new(first)]) }
    }

    pub(crate) fn number(&self) -> u64 {
        self.number
    }

    pub(crate) fn block(&self, number: u64, latest: Arc<AtomicU64>, title: [String; 2]) {
        self.block_edit(number, latest, title, Arc::default());
    }

    pub(crate) fn block_edit(
        &self, number: u64, latest: Arc<AtomicU64>, title: [String; 2], newest: Arc<AtomicU64>,
    ) {
        if newest.fetch_max(number, Ordering::Relaxed) >= number {
            return;
        }
        let mut items = self.items.lock().unwrap_or_else(PoisonError::into_inner);
        items.retain(|item| item.current());
        items.push(Arc::new(Item {
            number, latest, title,
            outcome: Outcome::Blocked(newest),
            read: AtomicBool::new(false),
        }));
    }

    fn group(
        failures: impl IntoIterator<Item = Arc<Failure>>,
        include: impl Fn(&Item) -> bool,
    ) -> BTreeMap<u64, Arc<Failure>> {
        let mut causes = HashMap::new();
        let mut groups = BTreeMap::new();
        let mut blocked = BTreeMap::new();
        for failure in failures {
            let items = failure.items.lock().unwrap_or_else(PoisonError::into_inner);
            for item in items.iter().filter(|item| item.current()) {
                match item.outcome {
                    Outcome::Failed(_) => {
                        causes.insert(Arc::as_ptr(&item.latest), item.clone());
                        if include(item) {
                            groups.insert(item.number, vec![item.clone()]);
                        }
                    }
                    Outcome::Blocked(_) => {
                        if include(item) {
                            blocked.insert(item.number, (failure.number, item.clone()));
                        }
                    }
                }
            }
        }
        for (parent, item) in blocked.into_values() {
            if let Some(cause) = causes.get(&Arc::as_ptr(&item.latest)) {
                groups.entry(cause.number).or_insert_with(|| vec![cause.clone()]).push(item);
            } else {
                groups.entry(parent).or_default().push(item);
            }
        }
        groups.into_iter().map(|(number, items)| {
            (number, Arc::new(Self { number, items: Mutex::new(items) }))
        }).collect()
    }

    pub(crate) fn extend(
        shown: &mut BTreeMap<u64, Arc<Failure>>,
        incoming: impl IntoIterator<Item = Arc<Failure>>,
    ) {
        *shown = Self::group(mem::take(shown).into_values().chain(incoming), |_| true);
    }

    pub(crate) fn current(&self) -> bool {
        self.items.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|item| item.current())
    }

    pub(crate) fn message(&self, lang: Lang, only: bool) -> String {
        let items = self.items.lock().unwrap_or_else(PoisonError::into_inner);
        let mut current = items.iter().filter(|item| item.current());
        let blocked = current.clone().filter(|item| matches!(item.outcome, Outcome::Blocked(_)));
        let first = current.find_map(|item| match &item.outcome {
            Outcome::Failed(reason) => Some((item, reason)),
            Outcome::Blocked(_) => None,
        });
        let same = |item: &Item| first.is_some_and(|(f, _)| Arc::ptr_eq(&f.latest, &item.latest));
        let mut messages = Vec::new();
        if let Some((first, reason)) = first {
            let title = first.name(lang);
            if only && matches!(reason, Reason::DiskFull) && blocked.clone().next().is_none() {
                return reason.text(lang).to_owned();
            }
            let reason = reason.text(lang);
            let repeated = blocked.clone().any(|item| same(item));
            messages.push(match (lang, repeated) {
                (Lang::Zh, true) => format!("{title} · 前一次{reason}。后续修改未提交"),
                (Lang::En, true) => format!("{title} · {reason} Later changes were not submitted."),
                (_, false) => format!("{title} · {reason}"),
            });
        }
        for item in blocked.filter(|item| !same(item)) {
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
struct Field {
    latest: Weak<AtomicU64>,
    blocked: Arc<AtomicU64>,
}

#[derive(Default)]
struct State {
    number: u64,
    fields: HashMap<String, Field>,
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
        let (number, latest, _) = self.begin_edit(key);
        (number, latest)
    }

    pub(crate) fn begin_edit(&self, key: &str) -> (u64, Arc<AtomicU64>, Arc<AtomicU64>) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.number += 1;
        let number = state.number;
        state.fields.retain(|_, field| field.latest.strong_count() != 0);
        let field = state.fields.entry(key.into()).or_default();
        let latest = field.latest.upgrade().unwrap_or_else(|| {
            let latest = Arc::new(AtomicU64::new(0));
            field.latest = Arc::downgrade(&latest);
            latest
        });
        (number, latest, field.blocked.clone())
    }

    pub(crate) fn subscribe(&self) -> watch::Receiver<()> {
        self.changed.subscribe()
    }

    pub(crate) fn publish(&self, failures: impl IntoIterator<Item = Arc<Failure>>) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let pending = mem::take(&mut state.pending);
        state.pending = Failure::group(pending.into_values().chain(failures), |item| {
            !item.read.load(Ordering::Relaxed)
        });
        drop(state);
        self.changed.send_replace(());
    }

    pub(crate) fn take(&self) -> BTreeMap<u64, Arc<Failure>> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        Failure::group(mem::take(&mut state.pending).into_values(), |item| {
            !item.read.swap(true, Ordering::Relaxed)
        })
    }
}
