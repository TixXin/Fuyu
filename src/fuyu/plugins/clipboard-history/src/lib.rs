pub mod book;
mod card;
pub mod command;
mod detail;
pub mod find;
pub mod intake;
pub mod item;
mod menu;
mod missing;
mod old;
mod page;
pub mod paste;
pub mod rules;
pub mod search;
pub mod secrets;
pub mod serve;
pub mod spell;
pub mod store;
mod thumbs;
pub mod widget;

use std::collections::VecDeque;
use std::sync::Arc;

use fuyu_contracts_clipboard::{Changed, HistoryV1, Kind};
use fuyu_contracts_island::{CloseWindow, IslandV1};
use fuyu_contracts_search::source::{Asked, Look, Run, SearchSourceV1};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Row, Surface, Texts};
use fuyu_system_base::blob::BlobV1;
use fuyu_system_base::timer::{After, At, Due, TimerV1, retry_after};
use fuyu_system_data::db::DbV1;
use fuyu_system_data::fs::FsV1;
use fuyu_system_data::text::TextV1;
use fuyu_system_image::image::ImageV1;
use fuyu_system_input::clipboard::{Change, ClipboardV1, Content, Watch};
use fuyu_system_input::paste::PasteV1;
use serde::{Deserialize, Serialize};

use crate::book::{Incoming, Shared, UNDO_MS, lock};
use crate::item::{Image, Source};
use crate::paste::{Ask, Put, put};
use crate::rules::Rules;
use crate::serve::{Form, Server, Services, copy_out, whole};
use crate::store::Loaded;

pub const SEARCH_INPUT: &str = "search";
pub const NOTE_INPUT: &str = "note";
pub const EDIT_INPUT: &str = "edit";
pub const LIST: &str = "items";
pub const CARD: &str = "copied";
pub const POPUP: &str = "popup";
pub const OTHER_DEVICE: &str = "fuyu:other-device";
pub const PLUGIN_ID: &str = "@fuyu/clipboard-history";

const FORGET_TIMER: &str = "forget";
const EXPIRE_TIMER: &str = "expire";
const UNDO_TIMER: &str = "undo";
const SAVE_TIMER: &str = "save";
const CLEARED_FOR_MS: u64 = 500;
const EDIT_BYTES: usize = 60_000;

#[derive(Default)]
pub struct Screen {
    pub query: String,
    pub filter: String,
    pub open: Option<String>,
    pub notice: Option<Notice>,
    pub peek: Option<String>,
    pub editing: Option<Editing>,
    pub annotating: bool,
}

pub struct Editing {
    pub id: String,
    pub from: String,
    pub draft: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    TooLarge,
    Copied,
    Missing,
    NotCopied,
    NotRead,
    NotOpened,
    TooLong,
    Blank,
    SetAside(String),
    OldUnread,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    pub seen: u64,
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
    armed: Option<i64>,
    #[serde(skip)]
    shrinking: bool,
    #[serde(skip)]
    tried: Vec<(String, i64)>,
    #[serde(skip)]
    looking: Option<Look>,
    #[serde(skip)]
    picking: Option<Run>,
    #[serde(skip)]
    pub failures: u32,
    #[serde(skip)]
    brought: bool,
    #[serde(skip)]
    afresh: bool,
    #[serde(skip)]
    spelling: bool,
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
    Annotate(String),
    Edit(String),
    Draft,
    SaveEdit,
    CancelEdit,
    Peek,
    Gone,
    Save,
    Page,
    #[serde(skip)]
    Wanted,
    #[serde(skip)]
    Asked(Asked),
    #[serde(skip)]
    Picked(Run),
    #[serde(skip)]
    Opened(Result<(String, String), Failure>),
    Pause,
    Resume,
    #[serde(skip)]
    Loaded(Result<Loaded, Failure>),
    #[serde(skip)]
    OldRead(Result<Option<old::Found>, Failure>),
    #[serde(skip)]
    Changed(Change),
    #[serde(skip)]
    Taken(Box<Taken>),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Put(Result<Put, Failure>),
    #[serde(skip)]
    Wrote(Result<(), Failure>),
    #[serde(skip)]
    Checked(Vec<(String, bool)>),
    #[serde(skip)]
    Shrunk(String, i64, Result<Option<Image>, Failure>),
    #[serde(skip)]
    Touched,
    #[serde(skip)]
    Spelled,
}

pub struct Taken {
    seq: u64,
    source: Option<Source>,
    remote: bool,
    found: Result<Option<Incoming>, Failure>,
}

fn in_popup(cx: &Cx<Act>) -> bool {
    cx.surface().is_some_and(|surface| surface.point == Point::Window)
}

fn now(env: &Env) -> i64 {
    i64::try_from(env.now_ms()).unwrap_or(i64::MAX)
}

fn services(cx: &Cx<Act>) -> Services {
    Services { clipboard: cx.service::<ClipboardV1>(), db: cx.service::<DbV1>(), fs: cx.service::<FsV1>() }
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
                change.program.clone().map(|program| {
                    let name = Some(item::program_name(&program.path)).filter(|name| !name.is_empty());
                    Source { name: name.map_or(program.name, str::to_owned), path: program.path }
                })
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
                    self.shrink(cx);
                }
            }
            Ok(None) => self.done_with(taken.seq),
            Err(failure) => {
                eprintln!("a copy could not be read: {failure}");
                self.screen.notice = Some(if failure.is(Failure::TOO_LARGE) { Notice::TooLarge } else { Notice::NotRead });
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
                    book.imported = loaded.imported;
                    book.room = loaded.room;
                    book.load(loaded.items, loaded.paused_until);
                    book.expire(now(cx));
                }
                self.screen.notice = loaded.set_aside.map(Notice::SetAside);
                self.listen(cx);
                self.settle(cx);
                if let Some(look) = self.looking.take() {
                    self.look(look, cx);
                }
                if let Some(run) = self.picking.take() {
                    self.picked(run, cx);
                }
                let days = lock(&self.book).rules.retention_days;
                let old = store::drop_old_copies(cx.service::<FsV1>(), days, now(cx));
                cx.run(old, |_| Act::Checked(Vec::new()));
                if complete && loaded.imported {
                    let sweep = store::sweep(Arc::clone(&self.book), cx.service::<FsV1>(), now(cx));
                    cx.run(sweep, |_| Act::Checked(Vec::new()));
                }
                self.import(cx);
            }
            Err(failure) => {
                eprintln!("the history file could not be opened: {}", failure.code);
                lock(&self.book).loaded = true;
                self.screen.notice = Some(Notice::NotOpened);
                self.listen(cx);
            }
        }
    }

    fn look(&mut self, look: Look, cx: &mut Cx<Act>) {
        if !lock(&self.book).loaded {
            self.looking = Some(look);
            return;
        }
        let (book, text, at) = (Arc::clone(&self.book), cx.service::<TextV1>(), now(cx));
        let service = cx.service::<SearchSourceV1>();
        cx.send(async move { service.answer(Default::default(), search::look(book, text, look, at).await).await.map(drop) });
    }

    fn spell(&mut self, cx: &mut Cx<Act>) {
        if !self.spelling && spell::needs(&self.screen.query) {
            self.spelling = true;
            cx.run(spell::spell(Arc::clone(&self.book), cx.service::<TextV1>()), |()| Act::Spelled);
        }
    }

    fn picked(&mut self, run: Run, cx: &mut Cx<Act>) {
        if !lock(&self.book).loaded {
            self.picking = Some(run);
            return;
        }
        if lock(&self.book).find(&run.item).is_none() {
            let gone = cx.t("search.gone").to_owned();
            let report = search::report(run.run, Some(gone), cx);
            cx.send(async move {
                report.await;
                Ok::<(), Failure>(())
            });
            return;
        }
        let id = run.item.clone();
        let copy = copy_out(Arc::clone(&self.book), services(cx), id.clone(), Form::Original, false, now(cx));
        let told = search::report(run.run, None, cx);
        cx.run(
            async move {
                copy.await?;
                told.await;
                Ok(Put { id, pasted: None, enter: false, close: false })
            },
            Act::Put,
        );
    }

    fn copy(&mut self, id: String, form: Form, cx: &mut Cx<Act>) {
        let copy = copy_out(Arc::clone(&self.book), services(cx), id.clone(), form, false, now(cx));
        let close = in_popup(cx);
        cx.run(async move { copy.await.map(|()| Put { id, pasted: None, enter: false, close }) }, Act::Put);
    }

    fn paste(&mut self, id: String, ask: Ask, cx: &mut Cx<Act>) {
        let at = now(cx);
        let paste = cx.service::<PasteV1>();
        let close = in_popup(cx) && !lock(&self.book).rules.auto_paste;
        let put = put(Arc::clone(&self.book), services(cx), paste, id, ask, at);
        cx.run(async move { put.await.map(|put| Put { close, ..put }) }, Act::Put);
    }

    fn copied(&mut self, done: Result<Put, Failure>, cx: &mut Cx<Act>) {
        if done.as_ref().is_ok_and(|put| put.close) {
            let island = cx.service::<IslandV1>();
            let request = CloseWindow { window: POPUP.to_owned() };
            cx.send(async move { island.close_window(Default::default(), request).await });
        }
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
            SAVE_TIMER => self.save(cx),
            UNDO_TIMER => {
                lock(&self.book).settle_undo(at);
                self.save(cx);
            }
            _ => {}
        }
    }

    fn show(&mut self, id: String, annotating: bool) {
        self.screen.open = Some(id);
        self.screen.annotating = annotating;
        self.screen.editing = None;
        self.screen.peek = None;
        self.screen.notice = None;
    }

    fn edit(&mut self, id: String, cx: &mut Cx<Act>) {
        let found = lock(&self.book)
            .find(&id)
            .filter(|item| item.kind == Kind::Text && !item.masked)
            .map(|item| (item.long, item.text.clone().unwrap_or_default()));
        let Some((long, text)) = found else {
            return;
        };
        self.show(id.clone(), false);
        if !long {
            self.editor(id, text);
            return;
        }
        let book = Arc::clone(&self.book);
        let db = cx.service::<DbV1>();
        cx.run(
            async move { whole(&book, &*db, &id).await.map(|(_, text, _)| (id, text.unwrap_or_default())) },
            Act::Opened,
        );
    }

    fn editor(&mut self, id: String, text: String) {
        if self.screen.open.as_ref() != Some(&id) {
            return;
        }
        if text.len() > EDIT_BYTES {
            self.screen.notice = Some(Notice::TooLong);
            return;
        }
        self.screen.editing = Some(Editing { id, from: text.clone(), draft: text });
    }

    fn save_edit(&mut self, cx: &mut Cx<Act>) {
        let Some(editing) = self.screen.editing.take() else {
            return;
        };
        let text = cx.value().unwrap_or_else(|| editing.draft.clone());
        if text.trim().is_empty() {
            self.screen.notice = Some(Notice::Blank);
            self.screen.editing = Some(Editing { draft: text, ..editing });
            return;
        }
        self.screen.notice = None;
        if text == editing.from {
            return;
        }
        let hash = intake::text_hash(&text);
        if !lock(&self.book).edit(&editing.id, &text, hash, now(cx)) {
            self.screen.notice = Some(Notice::Missing);
            return;
        }
        self.settle(cx);
    }

    fn shrink(&mut self, cx: &mut Cx<Act>) {
        if self.shrinking {
            return;
        }
        let next = {
            let book = lock(&self.book);
            self.tried.retain(|(id, _)| book.find(id).is_some());
            thumbs::next(&book, &self.tried).filter(|_| book.loaded)
        };
        if let Some(wanted) = next {
            self.shrinking = true;
            let (id, copied_at) = (wanted.id.clone(), wanted.copied_at);
            let make = thumbs::make(cx.service::<ImageV1>(), cx.service::<FsV1>(), wanted);
            cx.run(make, move |made| Act::Shrunk(id, copied_at, made));
        }
    }

    fn shrunk(&mut self, id: &str, copied_at: i64, made: Result<Option<Image>, Failure>, cx: &mut Cx<Act>) {
        self.shrinking = false;
        self.tried.push((id.to_owned(), copied_at));
        if let Ok(Some(image)) = made {
            lock(&self.book).show_file(id, copied_at, image);
            self.save(cx);
        }
        self.shrink(cx);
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
        match surface.point {
            Point::Widget => widget::widget(self, env.frame().height, env),
            point => page::page(self, point == Point::Window, env),
        }
    }

    fn rows(&self, surface: &Surface, list: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
        if list == LIST { page::rows(self, surface.point == Point::Window, env, from, to) } else { Vec::new() }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.configure(cx);
        let server = Server { book: Arc::clone(&self.book), services: services(cx), handle: cx.handle() };
        cx.provide::<HistoryV1>(Arc::new(server));
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(SearchSourceV1::wanted(), (), |()| Act::Wanted);
        cx.watch(SearchSourceV1::asked(), (), Act::Asked);
        cx.watch(SearchSourceV1::run(), (), Act::Picked);
        search::register(cx);
        self.open(cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Wanted => search::register(cx),
            Act::Asked(Asked::Look(look)) if look.is_for(search::ME, search::SOURCE) => self.look(look, cx),
            Act::Asked(_) => {}
            Act::Picked(run) if run.is_for(search::ME, search::SOURCE) => self.picked(run, cx),
            Act::Picked(_) => {}
            Act::Search => {
                self.screen.query = cx.value().unwrap_or_default();
                self.spell(cx);
            }
            Act::Spelled => self.spelling = false,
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
            Act::Show(id) => self.show(id, false),
            Act::Annotate(id) => self.show(id, true),
            Act::Back => {
                self.screen.open = None;
                self.screen.editing = None;
            }
            Act::Edit(id) => self.edit(id, cx),
            Act::Opened(Ok((id, text))) => self.editor(id, text),
            Act::Opened(Err(_)) => self.screen.notice = Some(Notice::Missing),
            Act::Draft => {
                if let (Some(editing), Some(text)) = (&mut self.screen.editing, cx.value()) {
                    editing.draft = text;
                }
            }
            Act::SaveEdit => self.save_edit(cx),
            Act::CancelEdit => self.screen.editing = None,
            Act::Peek => {
                let on = cx.value::<bool>().unwrap_or(false);
                self.screen.peek = cx.row().filter(|_| on).map(str::to_owned);
            }
            Act::Gone => {
                lock(&self.book).settle_undo(i64::MAX);
                self.save(cx);
            }
            Act::Save => self.save(cx),
            Act::Page => widget::open_page(cx),
            Act::Note(id) => {
                let written: String = cx.value().unwrap_or_default();
                lock(&self.book).set_note(&id, &written);
                self.settle(cx);
            }
            Act::Pause => self.pause(true, cx),
            Act::Resume => self.pause(false, cx),
            Act::Loaded(loaded) => self.loaded(loaded, cx),
            Act::OldRead(found) => self.old_read(found, cx),
            Act::Changed(change) => {
                self.queue.push_back(change);
                self.advance(cx);
            }
            Act::Taken(taken) => self.taken(*taken, cx),
            Act::Due(due) => self.due(&due.id, cx),
            Act::Put(done) => self.copied(done, cx),
            Act::Wrote(Ok(())) => {
                self.failures = 0;
                self.start_afresh(cx);
            }
            Act::Wrote(Err(failure)) => {
                eprintln!("the history could not be written: {}", failure.code);
                self.failures = self.failures.saturating_add(1);
                let after = After { id: SAVE_TIMER.to_owned(), millis: retry_after(self.failures), notice: None };
                let timer = cx.service::<TimerV1>();
                cx.send(async move { timer.after(Default::default(), after).await });
                self.start_afresh(cx);
            }
            Act::Checked(found) => {
                let mut book = lock(&self.book);
                for (id, gone) in found {
                    if let Some(item) = book.items.iter_mut().find(|item| item.id == id) {
                        item.missing = gone;
                    }
                }
            }
            Act::Shrunk(id, copied_at, made) => self.shrunk(&id, copied_at, made, cx),
            Act::Touched => self.settle(cx),
        }
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if !visible {
            match surface.point {
                Point::Widget => self.screen.notice = None,
                _ => self.screen = Screen::default(),
            }
            return;
        }
        let at = now(cx);
        let (loaded, expired, files) = {
            let mut book = lock(&self.book);
            let expired = book.expire(at);
            book.settle_undo(at);
            let files = missing::to_check(&book);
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
            cx.run(missing::look(cx.service::<FsV1>(), files), Act::Checked);
        }
        self.shrink(cx);
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.configure(cx);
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

    fn stop(&mut self, cx: &mut Cx<Act>) {
        self.save(cx);
    }
}

fuyu_plugin::export!(History);
