use std::{
    io,
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{
    caught::words,
    lock,
    news::News,
    paper::{Loaded, Paper, Written},
    roster::Why,
    shared::Shared,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Debt {
    plugin: String,
    system: String,
    what: String,
    until_off: bool,
    #[serde(default)]
    due: bool,
    how: Value,
}

impl Debt {
    fn is(&self, plugin: &str, system: &str, what: &str) -> bool {
        self.plugin == plugin && self.system == system && self.what == what
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Set {
    #[serde(default)]
    debts: Vec<Debt>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl Written for Set {
    fn parse(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(bytes).ok()
    }
}

struct Inner {
    paper: Paper,
    set: Mutex<Set>,
    paying: Mutex<()>,
}

#[derive(Clone)]
pub struct Ledger(Arc<Inner>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Undo {
    Everything,
    UntilStopped,
}

impl Undo {
    pub fn after(why: Option<&Why>) -> Self {
        match why {
            Some(Why::User | Why::Revoked { .. }) => Self::Everything,
            _ => Self::UntilStopped,
        }
    }
}

impl Ledger {
    pub(crate) fn load(path: PathBuf) -> (Self, Loaded) {
        let (paper, set, loaded) = Paper::open(path);
        let inner = Inner {
            paper,
            set: Mutex::new(set),
            paying: Mutex::new(()),
        };
        (Self(Arc::new(inner)), loaded)
    }

    fn change(&self, change: impl FnOnce(&mut Set)) -> io::Result<()> {
        let mut set = lock(&self.0.set);
        let mut next = set.clone();
        change(&mut next);
        if next.debts != set.debts {
            self.0.paper.save(&serde_json::to_vec_pretty(&next)?)?;
            *set = next;
        }
        Ok(())
    }

    pub fn owed(&self, plugin: &str, system: &str, what: &str) -> Option<Value> {
        let set = lock(&self.0.set);
        let debt = set.debts.iter().find(|debt| debt.is(plugin, system, what));
        debt.map(|debt| debt.how.clone())
    }

    pub fn owe(
        &self,
        plugin: &str,
        system: &str,
        what: &str,
        until_off: bool,
        how: Value,
    ) -> io::Result<()> {
        self.change(|set| {
            set.debts.retain(|debt| !debt.is(plugin, system, what));
            set.debts.push(Debt {
                plugin: plugin.to_owned(),
                system: system.to_owned(),
                what: what.to_owned(),
                until_off,
                due: false,
                how,
            });
        })
    }

    pub fn settle(&self, plugin: &str, system: &str, what: &str) -> io::Result<()> {
        self.change(|set| set.debts.retain(|debt| !debt.is(plugin, system, what)))
    }

    pub(crate) fn call_in(&self, plugin: Option<&str>, undo: Undo) -> io::Result<bool> {
        let mut any = false;
        self.change(|set| {
            for debt in &mut set.debts {
                let theirs = plugin.is_none_or(|plugin| debt.plugin == plugin);
                debt.due |= theirs && (undo == Undo::Everything || !debt.until_off);
                any |= theirs && debt.due;
            }
        })?;
        Ok(any)
    }

    fn due(&self) -> Vec<Debt> {
        let set = lock(&self.0.set);
        let due = set.debts.iter().rev().filter(|debt| debt.due);
        due.cloned().collect()
    }

    fn is_due(&self, debt: &Debt) -> bool {
        lock(&self.0.set).debts.contains(debt)
    }
}

impl Shared {
    fn pay(&self) {
        let _one_at_a_time = lock(&self.ledger.0.paying);
        for debt in self.ledger.due() {
            if !self.ledger.is_due(&debt) {
                continue;
            }
            let undoes = lock(&self.systems).undoes(&debt.system);
            let done = match undoes {
                Some(undoes) => catch_unwind(AssertUnwindSafe(|| {
                    undoes(&debt.plugin, &debt.what, &debt.how)
                }))
                .unwrap_or_else(|panic| Err(words(&*panic))),
                None => Err(format!("nothing here can undo {}", debt.system)),
            };
            let settled = done.and_then(|()| {
                let settled = self.ledger.settle(&debt.plugin, &debt.system, &debt.what);
                settled.map_err(|error| error.to_string())
            });
            let plugin: Arc<str> = debt.plugin.as_str().into();
            match settled {
                Ok(()) => self.tell(News::Log {
                    plugin,
                    line: format!("what it changed was put back: {}", debt.what),
                }),
                Err(error) => self.trouble(
                    Some(&plugin),
                    format!("what it changed is still there: {}: {error}", debt.what),
                ),
            }
        }
    }

    fn call_in(&self, plugin: Option<&Arc<str>>, undo: Undo) -> bool {
        let called = self.ledger.call_in(plugin.map(|plugin| &**plugin), undo);
        called.unwrap_or_else(|error| {
            let detail = format!("what is to be put back could not be written down: {error}");
            self.trouble(plugin, detail);
            true
        })
    }

    pub fn put_back_soon(&self, plugin: &Arc<str>, undo: Undo) {
        if self.call_in(Some(plugin), undo)
            && let Some(shared) = self.me.upgrade()
        {
            self.runtime.spawn_blocking(move || shared.pay());
        }
    }

    pub async fn put_back(&self, plugin: Option<&Arc<str>>, undo: Undo) {
        if self.call_in(plugin, undo)
            && let Some(shared) = self.me.upgrade()
        {
            let _ = tokio::task::spawn_blocking(move || shared.pay()).await;
        }
    }
}
