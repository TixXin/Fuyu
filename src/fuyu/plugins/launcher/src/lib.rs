mod catalog;
pub mod icons;
mod launch;
mod manage;
pub mod matching;
pub mod model;
mod old;
mod page;
pub mod quick;
pub mod scan;
mod services;
mod source;
pub mod widget;

use std::collections::{BTreeMap, BTreeSet};

use fuyu_contracts_search::source::Run;
use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Row, Surface, Texts, Watch};
use fuyu_system_data::fs::{State, Status};
use fuyu_system_data::text::Spelling;
use fuyu_system_desktop::apps::Installed;
use serde::{Deserialize, Serialize};

pub use crate::catalog::Catalog;
use crate::icons::{HeldV1, Icons, PicturesV1, SIDE};
pub use crate::launch::{Asking, Origin, Start};
use crate::model::{Entry, MAX_EXCLUDED, MAX_HISTORY, Ranked, Usage, askable, key, on_network, rank, trim};
use crate::old::Old;
use crate::quick::{Item, MOST, TARGETS, Target, defaults, tidy, title};
use crate::services::{AppsV1, FsV1, LegacyV1, SearchSourceV1};

pub const PLUGIN_ID: &str = "@fuyu/launcher";
pub const PAGE: &str = "main";
pub const WIDGET: &str = "quick";
pub const MANAGE: &str = "manage";
pub const INPUT: &str = "search";
pub const LIST: &str = "apps";
pub const QUICK: &str = "quick";
pub const FIND: &str = "find";
const SHOWN_RECENT: u32 = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Failed(String),
    Cleared,
    Rescanned(usize),
    NoFolder,
    Full,
    ManyHidden,
    NotProgram,
    Temporary,
    Added(String),
}

#[derive(Default)]
pub struct Screen {
    pub query: String,
    pub find: String,
    pub notice: Option<Notice>,
    pub asking: Option<Asking>,
    pub hidden: Option<String>,
    rescanning: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Launcher {
    pub usage: Usage,
    pub excluded: Vec<String>,
    pub folders: Vec<String>,
    pub quick: Option<Vec<Item>>,
    pub network: BTreeSet<String>,
    pub imported: bool,
    pub unmoved: Vec<String>,
    #[serde(skip)]
    pub screen: Screen,
    #[serde(skip)]
    pub catalog: Catalog,
    #[serde(skip)]
    pub icons: Icons,
    #[serde(skip)]
    watches: BTreeMap<String, Watch>,
    #[serde(skip)]
    offered: BTreeMap<&'static str, String>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Typed,
    Enter,
    Clear,
    Open(String),
    Tile(String),
    Shift(String, bool),
    Sort,
    Drop(String),
    Keep(String),
    Restore(Target),
    Exclude(String),
    Include(String),
    Undo,
    Gone,
    Allow,
    Deny,
    Form,
    Rescan,
    Manage,
    Read,
    #[serde(skip)]
    Listed(u64, Result<Vec<Installed>, Failure>),
    #[serde(skip)]
    Spelled(Vec<(String, Spelling)>),
    #[serde(skip)]
    Scanned(u64, Option<String>, Vec<Entry>),
    #[serde(skip)]
    Checked(Vec<(String, bool)>),
    #[serde(skip)]
    AppsChanged,
    #[serde(skip)]
    FoldersChanged,
    #[serde(skip)]
    Launched(Start, Origin, Result<(), Failure>),
    #[serde(skip)]
    Imported(Result<Option<Old>, Failure>),
    #[serde(skip)]
    Picked(Run),
    #[serde(skip)]
    Wanted,
    #[serde(skip)]
    Offered(String, Result<(), Failure>),
    #[serde(skip)]
    Icon(u64, String, Option<u64>),
    #[serde(skip)]
    Placed(u64, Vec<String>, Result<Vec<Status>, Failure>),
    #[serde(skip)]
    Looked(String, Origin, bool, Option<Status>),
    #[serde(skip)]
    Judged(String, Option<Status>),
    #[serde(skip)]
    Done(Result<(), Failure>),
}

fn not_to_be_read(status: &Status) -> bool {
    status.remote || status.state == State::Unreachable
}

fn page_surface() -> Surface {
    Surface::page(PAGE)
}

impl Launcher {
    pub fn items(&self) -> Vec<Item> {
        self.quick.clone().unwrap_or_else(defaults)
    }

    pub fn hidden_targets(&self) -> Vec<Target> {
        let items = self.items();
        TARGETS.into_iter().filter(|target| !items.contains(&Item::Builtin { builtin: *target })).collect()
    }

    pub fn excluded_keys(&self) -> BTreeSet<String> {
        self.excluded.iter().map(|path| key(path)).collect()
    }

    pub fn shown(&self, env: &Env) -> Vec<Ranked<'_>> {
        let excluded = self.excluded_keys();
        let entries = self.catalog.entries.iter().filter(|entry| !excluded.contains(&key(&entry.path)));
        let record: bool = env.setting("recordRecent");
        let none = Usage::new();
        let usage = if record { &self.usage } else { &none };
        let mut ranked = rank(entries, usage, &self.screen.query);
        if self.screen.query.trim().is_empty() && env.setting::<String>("emptyView") != "all" {
            let most = match env.setting::<u32>("recentShown") {
                0 => SHOWN_RECENT,
                most => most,
            };
            ranked.retain(|one| one.used.count > 0);
            ranked.truncate(most as usize);
        }
        ranked
    }

    fn limit(env: &Env) -> usize {
        match env.setting::<u32>("historyLimit") {
            0 => MAX_HISTORY,
            limit => limit as usize,
        }
    }

    fn seen(&self, env: &Env) -> Vec<String> {
        let page = env.is_visible(&page_surface());
        let widget = env.is_visible(&Surface::new(Point::Widget, WIDGET));
        let manage = env.is_visible(&Surface::new(Point::Settings, MANAGE));
        let mut paths = Vec::new();
        if widget || (page && self.screen.query.trim().is_empty()) {
            paths.extend(self.items().into_iter().filter_map(|item| match item {
                Item::App { path, .. } => Some(path),
                Item::Builtin { .. } => None,
            }));
        }
        if page {
            paths.extend(self.shown(env).iter().map(|one| one.entry.path.clone()));
        }
        if manage {
            paths.extend(self.excluded.iter().cloned());
        }
        let mut once = BTreeSet::new();
        paths.retain(|path| once.insert(path.clone()));
        paths.truncate(icons::MOST);
        paths
    }

    fn readable(&mut self, seen: &[String], cx: &mut Cx<Act>) -> Vec<String> {
        let mut readable = Vec::new();
        let (mut unknown, mut full) = (Vec::new(), Vec::new());
        for path in seen {
            if self.network.contains(&key(path)) || self.icons.has(path) {
                readable.push(path.clone());
                continue;
            }
            if on_network(path) {
                continue;
            }
            match (askable(path), self.icons.on_share(path)) {
                (None, _) | (Some(_), Some(false)) => readable.push(path.clone()),
                (Some(_), Some(true)) => {}
                (Some(written), None) => {
                    if self.icons.look_at(path) {
                        unknown.push(path.clone());
                        full.push(written);
                    }
                }
            }
        }
        if !unknown.is_empty() {
            let turn = self.icons.turn();
            let work = launch::look(cx.service::<FsV1>(), full);
            cx.run(work, move |found| Act::Placed(turn, unknown, found));
        }
        readable
    }

    fn fetch_icons(&mut self, cx: &mut Cx<Act>) {
        let seen = self.seen(cx);
        let readable = self.readable(&seen, cx);
        let turn = self.icons.turn();
        for path in self.icons.next(&readable) {
            let image = cx.service::<PicturesV1>();
            let request = fuyu_system_image::image::IconOf::new(path.clone(), SIDE).with_output(fuyu_system_image::image::Output::Blob);
            let work = async move { image.icon_of(Caller::default(), request).await };
            cx.run(work, move |made| Act::Icon(turn, path, made.ok().and_then(|made| made.blob)));
        }
    }

    fn let_go(blobs: Vec<u64>, cx: &mut Cx<Act>) {
        for id in blobs {
            let blob = cx.service::<HeldV1>();
            cx.send(async move { blob.release(Caller::default(), fuyu_system_base::blob::Id::new(id)).await.map(drop) });
        }
    }

    fn typed(&mut self, text: String, cx: &mut Cx<Act>) {
        if text != self.screen.query {
            self.screen.query = text;
            self.screen.notice = None;
            self.fetch_icons(cx);
        }
    }

    fn clear(&mut self, cx: &mut Cx<Act>) {
        cx.edit(&page_surface(), INPUT, Edit::Clear);
        self.typed(String::new(), cx);
    }

    fn enter(&mut self, text: Option<String>, cx: &mut Cx<Act>) {
        if let Some(text) = text {
            self.typed(text, cx);
        }
        let first = self.shown(cx).first().map(|one| one.entry.path.clone());
        if let Some(path) = first {
            self.start_app(Start::App(path), Origin::Page, cx);
        }
    }

    fn edit_quick(&mut self, change: impl FnOnce(&mut Vec<Item>), cx: &mut Cx<Act>) {
        let mut items = self.items();
        change(&mut items);
        self.quick = Some(tidy(items));
        self.fetch_icons(cx);
    }

    fn put_in(&mut self, path: &str, cx: &mut Cx<Act>) {
        let items = self.items();
        let item = Item::App { path: path.to_owned(), name: title(path, self.catalog.name(path).unwrap_or_default()) };
        if items.iter().any(|known| known.key() == item.key()) {
            return;
        }
        if items.len() >= MOST {
            self.screen.notice = Some(Notice::Full);
            return;
        }
        let name = title(path, self.catalog.name(path).unwrap_or_default());
        self.screen.notice = Some(Notice::Added(name));
        self.edit_quick(|items| items.push(item), cx);
    }

    fn exclude(&mut self, path: String, cx: &mut Cx<Act>) {
        if self.excluded_keys().contains(&key(&path)) {
            return;
        }
        if self.excluded.len() >= MAX_EXCLUDED {
            self.screen.notice = Some(Notice::ManyHidden);
            return;
        }
        self.excluded.push(path.clone());
        self.screen.hidden = Some(path);
        self.offer(cx);
        self.fetch_icons(cx);
    }

    fn include(&mut self, path: &str, cx: &mut Cx<Act>) {
        let wanted = key(path);
        self.excluded.retain(|known| key(known) != wanted);
        self.screen.hidden = None;
        self.offer(cx);
        self.fetch_icons(cx);
    }

    fn form(&mut self, cx: &mut Cx<Act>) {
        let Some(row) = cx.row().map(str::to_owned) else { return };
        self.screen.notice = None;
        if let Some(path) = row.strip_prefix("exclude:") {
            self.exclude(path.to_owned(), cx);
            self.screen.hidden = None;
            return;
        }
        if let Some(path) = row.strip_prefix("include:") {
            self.include(path, cx);
            return;
        }
        match row.as_str() {
            FIND => self.screen.find = cx.value().unwrap_or_default(),
            "rescan" => self.rescan(cx),
            "forget" => {
                self.usage.clear();
                self.screen.notice = Some(Notice::Cleared);
            }
            "folders" => self.set_folders(cx.value().unwrap_or_default(), cx),
            "folder" => {
                let picked: String = cx.value().unwrap_or_default();
                if !picked.is_empty() {
                    let mut folders = self.folders.clone();
                    folders.push(picked);
                    self.set_folders(folders, cx);
                }
            }
            "program" => {
                let picked: String = cx.value().unwrap_or_default();
                if !picked.is_empty() {
                    self.keep(&picked.replace('\\', "/"), cx);
                }
            }
            _ => {}
        }
    }

    fn rescan(&mut self, cx: &mut Cx<Act>) {
        self.screen.rescanning = true;
        self.screen.notice = None;
        self.load(cx);
    }

    fn take_old(&mut self, old: Old, cx: &mut Cx<Act>) {
        for (path, used) in old.usage {
            self.unmoved.push(path.clone());
            self.usage.entry(path).or_insert(used);
        }
        for path in old.excluded {
            if !self.excluded_keys().contains(&key(&path)) {
                self.unmoved.push(key(&path));
                self.excluded.push(path);
            }
        }
        for folder in old.folders {
            if !self.folders.contains(&folder) && self.folders.len() < model::MAX_FOLDERS {
                self.folders.push(folder);
            }
        }
        if self.quick.is_none() {
            self.quick = old.quick;
        }
        self.network.extend(old.network);
        self.imported = true;
        if !old.settings.is_empty() {
            let legacy = cx.service::<LegacyV1>();
            cx.send(async move { legacy.adopt_settings(Caller::default(), old.settings).await.map(drop) });
        }
        trim(&mut self.usage, MAX_HISTORY);
        if self.offers() {
            self.load(cx);
        } else if self.catalog.loaded {
            self.move_old();
        }
        self.fetch_icons(cx);
    }
}

impl Plugin for Launcher {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        match surface.point {
            Point::Widget => widget::widget(self, env),
            Point::Settings => manage::manage(self, env),
            _ => page::page(self, env),
        }
    }

    fn rows(&self, request: fuyu_plugin::RowsRequest<'_>) -> Vec<Row> {
        let fuyu_plugin::RowsRequest { list, from, to, env, .. } = request;
        if list == LIST { page::rows(self, env, from, to) } else { Vec::new() }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(AppsV1::changed(), (), |()| Act::AppsChanged);
        cx.watch(SearchSourceV1::run(), (), Act::Picked);
        cx.watch(SearchSourceV1::wanted(), (), |()| Act::Wanted);
        if self.offers() {
            self.load(cx);
        }
        if !self.imported {
            let work = old::fetch(cx.service::<LegacyV1>(), cx.service::<FsV1>());
            cx.run(work, Act::Imported);
        }
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if visible {
            self.icons.forget_shares();
            if !self.catalog.loaded {
                self.load(cx);
            } else if !self.folders.is_empty() {
                self.scan_folders(cx);
            }
            self.fetch_icons(cx);
        } else if matches!(surface.point, Point::IslandPage | Point::Settings) {
            self.screen.notice = None;
            self.screen.hidden = None;
            self.screen.asking = None;
            self.screen.find.clear();
        } else {
            self.screen.notice = None;
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command == "rescan" {
            self.rescan(cx);
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        trim(&mut self.usage, Self::limit(cx));
        self.fetch_icons(cx);
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        Self::let_go(self.icons.clear(), cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Typed => self.typed(cx.value().unwrap_or_default(), cx),
            Act::Enter => self.enter(cx.value(), cx),
            Act::Clear => self.clear(cx),
            Act::Open(path) => {
                let origin = if cx.surface().is_some_and(|surface| surface.point == Point::Widget) { Origin::Widget } else { Origin::Page };
                self.start_app(Start::App(path), origin, cx);
            }
            Act::Tile(tile) => self.press(&tile, cx),
            Act::Shift(tile, left) => self.edit_quick(|items| quick::shift(items, &tile, left), cx),
            Act::Sort => {
                let Some(row) = cx.row().map(str::to_owned) else { return };
                let before = cx.value::<Option<String>>().flatten();
                self.edit_quick(|items| quick::place(items, &row, before.as_deref()), cx);
            }
            Act::Drop(tile) => self.edit_quick(|items| items.retain(|item| item.key() != tile), cx),
            Act::Keep(path) => self.keep(&path, cx),
            Act::Restore(builtin) => {
                if self.items().len() >= MOST {
                    self.screen.notice = Some(Notice::Full);
                } else {
                    self.edit_quick(|items| items.push(Item::Builtin { builtin }), cx);
                }
            }
            Act::Exclude(path) => self.exclude(path, cx),
            Act::Include(path) => self.include(&path, cx),
            Act::Undo => {
                if let Some(path) = self.screen.hidden.clone() {
                    self.include(&path, cx);
                }
            }
            Act::Gone => self.screen.hidden = None,
            Act::Allow => self.allow(cx),
            Act::Deny => self.screen.asking = None,
            Act::Form => self.form(cx),
            Act::Rescan => self.rescan(cx),
            Act::Manage => self.open_settings(cx),
            Act::Read => self.screen.notice = None,
            Act::Listed(turn, found) => self.listed(turn, found, cx),
            Act::Spelled(spelled) => self.spelled(spelled),
            Act::Scanned(turn, home, found) => self.scanned(turn, home, found, cx),
            Act::Checked(checked) => self.checked(checked, cx),
            Act::AppsChanged => {
                Self::let_go(self.icons.clear(), cx);
                if self.catalog.loaded || self.catalog.asking {
                    self.list_installed(cx);
                }
                self.fetch_icons(cx);
            }
            Act::FoldersChanged => self.scan_folders(cx),
            Act::Launched(what, origin, done) => self.launched(what, origin, done, cx),
            Act::Imported(Ok(Some(old))) if !self.imported => self.take_old(old, cx),
            Act::Imported(Ok(_)) => {}
            Act::Imported(Err(failure)) => eprintln!("the old launcher could not be read: {}", failure.code),
            Act::Picked(run) => self.picked(run, cx),
            Act::Wanted => self.wanted(cx),
            Act::Offered(id, done) => {
                if let Err(failure) = done {
                    eprintln!("search did not take the apps: {}", failure.code);
                    self.offered.remove(id.as_str());
                }
            }
            Act::Placed(turn, paths, found) => {
                let shares = found.map(|all| all.iter().map(not_to_be_read).collect()).unwrap_or_default();
                if self.icons.looked(turn, paths, shares) {
                    self.fetch_icons(cx);
                }
            }
            Act::Looked(path, origin, tile, found) => self.looked(path, origin, tile, found, cx),
            Act::Judged(path, found) => self.judged(&path, found, cx),
            Act::Icon(turn, path, blob) => {
                let seen = self.seen(cx);
                let gone = self.icons.keep(turn, path, blob, &seen);
                Self::let_go(gone, cx);
                self.fetch_icons(cx);
            }
            Act::Done(done) => {
                if let Err(failure) = done {
                    self.screen.notice = Some(Notice::Failed(failure.message));
                }
            }
        }
    }
}

fuyu_plugin::export!(Launcher);
