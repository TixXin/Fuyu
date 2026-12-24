pub mod book;
mod card;
pub mod command;
pub mod find;
pub mod intake;
pub mod item;
mod page;
pub mod paste;
pub mod rules;
pub mod secrets;
pub mod serve;
pub mod store;

use std::collections::VecDeque;
use std::sync::Arc;

use fuyu_contracts_clipboard::{Changed, HistoryV1};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Row, Surface, Texts};
use fuyu_system_base::blob::BlobV1;
use fuyu_system_base::timer::{After, At, Due, TimerV1};
use fuyu_system_data::db::DbV1;
use fuyu_system_data::fs::{Fs, FsV1, Stat, State};
use fuyu_system_desktop::apps::{App, AppsV1};
use fuyu_system_input::clipboard::{Change, ClipboardV1, Content, Watch};
use fuyu_system_input::paste::PasteV1;
use serde::{Deserialize, Serialize};

use crate::book::{Incoming, Shared, UNDO_MS, lock};
use crate::item::Source;
use crate::paste::{Ask, Put, Target, is_terminal, put};
use crate::rules::Rules;
use crate::serve::{Form, Server, Services, copy_out};
use crate::store::Loaded;

pub const SEARCH_INPUT: &str = "search";
pub const NOTE_INPUT: &str = "note";
pub const LIST: &str = "items";
pub const CARD: &str = "copied";
pub const OTHER_DEVICE: &str = "fuyu:other-device";
pub const PLUGIN_ID: &str = "@fuyu/clipboard-history";

const FORGET_TIMER: &str = "forget";
const EXPIRE_TIMER: &str = "expire";
const UNDO_TIMER: &str = "undo";
const CLEARED_FOR_MS: u64 = 500;

#[derive(Default)]
pub struct Screen {
    pub query: String,
    pub filter: String,
    pub open: Option<String>,
    pub notice: Option<Notice>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Copied,
    Missing,
    NotCopied,
    NotRead,
    NotOpened,
    NotWritten,
    SetAside(String),
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    pub seen: u64,
    pub terminal: bool,
    #[serde(skip)]
    pub book: Shared,
    #[serde(skip)]
    pub screen: Screen,
    #[serde(skip)]
    queue: VecDeque<Change>,
    #[serde(skip)]
    busy: bool,
    #[serde(skip)]
    cleared: bool,
    #[serde(skip)]
    opening: bool,
    #[serde(skip)]
    watching: bool,
    #[serde(skip)]
    following: bool,
    #[serde(skip)]
    armed: Option<i64>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Search,
    Filter,
    Copy(String),
    Paste(String, Ask),
    CopyPlain(String),
    CopyPath(String),
    Favorite(String),
    Remove(String),
    Undo,
    Clear,
    Show(String),
    Back,
    Note(String),
    Pause,
    Resume,
    #[serde(skip)]
    Loaded(Result<Loaded, Failure>),
    #[serde(skip)]
    Changed(Change),
    #[serde(skip)]
    Taken(Box<Taken>),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Put(Result<Put, Failure>),
    #[serde(skip)]
    Front(Option<App>),
    #[serde(skip)]
    Wrote(Result<(), Failure>),
    #[serde(skip)]
    Checked(Vec<(String, bool)>),
    #[serde(skip)]
    Touched,
}

pub struct Taken {
    seq: u64,
    source: Option<Source>,
    remote: bool,
    found: Result<Option<Incoming>, Failure>,
}

fn now(env: &Env) -> i64 {
    i64::try_from(env.now_ms()).unwrap_or(i64::MAX)
}

fn services(cx: &Cx<Act>) -> Services {
    Services { clipboard: cx.service::<ClipboardV1>(), db: cx.service::<DbV1>(), fs: cx.service::<FsV1>() }
}

async fn missing_files(fs: Arc<dyn Fs>, files: Vec<(String, Vec<String>)>) -> Vec<(String, bool)> {
    let mut found = Vec::new();
    for (id, paths) in files {
        let request = Stat { paths };
        let Ok(states) = fs.stat(Default::default(), request).await else {
            continue;
        };
        let gone = !states.is_empty() && states.iter().all(|status| status.state == State::Missing);
        found.push((id, gone));
    }
    found
}

fn is_remote_path(path: &str) -> bool {
    path.starts_with("//") || path.starts_with(r"\\") || path.starts_with("/Volumes/")
}

impl History {
    fn configure(&mut self, cx: &Cx<Act>) {
        let mut book = lock(&self.book);
        book.rules = Rules::read(cx);
        book.offset_ms = i64::try_from(cx.local_ms()).unwrap_or(0) - now(cx);
        cx.data_dir().clone_into(&mut book.data_dir);
    }

    fn open(&mut self, cx: &mut Cx<Act>) {
        if !self.opening && lock(&self.book).db.is_none() {
            self.opening = true;
            cx.run(store::open(cx.service::<DbV1>()), Act::Loaded);
        }
    }

    fn listen(&mut self, cx: &mut Cx<Act>) {
        if !self.watching {
            self.watching = true;
            cx.watch(ClipboardV1::watch(), Watch { after: Some(self.seen) }, Act::Changed);
        }
    }

    fn follow(&mut self, cx: &mut Cx<Act>) {
        let wanted = {
            let rules = &lock(&self.book).rules;
            rules.auto_paste && (rules.terminal_image_path || rules.flatten_commands)
        };
        if wanted && !self.following {
            self.following = true;
            cx.watch(AppsV1::front(), (), Act::Front);
        }
    }

    fn save(&mut self, cx: &mut Cx<Act>) {
        let next = lock(&self.book).next_expiry();
        if let Some(at_ms) = next.filter(|_| next != self.armed) {
            let timer = cx.service::<TimerV1>();
            let request = At { id: EXPIRE_TIMER.to_owned(), at_ms, notice: None };
            cx.send(async move { timer.at(Default::default(), request).await });
        }
        self.armed = next;
        let services = services(cx);
        cx.run(store::flush(Arc::clone(&self.book), services.db, services.fs), Act::Wrote);
    }

    fn announce(&self, cx: &mut Cx<Act>) {
        let changed = {
            let book = lock(&self.book);
            Changed {
                at_ms: now(cx),
                count: u32::try_from(book.items.len()).unwrap_or(u32::MAX),
                latest: book.items.first().map(|item| item.id.clone()),
            }
        };
        cx.publish(HistoryV1::changed(), &changed);
    }

    fn settle(&mut self, cx: &mut Cx<Act>) {
        self.announce(cx);
        self.save(cx);
    }

    fn done_with(&mut self, seq: u64) {
        if lock(&self.book).db.is_some() {
            self.seen = seq;
        }
    }

    fn release(content: Content, cx: &mut Cx<Act>) {
        let blob = cx.service::<BlobV1>();
        cx.send(async move {
            intake::release(&content, &*blob).await;
            Ok(())
        });
    }

    fn advance(&mut self, cx: &mut Cx<Act>) {
        while !self.busy {
            let Some(change) = self.queue.pop_front() else {
                return;
            };
            self.cleared = false;
            if change.private || change.written_by.as_deref() == Some(PLUGIN_ID) {
                self.done_with(change.seq);
                Self::release(change.content, cx);
                continue;
            }
            let (rules, skipped) = {
                let book = lock(&self.book);
                let rules = book.rules.clone();
                let excluded = change.program.as_ref().is_some_and(|program| rules.excludes(&program.path));
                let skipped = !rules.enabled || book.paused(now(cx)) || (change.remote && !rules.remote) || excluded;
                (rules, skipped)
            };
            if skipped {
                self.done_with(change.seq);
                Self::release(change.content, cx);
                continue;
            }
            if change.kinds.is_empty() {
                self.done_with(change.seq);
                if rules.forget_cleared {
                    self.cleared = true;
                    let timer = cx.service::<TimerV1>();
                    let request = After { id: FORGET_TIMER.to_owned(), millis: CLEARED_FOR_MS, notice: None };
                    cx.send(async move { timer.after(Default::default(), request).await });
                }
                continue;
            }
            self.busy = true;
            let source = if change.remote {
                Some(Source { path: OTHER_DEVICE.to_owned(), name: cx.t("source.otherDevice").to_owned() })
            } else {
                change.program.clone().map(|program| Source { path: program.path, name: program.name })
            };
            let (seq, remote) = (change.seq, change.remote);
            let from = intake::Services {
                clipboard: cx.service::<ClipboardV1>(),
                blob: cx.service::<BlobV1>(),
                fs: cx.service::<FsV1>(),
            };
            let take = intake::take(change, rules, from);
            cx.run(take, move |found| Act::Taken(Box::new(Taken { seq, source, remote, found })));
        }
    }

    fn taken(&mut self, taken: Taken, cx: &mut Cx<Act>) {
        self.busy = false;
        let at = now(cx);
        match taken.found {
            Ok(Some(incoming)) => {
                let recorded = {
                    let mut book = lock(&self.book);
                    let on = book.rules.enabled && !book.paused(at);
                    on.then(|| book.record(incoming, taken.source, taken.remote, at)).flatten()
                };
                self.done_with(taken.seq);
                if let Some(recorded) = recorded {
                    self.screen.notice = None;
                    card::recorded(&lock(&self.book), &recorded.id, cx);
                    cx.publish(HistoryV1::recorded(), &recorded);
                    self.settle(cx);
                    self.open(cx);
                }
            }
            Ok(None) => self.done_with(taken.seq),
            Err(failure) => {
                eprintln!("a copy could not be read: {}", failure.code);
                self.screen.notice = Some(Notice::NotRead);
                self.done_with(taken.seq);
            }
        }
        self.advance(cx);
    }

    fn loaded(&mut self, loaded: Result<Loaded, Failure>, cx: &mut Cx<Act>) {
        self.opening = false;
        match loaded {
            Ok(loaded) => {
                let complete = loaded.complete;
                {
                    let mut book = lock(&self.book);
                    book.db = Some(loaded.db);
                    book.load(loaded.items, loaded.paused_until);
                    book.expire(now(cx));
                }
                self.screen.notice = loaded.set_aside.map(Notice::SetAside);
                self.listen(cx);
                self.settle(cx);
                if complete {
                    let sweep = store::sweep(Arc::clone(&self.book), cx.service::<FsV1>(), now(cx));
                    cx.run(sweep, |_| Act::Checked(Vec::new()));
                }
            }
            Err(failure) => {
                eprintln!("the history file could not be opened: {}", failure.code);
                lock(&self.book).loaded = true;
                self.screen.notice = Some(Notice::NotOpened);
                self.listen(cx);
            }
        }
    }

    fn copy(&mut self, id: String, form: Form, cx: &mut Cx<Act>) {
        let copy = copy_out(Arc::clone(&self.book), services(cx), id.clone(), form, false, now(cx));
        cx.run(async move { copy.await.map(|()| Put { id, pasted: None }) }, Act::Put);
    }

    fn paste(&mut self, id: String, ask: Ask, cx: &mut Cx<Act>) {
        let target = Target { terminal: self.terminal, now: now(cx) };
        let paste = cx.service::<PasteV1>();
        cx.run(put(Arc::clone(&self.book), services(cx), paste, id, ask, target), Act::Put);
    }

    fn copied(&mut self, done: Result<Put, Failure>, cx: &mut Cx<Act>) {
        match done {
            Ok(put) => {
                if put.pasted.is_none() {
                    self.screen.notice = Some(Notice::Copied);
                }
                card::copied(&lock(&self.book), &put, cx);
                self.settle(cx);
            }
            Err(failure) => {
                self.screen.notice = Some(if failure.is(Failure::NOT_FOUND) { Notice::Missing } else { Notice::NotCopied });
            }
        }
    }

    fn pause(&mut self, paused: bool, cx: &mut Cx<Act>) {
        {
            let mut book = lock(&self.book);
            if paused {
                book.pause(None, now(cx));
            } else {
                book.resume();
            }
        }
        self.settle(cx);
    }

    fn due(&mut self, id: &str, cx: &mut Cx<Act>) {
        let at = now(cx);
        match id {
            FORGET_TIMER if std::mem::take(&mut self.cleared) => {
                if lock(&self.book).forget_cleared(at) {
                    cx.hide_trail(CARD);
                    self.settle(cx);
                }
            }
            EXPIRE_TIMER => {
                self.armed = None;
                lock(&self.book).expire(at);
                self.settle(cx);
            }
            UNDO_TIMER => {
                lock(&self.book).settle_undo(at);
                self.save(cx);
            }
            _ => {}
        }
    }

    fn remove(&mut self, id: String, cx: &mut Cx<Act>) {
        let at = now(cx);
        if lock(&self.book).remove(std::slice::from_ref(&id), at) == 0 {
            return;
        }
        if self.screen.open.as_ref() == Some(&id) {
            self.screen.open = None;
        }
        let timer = cx.service::<TimerV1>();
        let request = At { id: UNDO_TIMER.to_owned(), at_ms: at + UNDO_MS + 1, notice: None };
        cx.send(async move { timer.at(Default::default(), request).await });
        self.settle(cx);
    }
}

impl Plugin for History {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        page::page(self, surface.point == Point::Window, env)
    }

    fn rows(&self, surface: &Surface, list: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
        if list == LIST { page::rows(self, surface.point == Point::Window, env, from, to) } else { Vec::new() }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.configure(cx);
        let server = Server { book: Arc::clone(&self.book), services: services(cx), handle: cx.handle() };
        cx.provide::<HistoryV1>(Arc::new(server));
        cx.watch(TimerV1::due(), (), Act::Due);
        self.follow(cx);
        self.open(cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Search => self.screen.query = cx.value().unwrap_or_default(),
            Act::Filter => self.screen.filter = cx.value().unwrap_or_default(),
            Act::Copy(id) => self.copy(id, Form::Original, cx),
            Act::Paste(id, ask) => self.paste(id, ask, cx),
            Act::CopyPlain(id) => self.copy(id, Form::Plain, cx),
            Act::CopyPath(id) => self.copy(id, Form::Path, cx),
            Act::Favorite(id) => {
                let on = lock(&self.book).find(&id).is_some_and(|item| item.favorite);
                lock(&self.book).set_favorite(std::slice::from_ref(&id), !on);
                self.settle(cx);
            }
            Act::Remove(id) => self.remove(id, cx),
            Act::Undo => {
                let at = now(cx);
                lock(&self.book).restore(at);
                self.settle(cx);
            }
            Act::Clear => {
                lock(&self.book).clear();
                self.screen.open = None;
                cx.hide_trail(CARD);
                self.settle(cx);
            }
            Act::Show(id) => {
                self.screen.open = Some(id);
                self.screen.notice = None;
            }
            Act::Back => self.screen.open = None,
            Act::Note(id) => {
                let written: String = cx.value().unwrap_or_default();
                lock(&self.book).set_note(&id, &written);
                self.settle(cx);
            }
            Act::Pause => self.pause(true, cx),
            Act::Resume => self.pause(false, cx),
            Act::Loaded(loaded) => self.loaded(loaded, cx),
            Act::Changed(change) => {
                self.queue.push_back(change);
                self.advance(cx);
            }
            Act::Taken(taken) => self.taken(*taken, cx),
            Act::Due(due) => self.due(&due.id, cx),
            Act::Put(done) => self.copied(done, cx),
            Act::Front(front) => {
                if let Some(app) = front.filter(|app| !app.own) {
                    self.terminal = is_terminal(&app.file);
                }
            }
            Act::Wrote(Ok(())) => {
                if self.screen.notice == Some(Notice::NotWritten) {
                    self.screen.notice = None;
                }
            }
            Act::Wrote(Err(failure)) => {
                eprintln!("the history could not be written: {}", failure.code);
                self.screen.notice = Some(Notice::NotWritten);
            }
            Act::Checked(found) => {
                let mut book = lock(&self.book);
                for (id, gone) in found {
                    if let Some(item) = book.items.iter_mut().find(|item| item.id == id) {
                        item.missing = gone;
                    }
                }
            }
            Act::Touched => self.settle(cx),
        }
    }

    fn visible(&mut self, _surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if !visible {
            self.screen = Screen::default();
            return;
        }
        let at = now(cx);
        let (loaded, expired, files) = {
            let mut book = lock(&self.book);
            let expired = book.expire(at);
            book.settle_undo(at);
            let files: Vec<(String, Vec<String>)> = book
                .items
                .iter()
                .filter_map(|item| {
                    let paths = item.files.as_ref()?;
                    let local = !paths.iter().any(|path| is_remote_path(path));
                    local.then(|| (item.id.clone(), paths.clone()))
                })
                .collect();
            (book.loaded, expired, files)
        };
        if !loaded {
            return;
        }
        self.open(cx);
        if expired > 0 {
            self.settle(cx);
        }
        if !files.is_empty() {
            cx.run(missing_files(cx.service::<FsV1>(), files), Act::Checked);
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.configure(cx);
        self.follow(cx);
        let (enabled, loaded) = {
            let mut book = lock(&self.book);
            if book.loaded {
                book.expire(now(cx));
            }
            (book.rules.enabled, book.loaded)
        };
        if !enabled {
            cx.hide_trail(CARD);
        }
        if loaded {
            self.settle(cx);
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command == "pause" {
            let paused = lock(&self.book).paused(now(cx));
            self.pause(!paused, cx);
        }
    }
}

fuyu_plugin::export!(History);
