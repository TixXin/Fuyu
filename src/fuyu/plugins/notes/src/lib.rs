pub mod book;
pub mod day;
pub mod note;
pub mod old;
mod page;
mod picture;
mod search;
mod serve;
pub mod shots;
mod synced;
pub mod store;
pub mod title;

use std::sync::Arc;

use fuyu_contracts_ai::ai::AiV1;
use fuyu_contracts_capture::actions::{Run as Press, ScreenshotActionsV1};
use fuyu_contracts_planner::notes::{Changed, NotesV1};
use fuyu_contracts_search::source::{Ran, Run, SearchSourceV1, Source};
use fuyu_contracts_sync::data::{Asked, NOTES, Offer, SyncDataV1};
use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Row, Surface, Texts};
use fuyu_system_base::blob::BlobV1;
use fuyu_system_base::timer::{After, At, Due, Now, TimerV1, retry_after};
use fuyu_system_data::db::DbV1;
use fuyu_system_data::fs::{At as Place, FsV1};
use fuyu_system_image::image::ImageV1;
use serde::{Deserialize, Serialize};

use crate::book::{Key, Shared, lock};
use crate::note::{Note, TEMPLATE_CHARS, image_line, image_paths, with_line, without_images};
use crate::picture::Keeper;
use crate::search::{Names, Sent};
use crate::serve::Server;
use crate::shots::Shots;
use crate::store::Loaded;

const DAY_TIMER: &str = "day";
const TOLD_TIMER: &str = "told";
const RETRY_TIMER: &str = "retry";
const QUIET_MS: u64 = 1_500;
const RETRY_MS: u64 = 60_000;
const STOP_TURNS: usize = 4;
const MINUTE_MS: i64 = 60_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Open {
    pub id: String,
    pub daily: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    Read,
    Write,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Notes {
    pub open: Option<Open>,
    #[serde(skip)]
    pub book: Shared,
    #[serde(skip)]
    pub removed: Option<Note>,
    #[serde(skip)]
    pub trouble: Option<Trouble>,
    #[serde(skip)]
    pub set_aside: Option<String>,
    #[serde(skip)]
    pub old_unread: bool,
    #[serde(skip)]
    today_asked: bool,
    #[serde(skip)]
    writing: bool,
    #[serde(skip)]
    waiting: bool,
    #[serde(skip)]
    failures: u32,
    #[serde(skip)]
    pub titling: Option<String>,
    #[serde(skip)]
    pub title_problem: Option<(String, &'static str)>,
    #[serde(skip)]
    pub titled: u32,
    #[serde(skip)]
    pub keeping: u32,
    #[serde(skip)]
    pub picture_problem: Option<(String, &'static str)>,
    #[serde(skip)]
    picking: Option<Run>,
    #[serde(skip)]
    listed: Option<Sent>,
    #[serde(skip)]
    listing: bool,
    #[serde(skip)]
    relist: bool,
    #[serde(skip)]
    stamp: u64,
    #[serde(skip)]
    brought: bool,
    #[serde(skip)]
    afresh: bool,
    #[serde(skip)]
    shots: Shots,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    #[serde(skip)]
    Synced(Box<Asked>),
    #[serde(skip)]
    Offer,
    Today,
    New,
    Open(String),
    Back,
    Pin(String),
    Delete(String),
    Restore,
    Forget,
    Title { id: String, daily: Option<String> },
    Body { id: String, daily: Option<String>, seen: usize },
    RemovePicture { id: String, path: String },
    Pasted(Open),
    Suggest(String),
    Save,
    #[serde(skip)]
    Kept(Open, Vec<String>, bool),
    #[serde(skip)]
    Titled(String, Result<String, Failure>),
    #[serde(skip)]
    Loaded(Result<Loaded, Failure>),
    #[serde(skip)]
    Wrote(Result<(), Failure>, Vec<Key>),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Clock(Now),
    #[serde(skip)]
    Outside,
    #[serde(skip)]
    Wanted,
    #[serde(skip)]
    Picked(Run),
    #[serde(skip)]
    Listed(Result<Sent, Failure>),
    #[serde(skip)]
    OldRead(Result<Option<old::Old>, Failure>),
    #[serde(skip)]
    ButtonWanted,
    #[serde(skip)]
    Shot(Press),
    #[serde(skip)]
    ShotKept(u64, Result<(), Failure>),
}

fn now(cx: &Cx<Act>) -> i64 {
    i64::try_from(cx.now_ms()).unwrap_or(0)
}

fn offer(cx: &mut Cx<Act>) {
    let sync = cx.service::<SyncDataV1>();
    let store = Offer { store: NOTES.to_owned() };
    cx.send(async move { sync.offer(Caller::default(), store).await.map(drop) });
}

fn timer_after(cx: &mut Cx<Act>, id: &str, millis: u64) {
    let timer = cx.service::<TimerV1>();
    let request = After { id: id.to_owned(), millis, notice: None };
    cx.send(async move { timer.after(Caller::default(), request).await });
}

impl Notes {
    fn configure(&mut self, cx: &Cx<Act>) {
        let mut book = lock(&self.book);
        book.template = cx.setting::<String>("noteTemplate").chars().take(TEMPLATE_CHARS).collect();
        book.clock.start_hour = cx.setting::<u8>("dayStartHour").min(6);
        cx.data_dir().clone_into(&mut book.data_dir);
    }

    fn load(&mut self, cx: &mut Cx<Act>) {
        let wanted = {
            let mut book = lock(&self.book);
            let wanted = !book.reading && book.db.is_none();
            book.reading |= wanted;
            wanted
        };
        if wanted {
            cx.run(store::open(cx.service::<DbV1>()), Act::Loaded);
        }
    }

    fn loaded(&mut self, loaded: Result<Loaded, Failure>, cx: &mut Cx<Act>) {
        lock(&self.book).reading = false;
        let today_asked = std::mem::take(&mut self.today_asked);
        match loaded {
            Ok(loaded) => {
                self.trouble = None;
                self.set_aside = loaded.set_aside;
                {
                    let mut book = lock(&self.book);
                    book.db = Some(loaded.db);
                    book.notes = loaded.notes;
                    book.frozen = loaded.frozen;
                    book.gone = loaded.gone;
                    book.starter = loaded.starter;
                    book.imported = loaded.imported;
                    book.expire_gone(now(cx));
                }
                self.tick(cx);
                self.arm(cx);
                self.settle(cx);
                self.list(cx);
                self.import(cx);
                if today_asked {
                    self.user(Act::Today, cx);
                }
                if let Some(run) = self.picking.take() {
                    self.picked(run, cx);
                }
                self.shots_can_go(cx);
            }
            Err(failure) => {
                eprintln!("the notes file could not be opened: {failure}");
                self.trouble = Some(Trouble::Read);
                timer_after(cx, RETRY_TIMER, RETRY_MS);
                self.shots_cannot_go(cx);
            }
        }
    }

    fn arm(&self, cx: &mut Cx<Act>) {
        let at = now(cx);
        let next = lock(&self.book).clock.next_day_ms(at);
        let timer = cx.service::<TimerV1>();
        let request = At { id: DAY_TIMER.to_owned(), at_ms: next, notice: None };
        cx.send(async move { timer.at(Caller::default(), request).await });
    }

    fn tick(&mut self, cx: &mut Cx<Act>) {
        let at = now(cx);
        let changed = {
            let mut book = lock(&self.book);
            if book.db.is_none() {
                return;
            }
            let changed = book.roll(at);
            if let Some(open) = &mut self.open {
                let today = book.today(at);
                let stale = open.daily.as_ref().is_some_and(|date| *date != today) && book.find(&open.id).is_none();
                if stale {
                    *open = Open { id: book.daily_id(&today), daily: Some(today) };
                }
            }
            changed
        };
        if changed {
            self.arm(cx);
        }
    }

    fn flush(&mut self, cx: &mut Cx<Act>) {
        if !self.writing && !self.waiting {
            self.save(1, cx);
        }
    }

    fn save(&mut self, turns: usize, cx: &mut Cx<Act>) {
        let (db, keys, statements) = {
            let mut book = lock(&self.book);
            let Some(db) = book.db else {
                return;
            };
            if book.dirty.is_empty() {
                return;
            }
            let (keys, statements) = store::next(&mut book, turns);
            (db, keys, statements)
        };
        self.writing = true;
        cx.run(store::write(cx.service::<DbV1>(), db, statements), move |result| Act::Wrote(result, keys));
    }

    fn settle(&mut self, cx: &mut Cx<Act>) {
        let (told, stamp) = {
            let book = lock(&self.book);
            (!book.told.is_empty(), book.stamp)
        };
        if told || stamp != self.stamp {
            self.stamp = stamp;
            timer_after(cx, TOLD_TIMER, QUIET_MS);
        }
        self.flush(cx);
    }

    fn list(&mut self, cx: &mut Cx<Act>) {
        if self.listing {
            self.relist = true;
            return;
        }
        let names = Names {
            untitled: cx.t("page.untitled").to_owned(),
            pictures: cx.t("search.pictures").to_owned(),
        };
        if lock(&self.book).db.is_none() {
            return;
        }
        let shown = search::Shown { book: Arc::clone(&self.book), names, now: now(cx) };
        let source = Source {
            id: search::SOURCE.into(),
            title: cx.t("search.title").to_owned(),
            icon: search::ICON.into(),
            order: 150,
            ..Source::default()
        };
        self.listing = true;
        let service = cx.service::<SearchSourceV1>();
        cx.run(search::sync(service, source, shown, self.listed.take(), cx.service::<TimerV1>()), Act::Listed);
    }

    fn picked(&mut self, run: Run, cx: &mut Cx<Act>) {
        if lock(&self.book).db.is_none() {
            self.picking = Some(run);
            return;
        }
        self.tick(cx);
        let found = lock(&self.book).find(&run.item).map(|note| note.daily_date.clone());
        let mut ran = Ran { run: run.run, ..Ran::default() };
        match found {
            Some(daily) => {
                self.leave(cx);
                self.open = Some(Open { id: run.item, daily });
                "main".clone_into(&mut ran.page);
                self.settle(cx);
            }
            None => ran.problem = Some(cx.t("search.gone").to_owned()),
        }
        let service = cx.service::<SearchSourceV1>();
        cx.send(async move { service.ran(Caller::default(), ran).await.map(drop) });
    }

    fn suggest(&mut self, id: String, cx: &mut Cx<Act>) {
        if self.titling.is_some() {
            return;
        }
        let body = lock(&self.book).find(&id).map(|note| without_images(&note.content)).unwrap_or_default();
        if body.is_empty() {
            return;
        }
        self.titling = Some(id.clone());
        self.title_problem = None;
        cx.run(title::suggest(cx.service::<AiV1>(), body), move |result| Act::Titled(id, result));
    }

    fn suggested(&mut self, id: String, result: Result<String, Failure>, cx: &mut Cx<Act>) {
        self.titling = None;
        match result {
            Ok(title) => {
                let at = now(cx);
                let mut book = lock(&self.book);
                if !title.is_empty() && book.find(&id).is_some() {
                    book.edit_title(&id, None, &title, at);
                    self.titled += 1;
                }
            }
            Err(failure) => self.title_problem = Some((id, title::problem(&failure))),
        }
        self.settle(cx);
    }

    fn keeper(&self, cx: &Cx<Act>) -> Keeper {
        Keeper { book: Arc::clone(&self.book), image: cx.service::<ImageV1>(), fs: cx.service::<FsV1>() }
    }

    fn server(&self, cx: &Cx<Act>) -> Server {
        Server {
            book: Arc::clone(&self.book),
            timer: cx.service::<TimerV1>(),
            keeper: self.keeper(cx),
            handle: cx.handle(),
        }
    }

    fn pasted(&mut self, open: Open, cx: &mut Cx<Act>) {
        let ids = cx.value::<Vec<u64>>().unwrap_or_default();
        if ids.is_empty() {
            return;
        }
        self.keeping += 1;
        self.picture_problem = None;
        let kept = self.keeper(cx).keep_all(cx.service::<BlobV1>(), ids, now(cx));
        cx.run(kept, move |(paths, failed)| Act::Kept(open, paths, failed));
    }

    fn kept(&mut self, open: Open, paths: Vec<String>, failed: bool, cx: &mut Cx<Act>) {
        self.keeping = self.keeping.saturating_sub(1);
        if failed {
            self.picture_problem = Some((open.id.clone(), "editor.imageFailed"));
        }
        let at = now(cx);
        let label = cx.t("editor.picture").to_owned();
        let before = lock(&self.book).text_of(&open.id, open.daily.as_deref());
        let (mut placed, mut unused) = (Vec::new(), Vec::new());
        for path in paths {
            let line = image_line(&label, &path, &label);
            if let Some(note) = self.removed.as_mut().filter(|note| note.id == open.id) {
                note.content = with_line(&note.content, &line);
            } else if lock(&self.book).place(&open.id, open.daily.as_deref(), &line, at) {
                placed.push(line);
            } else {
                unused.push(path);
            }
        }
        if !unused.is_empty() {
            self.picture_problem = Some((open.id.clone(), "editor.imageFull"));
            self.trash(&unused, cx);
        }
        if !placed.is_empty() {
            let start = if before.is_empty() || before.ends_with('\n') { "" } else { "\n" };
            let key = page::body_key(&lock(&self.book), &open.id);
            cx.edit(&Surface::page("main"), &key, Edit::Insert(format!("{start}{}\n", placed.join("\n"))));
        }
        self.settle(cx);
    }

    fn leave(&mut self, cx: &Cx<Act>) {
        self.title_problem = None;
        self.picture_problem = None;
        if let Some(open) = self.open.take() {
            let mut book = lock(&self.book);
            book.closed(&open.id);
            let existed = book.find(&open.id).is_some();
            book.settle(&open.id, now(cx));
            if existed && book.find(&open.id).is_none() {
                book.gone.remove(&open.id);
            }
        }
    }

    fn today(&mut self, cx: &Cx<Act>) {
        self.leave(cx);
        let book = lock(&self.book);
        let today = book.today(now(cx));
        self.open = Some(Open { id: book.daily_id(&today), daily: Some(today) });
    }

    fn trash(&self, paths: &[String], cx: &mut Cx<Act>) {
        let unused = lock(&self.book).unused_images(paths, self.removed.as_ref());
        for path in unused {
            let fs = cx.service::<FsV1>();
            cx.send(async move { fs.trash(Caller::default(), Place { path }).await });
        }
    }

    fn forget(&mut self, cx: &mut Cx<Act>) {
        if let Some(removed) = self.removed.take() {
            self.trash(&image_paths(&removed.content), cx);
        }
    }

    fn delete(&mut self, id: &str, cx: &mut Cx<Act>) {
        if self.open.as_ref().is_some_and(|open| open.id == id) {
            self.open = None;
        }
        let at = now(cx);
        let note = lock(&self.book).delete(id, at);
        if let Some(note) = note
            && let Some(before) = self.removed.replace(note)
        {
            self.trash(&image_paths(&before.content), cx);
        }
    }

    fn due(&mut self, id: &str, cx: &mut Cx<Act>) {
        match id {
            DAY_TIMER => {
                self.tick(cx);
                self.arm(cx);
                self.settle(cx);
            }
            TOLD_TIMER => {
                let dates: Vec<String> = std::mem::take(&mut lock(&self.book).told).into_iter().collect();
                let today = lock(&self.book).today(now(cx));
                if dates.contains(&today) {
                    let sync = cx.service::<SyncDataV1>();
                    let store = Offer { store: NOTES.to_owned() };
                    cx.send(async move { sync.changed(Caller::default(), store).await.map(drop) });
                }
                if !dates.is_empty() {
                    cx.publish(NotesV1::changed(), &Changed { dates });
                }
                self.list(cx);
                self.start_afresh(cx);
            }
            RETRY_TIMER => self.again(cx),
            _ => {}
        }
    }

    fn again(&mut self, cx: &mut Cx<Act>) {
        self.waiting = false;
        self.load(cx);
        self.flush(cx);
    }

    fn user(&mut self, act: Act, cx: &mut Cx<Act>) {
        if lock(&self.book).db.is_none() {
            return;
        }
        self.tick(cx);
        let at = now(cx);
        match act {
            Act::Today => self.today(cx),
            Act::New => {
                self.leave(cx);
                let id = lock(&self.book).new_id(at);
                self.open = Some(Open { id, daily: None });
            }
            Act::Open(id) => {
                self.leave(cx);
                let daily = lock(&self.book).find(&id).map(|note| note.daily_date.clone());
                if let Some(daily) = daily {
                    self.open = Some(Open { id, daily });
                }
            }
            Act::Back => self.leave(cx),
            Act::Pin(id) => lock(&self.book).pin(&id),
            Act::Delete(id) => self.delete(&id, cx),
            Act::Restore => {
                if let Some(note) = self.removed.take() {
                    lock(&self.book).restore(note);
                }
            }
            Act::Forget => self.forget(cx),
            Act::Title { id, daily } => {
                let value = cx.value::<String>().unwrap_or_default();
                match self.removed.as_mut().filter(|note| note.id == id) {
                    Some(note) => note.title = (!value.trim().is_empty()).then_some(value),
                    None => lock(&self.book).edit_title(&id, daily.as_deref(), &value, at),
                }
            }
            Act::Body { id, daily, seen } => {
                let Some(value) = cx.value::<String>() else {
                    return;
                };
                match self.removed.as_mut().filter(|note| note.id == id) {
                    Some(note) => note.content = value,
                    None => lock(&self.book).edit_body(&id, daily.as_deref(), seen, &value, at),
                }
            }
            Act::Suggest(id) => self.suggest(id, cx),
            Act::Pasted(open) => self.pasted(open, cx),
            Act::RemovePicture { id, path } => {
                lock(&self.book).remove_picture(&id, &path, at);
                self.trash(&[path], cx);
            }
            _ => {}
        }
        self.settle(cx);
    }
}

impl Plugin for Notes {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        page::page(self, env)
    }

    fn rows(&self, _surface: &Surface, list: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
        if list == page::LIST { page::rows(self, env, from, to) } else { Vec::new() }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.configure(cx);
        let local = i64::try_from(cx.local_ms()).unwrap_or(0);
        lock(&self.book).clock.offset_minutes = i32::try_from((local - now(cx)) / MINUTE_MS).unwrap_or(0);
        cx.provide::<NotesV1>(Arc::new(self.server(cx)));
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(TimerV1::clock(), (), Act::Clock);
        cx.watch(SyncDataV1::asked(), (), |asked| Act::Synced(Box::new(asked)));
        cx.watch(SyncDataV1::wanted(), (), |()| Act::Offer);
        offer(cx);
        cx.watch(SearchSourceV1::wanted(), (), |()| Act::Wanted);
        cx.watch(SearchSourceV1::run(), (), Act::Picked);
        cx.watch(ScreenshotActionsV1::wanted(), (), |()| Act::ButtonWanted);
        cx.watch(ScreenshotActionsV1::run(), (), Act::Shot);
        self.offer_button(cx);
        self.load(cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Loaded(loaded) => self.loaded(loaded, cx),
            Act::Synced(asked) => self.synced(*asked, cx),
            Act::Offer => offer(cx),
            Act::Wrote(result, keys) => {
                self.writing = false;
                match result {
                    Ok(()) => {
                        self.trouble = None;
                        self.failures = 0;
                        self.flush(cx);
                    }
                    Err(failure) => {
                        eprintln!("the notes file could not be written: {failure}");
                        lock(&self.book).dirty.extend(keys);
                        self.trouble = Some(Trouble::Write);
                        self.waiting = true;
                        self.failures = self.failures.saturating_add(1);
                        timer_after(cx, RETRY_TIMER, retry_after(self.failures));
                    }
                }
                self.start_afresh(cx);
            }
            Act::Due(due) => self.due(&due.id, cx),
            Act::Clock(clock) => {
                lock(&self.book).clock.offset_minutes = clock.utc_offset_minutes;
                self.tick(cx);
                self.arm(cx);
                self.settle(cx);
            }
            Act::Kept(open, paths, failed) => self.kept(open, paths, failed, cx),
            Act::Titled(id, result) => self.suggested(id, result, cx),
            Act::Wanted => {
                self.listed = None;
                self.list(cx);
            }
            Act::Picked(run) if run.is_for(search::ME, search::SOURCE) => self.picked(run, cx),
            Act::Picked(_) => {}
            Act::Listed(result) => {
                self.listing = false;
                match result {
                    Ok(sent) => self.listed = Some(sent),
                    Err(failure) => eprintln!("the search did not take the notes: {}", failure.code),
                }
                if std::mem::take(&mut self.relist) {
                    self.list(cx);
                }
            }
            Act::Outside => {
                self.arm(cx);
                self.settle(cx);
            }
            Act::OldRead(found) => self.old_read(found, cx),
            Act::ButtonWanted => self.wants_button(cx),
            Act::Shot(run) => self.shot(run, cx),
            Act::ShotKept(run, done) => Self::shot_kept(run, done, cx),
            Act::Save => self.again(cx),
            act => self.user(act, cx),
        }
    }

    fn visible(&mut self, _surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if lock(&self.book).db.is_none() {
            return;
        }
        self.tick(cx);
        if !visible {
            let blank = self.open.as_ref().is_some_and(|open| {
                let book = lock(&self.book);
                match book.find(&open.id) {
                    Some(note) => note.title.is_none() && note.content.trim().is_empty(),
                    None => open.daily.is_none(),
                }
            });
            if blank {
                self.leave(cx);
            }
        }
        self.settle(cx);
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.configure(cx);
        self.tick(cx);
        self.arm(cx);
        self.settle(cx);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        match command {
            "open" => {
                self.today_asked = false;
                if lock(&self.book).db.is_some() {
                    self.leave(cx);
                    self.settle(cx);
                }
            }
            "today" => {
                self.today_asked = lock(&self.book).reading;
                self.user(Act::Today, cx);
            }
            _ => {}
        }
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        if self.writing {
            lock(&self.book).dirty.remove(&Key::Upgraded);
        }
        self.save(STOP_TURNS, cx);
    }
}

fuyu_plugin::export!(Notes);
