use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use serde::{Deserialize, Serialize};

use crate::{files, lock, store::Store};

const MOST: usize = 300;
const LONGEST: usize = 400;
const REST: &str = "…";
const DAYS_30: u64 = 30 * 24 * 3600 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Did {
    OtherSecret,
    Lent,
    Clipboard,
    Program,
    OutsideRead,
    OutsideWrite,
    OutsideDelete,
    Domain,
    Approval,
    Notifications,
}

impl Did {
    pub fn outside(line: &str) -> (Self, &str) {
        match line.split_once(' ') {
            Some(("read", path)) => (Self::OutsideRead, path),
            Some(("write", path)) => (Self::OutsideWrite, path),
            Some(("delete", path)) => (Self::OutsideDelete, path),
            _ => (Self::OutsideWrite, line),
        }
    }

    fn is_file(self) -> bool {
        matches!(
            self,
            Self::OutsideRead | Self::OutsideWrite | Self::OutsideDelete
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trace {
    pub did: Did,
    pub what: String,
    pub times: u64,
    pub first: u64,
    pub last: u64,
}

type Seen = BTreeMap<(Did, String), Trace>;

struct Inner {
    folder: PathBuf,
    store: Arc<Store>,
    all: Mutex<HashMap<String, Seen>>,
}

#[derive(Clone)]
pub struct Trail(Arc<Inner>);

fn parts(path: &str) -> usize {
    path.trim_end_matches("/**").split('/').count()
}

fn cut(path: &str, depth: usize) -> String {
    if parts(path) <= depth {
        return path.to_owned();
    }
    let head: Vec<&str> = path.split('/').take(depth).collect();
    format!("{}/**", head.join("/"))
}

fn join(seen: &mut Seen, did: Did, what: String, other: &Trace) {
    let known = seen.entry((did, what.clone())).or_insert_with(|| Trace {
        did,
        what,
        times: 0,
        first: other.first,
        last: other.last,
    });
    known.times = known.times.saturating_add(other.times);
    known.first = known.first.min(other.first);
    known.last = known.last.max(other.last);
}

fn squeeze(seen: &mut Seen, did: Did) {
    let paths: Vec<String> = seen
        .keys()
        .filter(|(known, _)| *known == did)
        .map(|(_, what)| what.clone())
        .collect();
    let deepest = paths.iter().map(|path| parts(path)).max().unwrap_or(1);
    let fits = |depth: &usize| {
        let left: BTreeSet<String> = paths.iter().map(|path| cut(path, *depth)).collect();
        left.len() <= MOST / 2
    };
    let depth = (1..deepest).rev().find(fits).unwrap_or(1);
    for what in paths {
        if let Some(trace) = seen.remove(&(did, what.clone())) {
            join(seen, did, cut(&what, depth), &trace);
        }
    }
}

fn add(seen: &mut Seen, did: Did, what: &str, now: u64) {
    let mut what: String = what.chars().take(LONGEST).collect();
    let once = |what: &str| Trace {
        did,
        what: what.to_owned(),
        times: 1,
        first: now,
        last: now,
    };
    if did.is_file() {
        let folder = what
            .match_indices('/')
            .map(|(at, _)| format!("{}/**", &what[..at]))
            .find(|folder| seen.contains_key(&(did, folder.clone())));
        what = folder.unwrap_or(what);
    }
    let new = !seen.contains_key(&(did, what.clone()));
    let full = new && seen.keys().filter(|(known, _)| *known == did).count() >= MOST;
    if full && !did.is_file() {
        what = REST.to_owned();
    }
    join(seen, did, what.clone(), &once(&what));
    if full && did.is_file() {
        squeeze(seen, did);
    }
}

fn fresh(seen: &mut Seen, now: u64) {
    seen.retain(|_, trace| trace.last.saturating_add(DAYS_30) > now);
}

impl Trail {
    pub(crate) fn new(folder: PathBuf, store: Arc<Store>) -> Self {
        Self(Arc::new(Inner {
            folder,
            store,
            all: Mutex::default(),
        }))
    }

    fn path(&self, plugin: &str) -> PathBuf {
        self.0.folder.join(format!("{plugin}.json"))
    }

    fn load(&self, plugin: &str) -> Seen {
        let bytes = self.0.store.read(&self.path(plugin)).ok().flatten();
        let traces: Vec<Trace> = bytes
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        traces
            .into_iter()
            .map(|trace| ((trace.did, trace.what.clone()), trace))
            .collect()
    }

    pub fn note(&self, plugin: &str, did: Did, what: &str) {
        if !crate::is_plugin_id(plugin) {
            return;
        }
        let mut all = lock(&self.0.all);
        let seen = all
            .entry(plugin.to_owned())
            .or_insert_with(|| self.load(plugin));
        add(seen, did, what, files::now_ms());
        drop(all);
        self.keep(plugin);
    }

    pub fn clear(&self, plugin: &str) {
        if !crate::is_plugin_id(plugin) {
            return;
        }
        lock(&self.0.all).insert(plugin.to_owned(), Seen::new());
        self.keep(plugin);
    }

    fn keep(&self, plugin: &str) {
        let (me, plugin) = (Arc::downgrade(&self.0), plugin.to_owned());
        let path = self.path(&plugin);
        self.0.store.later(path, move || {
            let me = Trail(me.upgrade()?);
            serde_json::to_vec(&me.of(&plugin)).ok()
        });
    }

    pub fn write_down(&self, plugin: &str, did: Did, what: &str) -> Result<(), String> {
        if !crate::is_plugin_id(plugin) {
            return Err(format!("{plugin} has no record"));
        }
        self.note(plugin, did, what);
        let bytes = serde_json::to_vec(&self.of(plugin)).map_err(|error| error.to_string())?;
        files::write(&self.path(plugin), &bytes).map_err(|error| error.to_string())
    }

    pub fn of(&self, plugin: &str) -> Vec<Trace> {
        let mut all = lock(&self.0.all);
        if !crate::is_plugin_id(plugin) {
            return Vec::new();
        }
        let seen = all
            .entry(plugin.to_owned())
            .or_insert_with(|| self.load(plugin));
        fresh(seen, files::now_ms());
        let mut traces: Vec<Trace> = seen.values().cloned().collect();
        traces.sort_by_key(|trace| std::cmp::Reverse(trace.last));
        traces
    }

    pub(crate) fn forget_old(folder: &std::path::Path) {
        let old = |path: &std::path::Path| {
            let changed = path.metadata().and_then(|meta| meta.modified()).ok();
            changed
                .and_then(|changed| changed.elapsed().ok())
                .is_some_and(|age| age.as_millis() > u128::from(DAYS_30))
        };
        let below = |folder: &std::path::Path| {
            std::fs::read_dir(folder)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.path())
                .collect::<Vec<_>>()
        };
        for path in below(folder).iter().flat_map(|author| below(author)) {
            if old(&path) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn what(seen: &Seen, did: Did) -> Vec<&str> {
        let of = seen.iter().filter(|((known, _), _)| *known == did);
        of.map(|((_, what), _)| what.as_str()).collect()
    }

    #[test]
    fn the_same_thing_is_counted_and_old_things_go() {
        let mut seen = Seen::new();
        add(&mut seen, Did::Domain, "a.com", 1);
        add(&mut seen, Did::Domain, "a.com", 5);
        add(&mut seen, Did::Program, "git", DAYS_30);
        let trace = &seen[&(Did::Domain, "a.com".to_owned())];
        assert_eq!((trace.times, trace.first, trace.last), (2, 1, 5));
        fresh(&mut seen, DAYS_30 + 6);
        assert_eq!(what(&seen, Did::Domain), [""; 0]);
        assert_eq!(what(&seen, Did::Program), ["git"]);
    }

    #[test]
    fn many_files_become_their_folder_and_nothing_can_be_hidden_by_noise() {
        let mut seen = Seen::new();
        add(&mut seen, Did::OutsideRead, "C:/Users/me/.ssh/id_rsa", 1);
        add(&mut seen, Did::OutsideDelete, "C:/Users/me/logs/7/1.txt", 1);
        for number in 0..5000 {
            let path = format!("C:/Users/me/logs/{}/{number}.txt", number % 40);
            add(&mut seen, Did::OutsideRead, &path, 2);
            add(&mut seen, Did::Domain, &format!("{number}.com"), 2);
        }
        let paths = what(&seen, Did::OutsideRead);
        assert!(paths.len() <= MOST);
        assert!(
            paths.contains(&"C:/Users/me/.ssh/id_rsa") || paths.contains(&"C:/Users/me/.ssh/**")
        );
        assert!(paths.contains(&"C:/Users/me/logs/7/**"), "{paths:?}");
        let times: u64 = seen.values().map(|trace| trace.times).sum();
        assert_eq!(times, 10_002);
        let deleted = what(&seen, Did::OutsideDelete);
        assert_eq!(deleted, ["C:/Users/me/logs/7/1.txt"]);
        assert_eq!(what(&seen, Did::Domain).len(), MOST + 1);
        assert!(what(&seen, Did::Domain).contains(&"0.com"));
    }

    #[test]
    fn a_time_far_ahead_is_still_a_time() {
        let mut seen = Seen::new();
        add(&mut seen, Did::Domain, "future.com", u64::MAX);
        fresh(&mut seen, DAYS_30 + 10);
        assert_eq!(what(&seen, Did::Domain), ["future.com"]);
    }

    #[tokio::test]
    async fn old_trail_files_are_forgotten_at_startup() {
        let home = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::new(
            std::time::Duration::from_secs(60),
            Arc::new(|_, _| {}),
            Arc::new(|_, _| {}),
        ));
        let folder = home.path().join("trail");
        let trail = Trail::new(folder.clone(), Arc::clone(&store));
        trail.note("@a/fresh", Did::Program, "git");
        store.flush().await;
        let stale = folder.join("@a/stale.json");
        files::write(&stale, b"[]").unwrap();
        let past = std::time::SystemTime::now()
            - std::time::Duration::from_millis(DAYS_30 + 60_000);
        std::fs::OpenOptions::new()
            .write(true)
            .open(&stale)
            .unwrap()
            .set_modified(past)
            .unwrap();
        Trail::forget_old(&folder);
        assert!(!stale.exists());
        assert!(folder.join("@a/fresh.json").exists());
    }
}
