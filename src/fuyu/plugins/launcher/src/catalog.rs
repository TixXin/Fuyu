use std::collections::{BTreeMap, BTreeSet};

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_data::fs::{Stat, State, Watch as Folder};
use fuyu_system_data::text::{MAX_TEXTS, Spelling, Texts};
use fuyu_system_desktop::apps::Installed;

use crate::model::{Entry, MAX_FOLDERS, full_folder, key, stem, typed_folder};
use crate::scan::scan;
use crate::services::{AppsV1, FsV1, TextV1};
use crate::{Act, Launcher, Notice};

#[derive(Default)]
pub struct Catalog {
    pub entries: Vec<Entry>,
    installed: Vec<Entry>,
    extra: Vec<Entry>,
    spellings: BTreeMap<String, Spelling>,
    asked: BTreeSet<String>,
    pub loaded: bool,
    pub asking: bool,
    pub scanning: bool,
    pub failed: Option<String>,
    list_turn: u64,
    scan_turn: u64,
}

impl Catalog {
    pub fn name(&self, path: &str) -> Option<&str> {
        let wanted = key(path);
        self.entries.iter().find(|entry| key(&entry.path) == wanted).map(|entry| entry.name.as_str())
    }

    pub fn extras(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|entry| entry.extra)
    }

    fn merge(&mut self) {
        let known: BTreeSet<String> = self.installed.iter().map(|entry| key(&entry.path)).collect();
        let extra = self.extra.iter().filter(|entry| !known.contains(&key(&entry.path)));
        let mut all: Vec<Entry> = self.installed.iter().chain(extra).cloned().collect();
        all.sort_by_cached_key(|one| (one.name.to_lowercase(), one.folder.to_lowercase(), key(&one.path)));
        for entry in &mut all {
            if let Some(spelling) = self.spellings.get(&entry.name) {
                entry.names.spell(&spelling.full, &spelling.initials);
            }
        }
        self.entries = all;
    }

    fn unspelled(&mut self) -> Vec<String> {
        let fresh: BTreeSet<String> = self
            .entries
            .iter()
            .map(|entry| &entry.name)
            .filter(|name| !name.is_ascii() && !self.asked.contains(*name))
            .cloned()
            .collect();
        self.asked.extend(fresh.iter().cloned());
        fresh.into_iter().collect()
    }
}

fn same_folders(one: &[String], other: &[String]) -> bool {
    one.len() == other.len() && one.iter().zip(other).all(|(one, other)| one == other)
}

impl Launcher {
    pub(crate) fn load(&mut self, cx: &mut Cx<Act>) {
        self.list_installed(cx);
        self.scan_folders(cx);
    }

    pub(crate) fn list_installed(&mut self, cx: &mut Cx<Act>) {
        self.catalog.asking = true;
        self.catalog.list_turn += 1;
        let turn = self.catalog.list_turn;
        let apps = cx.service::<AppsV1>();
        cx.run(async move { apps.installed(Caller::default(), ()).await }, move |found| Act::Listed(turn, found));
    }

    pub(crate) fn scan_folders(&mut self, cx: &mut Cx<Act>) {
        self.catalog.scan_turn += 1;
        if self.folders.is_empty() {
            self.catalog.scanning = false;
            self.scanned(self.catalog.scan_turn, None, Vec::new(), cx);
            return;
        }
        self.catalog.scanning = true;
        let turn = self.catalog.scan_turn;
        let work = scan(cx.service::<FsV1>(), self.folders.clone(), cx.system().to_owned());
        cx.run(work, move |(home, found)| Act::Scanned(turn, home, found));
    }

    pub(crate) fn listed(&mut self, turn: u64, found: Result<Vec<Installed>, Failure>, cx: &mut Cx<Act>) {
        if turn != self.catalog.list_turn {
            return;
        }
        self.catalog.asking = false;
        match found {
            Ok(found) => {
                self.catalog.installed = found.into_iter().map(Entry::installed).collect();
                self.catalog.loaded = true;
                self.catalog.failed = None;
                self.settle(cx);
            }
            Err(failure) => {
                self.catalog.failed = Some(failure.message);
                self.screen.rescanning = false;
            }
        }
    }

    pub(crate) fn scanned(&mut self, turn: u64, home: Option<String>, found: Vec<Entry>, cx: &mut Cx<Act>) {
        if turn != self.catalog.scan_turn {
            return;
        }
        self.catalog.scanning = false;
        self.icons.forget_shares();
        self.catalog.extra = found;
        self.watch_folders(home.as_deref(), cx);
        self.settle(cx);
    }

    fn watch_folders(&mut self, home: Option<&str>, cx: &mut Cx<Act>) {
        let wanted: BTreeSet<String> = self.folders.iter().map(|folder| full_folder(folder, home)).collect();
        let gone: Vec<String> = self.watches.keys().filter(|path| !wanted.contains(*path)).cloned().collect();
        for path in gone {
            if let Some(watch) = self.watches.remove(&path) {
                cx.unwatch(watch);
            }
        }
        for path in wanted {
            let folder = Folder::new().with_path(path.clone()).with_recursive(true);
            self.watches.entry(path).or_insert_with(|| cx.watch(FsV1::changed(), folder, |_| Act::FoldersChanged));
        }
    }

    fn settle(&mut self, cx: &mut Cx<Act>) {
        self.catalog.merge();
        let names = self.catalog.unspelled();
        if !names.is_empty() {
            let text = cx.service::<TextV1>();
            let work = async move {
                let mut spelled = Vec::new();
                for chunk in names.chunks(MAX_TEXTS) {
                    match text.pinyin(Caller::default(), Texts::new(chunk.to_vec())).await {
                        Ok(found) => spelled.extend(chunk.iter().cloned().zip(found)),
                        Err(failure) => eprintln!("names could not be spelled: {}", failure.code),
                    }
                }
                spelled
            };
            cx.run(work, Act::Spelled);
        }
        if !self.catalog.loaded || self.catalog.scanning {
            return;
        }
        self.move_old();
        self.offer(cx);
        self.fetch_icons(cx);
        if !self.catalog.asking && std::mem::take(&mut self.screen.rescanning) {
            let excluded = self.excluded_keys();
            let count = self.catalog.entries.iter().filter(|entry| !excluded.contains(&key(&entry.path))).count();
            self.screen.notice = Some(Notice::Rescanned(count));
        }
    }

    pub(crate) fn spelled(&mut self, spelled: Vec<(String, Spelling)>) {
        self.catalog.spellings.extend(spelled);
        self.catalog.merge();
    }

    pub(crate) fn move_old(&mut self) {
        if self.unmoved.is_empty() {
            return;
        }
        let entries = &self.catalog.entries;
        let known: BTreeSet<String> = entries.iter().map(|entry| key(&entry.path)).collect();
        let moved: Vec<(String, String)> = std::mem::take(&mut self.unmoved)
            .into_iter()
            .filter(|old| !known.contains(old))
            .filter_map(|old| {
                let mut same = entries.iter().filter(|entry| entry.answers_to(stem(&old)));
                let one = same.next()?;
                same.next().is_none().then(|| (old.clone(), one.path.clone()))
            })
            .collect();
        for (old, new) in moved {
            if let Some(used) = self.usage.remove(&old) {
                let now = self.usage.entry(key(&new)).or_default();
                now.count = now.count.saturating_add(used.count);
                now.last_launched_at = now.last_launched_at.max(used.last_launched_at);
            }
            for path in &mut self.excluded {
                if key(path) == old {
                    path.clone_from(&new);
                }
            }
        }
    }

    pub(crate) fn set_folders(&mut self, written: Vec<String>, cx: &mut Cx<Act>) {
        let mut seen = BTreeSet::new();
        let folders: Vec<String> = written
            .iter()
            .map(|folder| typed_folder(folder))
            .filter(|folder| !folder.is_empty() && seen.insert(key(folder).trim_end_matches('/').to_owned()))
            .take(MAX_FOLDERS)
            .collect();
        if same_folders(&folders, &self.folders) {
            return;
        }
        let added: Vec<String> = folders.iter().filter(|folder| !self.folders.contains(folder)).cloned().collect();
        self.folders = folders;
        if !added.is_empty() {
            let fs = cx.service::<FsV1>();
            let work = async move {
                let home = fs.known_dirs(Caller::default(), ()).await.ok().and_then(|known| known.home);
                let paths = added.iter().map(|folder| full_folder(folder, home.as_deref())).collect();
                let found = fs.stat(Caller::default(), Stat::new(paths)).await.unwrap_or_default();
                added.into_iter().zip(found).map(|(folder, status)| (folder, status.state == State::Missing)).collect()
            };
            cx.run(work, Act::Checked);
        }
        self.scan_folders(cx);
    }

    pub(crate) fn checked(&mut self, found: Vec<(String, bool)>, cx: &mut Cx<Act>) {
        let missing: Vec<String> = found.into_iter().filter_map(|(folder, missing)| missing.then_some(folder)).collect();
        if missing.is_empty() {
            return;
        }
        self.folders.retain(|folder| !missing.contains(folder));
        self.screen.notice = Some(Notice::NoFolder);
        self.scan_folders(cx);
    }
}
