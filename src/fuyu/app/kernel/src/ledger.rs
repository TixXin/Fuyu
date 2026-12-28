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
    whole: bool,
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
        let whole = matches!(loaded, Loaded::Fresh | Loaded::Whole);
        let inner = Inner {
            paper,
            whole,
            set: Mutex::new(set),
            paying: Mutex::new(()),
        };
        (Self(Arc::new(inner)), loaded)
    }

    pub fn is_whole(&self) -> bool {
        self.0.whole
    }

    pub fn left(&self) -> usize {
        lock(&self.0.set).debts.len()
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

    pub fn owing(&self, system: &str) -> Vec<(String, String)> {
        let set = lock(&self.0.set);
        let theirs = set.debts.iter().filter(|debt| debt.system == system);
        theirs.map(|debt| (debt.plugin.clone(), debt.what.clone())).collect()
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

    fn paid(&self, paid: &Debt) -> io::Result<()> {
        self.change(|set| set.debts.retain(|debt| debt != paid))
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
                let settled = self.ledger.paid(&debt);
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("fuyu-ledger-{name}-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn fresh_and_valid_ledgers_are_whole_and_count_remaining_debts() {
        let dir = temp_dir("whole");
        let path = dir.join("undo.json");

        let (fresh, _) = Ledger::load(path.clone());
        assert!(fresh.is_whole());
        assert_eq!(fresh.left(), 0);

        fresh.owe("@test/a", "fs", "/tmp/one", true, json!({"k": 1})).unwrap();
        fresh.owe("@test/b", "fs", "/tmp/two", false, json!({"k": 2})).unwrap();
        assert_eq!(fresh.left(), 2);

        let (reloaded, _) = Ledger::load(path.clone());
        assert!(reloaded.is_whole());
        assert_eq!(reloaded.left(), 2);
        reloaded.owe("@test/b", "shell", ".book", true, json!("run")).unwrap();
        assert_eq!(reloaded.owing("shell"), [("@test/b".to_owned(), ".book".to_owned())]);
        reloaded.settle("@test/b", "shell", ".book").unwrap();
        assert!(reloaded.owing("shell").is_empty());

        reloaded.settle("@test/a", "fs", "/tmp/one").unwrap();
        assert_eq!(reloaded.left(), 1);
        reloaded.settle("@test/b", "fs", "/tmp/two").unwrap();
        assert_eq!(reloaded.left(), 0);

        let (empty_again, _) = Ledger::load(path);
        assert!(empty_again.is_whole());
        assert_eq!(empty_again.left(), 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn damaged_missing_or_unreadable_main_file_is_not_whole_even_with_good_last() {
        let dir = temp_dir("damaged");
        let path = dir.join("undo.json");

        let (good, _) = Ledger::load(path.clone());
        good.owe("@test/a", "fs", "/tmp/old", true, json!("old")).unwrap();
        drop(good);
        let (seeded, _) = Ledger::load(path.clone());
        assert!(seeded.is_whole());
        assert!(dir.join("undo.last.json").is_file());
        drop(seeded);

        std::fs::write(&path, b"{not valid json").unwrap();
        let (fallback, _) = Ledger::load(path.clone());
        assert!(!fallback.is_whole());
        assert_eq!(fallback.left(), 1);
        drop(fallback);

        std::fs::remove_file(&path).unwrap();
        let (missing_main, _) = Ledger::load(path.clone());
        assert!(!missing_main.is_whole());
        assert_eq!(missing_main.left(), 1);
        drop(missing_main);

        let dir_only = temp_dir("no-last");
        let broken_only = dir_only.join("undo.json");
        std::fs::write(&broken_only, b"corrupt").unwrap();
        let (no_last, _) = Ledger::load(broken_only);
        assert!(!no_last.is_whole());
        assert_eq!(no_last.left(), 0);

        let dir_unreadable = temp_dir("unreadable");
        let folder_as_file = dir_unreadable.join("undo.json");
        std::fs::create_dir_all(&folder_as_file).unwrap();
        let (unreadable, _) = Ledger::load(folder_as_file);
        assert!(!unreadable.is_whole());

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir_only);
        let _ = std::fs::remove_dir_all(&dir_unreadable);
    }
}
