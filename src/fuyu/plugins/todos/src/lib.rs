mod bar;
pub mod book;
pub mod day;
mod detail;
pub mod digest;
mod entry;
pub mod export;
mod history;
pub mod item;
pub mod old;
mod page;
pub mod remind;
pub mod repeat;
pub mod search;
pub mod serve;
pub mod settings;
pub mod shots;
pub mod store;
mod summary;
pub mod synced;
pub mod syntax;
mod upkeep;
pub mod widget;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use fuyu_contracts_capture::actions::{Run as Press, ScreenshotActionsV1};
use fuyu_contracts_planner::holidays::{Days, HolidaysV1};
use fuyu_contracts_planner::notes::{Ask, Daily, NotesV1};
use fuyu_contracts_planner::todos::TodosV1;
use fuyu_contracts_search::source::{Run, SearchSourceV1};
use fuyu_contracts_sync::data::{Asked, SyncDataV1, TODOS, Written};
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Row, Surface, Texts};
use fuyu_system_base::timer::{Acted, Due, Now, TimerV1};
use fuyu_system_data::db::{DbV1, Statement};
use serde::{Deserialize, Serialize};

use crate::book::{Book, Removed};
use crate::item::{clean_title, priority_from};
use crate::remind::{Armed, DAY, DONE};
use crate::repeat::Marks;
use crate::settings::Rules;
use crate::shots::Shots;
use crate::store::{Change, Loaded, Saved};

pub const LIST: &str = "todos";
pub const DONE_LIST: &str = "done";
pub const UPCOMING_LIST: &str = "upcoming";
pub const DAYS_LIST: &str = "days";
pub const REVIEW_LIST: &str = "review";
pub const SUBTASK_LIST: &str = "subtasks";
pub const PROJECTS_LIST: &str = "projects";
pub const PAGE: &str = "main";
pub const BAR: &str = "todo";

const FOCUS_TIMER: &str = "focus";
const SPIN_TIMER: &str = "spin";
const DIGEST_TIMER: &str = "digest";
const SAVE_TIMER: &str = "save";
const MINUTE: i64 = 60_000;
const RETRY_MS: u64 = 600_000;
const HOLIDAY_DAYS: i32 = 800;

#[derive(Debug, Default)]
pub struct Core {
    pub book: Book,
    pub rules: Rules,
    pub marks: Marks,
    pub ready: bool,
    pub reading: bool,
}

pub type Shared = Arc<Mutex<Core>>;

pub fn lock(shared: &Shared) -> MutexGuard<'_, Core> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    #[default]
    Manual,
    Priority,
    Newest,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DoneShown {
    #[default]
    Fold,
    Inline,
    Hide,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tab {
    #[default]
    Today,
    Upcoming,
    History,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Focus {
    pub id: String,
    pub from: i64,
    pub minutes: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Digest {
    pub block: String,
    pub written: String,
    pub tried: String,
    pub at: i64,
}

#[derive(Debug, Default)]
pub struct Screen {
    pub tab: Tab,
    pub filter: Option<String>,
    pub draft_date: Option<String>,
    pub open: Option<String>,
    pub review: Option<String>,
    pub review_note: Option<(String, String)>,
    pub removed: Option<(u64, Removed)>,
    pub removals: u64,
    pub problem: Option<&'static str>,
    pub saved_to: Option<String>,
}

#[derive(Default)]
struct Saving {
    busy: bool,
    unsure: bool,
    more: bool,
    waiting: bool,
    failures: u32,
    unsaved: Vec<Statement>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Todos {
    pub sort: Sort,
    pub done: DoneShown,
    pub expand: bool,
    pub armed: BTreeMap<String, Armed>,
    pub focus: Option<Focus>,
    pub digest: Digest,
    #[serde(skip)]
    pub core: Shared,
    #[serde(skip)]
    pub screen: Screen,
    #[serde(skip)]
    saved: Saved,
    #[serde(skip)]
    saving: Saving,
    #[serde(skip)]
    db: Option<u64>,
    #[serde(skip)]
    offset: i32,
    #[serde(skip)]
    spin: usize,
    #[serde(skip)]
    spinning: Option<u64>,
    #[serde(skip)]
    asked_holidays: Option<String>,
    #[serde(skip)]
    waiting: Vec<Act>,
    #[serde(skip)]
    told: Option<search::Told>,
    #[serde(skip)]
    old: old::Moved,
    #[serde(skip)]
    shots: Shots,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    #[serde(skip)]
    Synced(Box<Asked>),
    #[serde(skip)]
    Offer,
    Retry,
    Page(Option<String>),
    Tab,
    Filter,
    PickDate,
    ClearDate,
    Add,
    Check(String),
    Start(String),
    Open(String),
    Back,
    Rename,
    Move,
    Field(String),
    AddSubtask(String),
    Subtask(String, String),
    DropSubtask(String, String),
    StartSubtask(String, String),
    Remove(String),
    Undo,
    Gone,
    ClearDone,
    Priority(String, String),
    Postpone(String),
    Today(String),
    Sort(Sort),
    Show(DoneShown),
    Expand,
    Export,
    Review(String),
    ClearHistory,
    AddProject,
    DropProject(String),
    PinProject(String),
    ShiftProject(String, i32),
    MoveProject,
    ResetProjects,
    Digest,
    #[serde(skip)]
    OldRead(Result<Option<old::Found>, Failure>),
    #[serde(skip)]
    Loaded(Result<Loaded, Failure>),
    #[serde(skip)]
    Wrote(Result<(), Failure>, Option<Change>),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Acted(Acted),
    #[serde(skip)]
    Clock(Now),
    #[serde(skip)]
    Holidays(Result<Days, Failure>),
    #[serde(skip)]
    Calendar,
    #[serde(skip)]
    Exported(Result<Option<String>, Failure>),
    #[serde(skip)]
    Noted(Result<Daily, Failure>),
    #[serde(skip)]
    ReviewNote(Result<Daily, Failure>),
    #[serde(skip)]
    Digested(Result<(String, bool, usize), Failure>),
    #[serde(skip)]
    Touched,
    #[serde(skip)]
    Wanted,
    #[serde(skip)]
    Picked(Run),
    #[serde(skip)]
    Indexed(Result<(), Failure>),
    #[serde(skip)]
    ButtonWanted,
    #[serde(skip)]
    Shot(Press),
}

fn now(env: &Env) -> i64 {
    i64::try_from(env.now_ms()).unwrap_or(i64::MAX)
}

fn startup_offset(env: &Env) -> i32 {
    let millis = i64::try_from(env.local_ms()).unwrap_or(0) - now(env);
    i32::try_from(millis / MINUTE).unwrap_or(0)
}

impl Todos {
    pub(crate) fn clock_time(&self, ms: i64) -> String {
        let minutes = (ms + i64::from(self.offset) * MINUTE).div_euclid(MINUTE).rem_euclid(1_440);
        format!("{:02}:{:02}", minutes / 60, minutes % 60)
    }

    pub(crate) fn ready(&self) -> bool {
        lock(&self.core).ready
    }

    fn open(&mut self, cx: &mut Cx<Act>) {
        if !lock(&self.core).reading && self.db.is_none() {
            lock(&self.core).reading = true;
            cx.run(store::open(cx.service::<DbV1>()), Act::Loaded);
        }
    }

    fn loaded(&mut self, result: Result<Loaded, Failure>, cx: &mut Cx<Act>) {
        lock(&self.core).reading = false;
        let loaded = match result {
            Ok(loaded) => loaded,
            Err(failure) => {
                eprintln!("the todos could not be opened: {}", failure.code);
                self.screen.problem = Some("problem.open");
                self.shots_cannot_go(cx);
                return;
            }
        };
        self.db = Some(loaded.db);
        self.saved = loaded.saved;
        self.screen.problem = if loaded.set_aside.is_some() {
            Some("problem.damaged")
        } else if loaded.skipped > 0 {
            Some("problem.skipped")
        } else {
            None
        };
        {
            let mut core = lock(&self.core);
            core.book = loaded.book;
            core.ready = true;
        }
        self.roll(cx);
        self.index(cx);
        self.import(cx);
        self.shots_can_go(cx);
        for act in std::mem::take(&mut self.waiting) {
            cx.post(act);
        }
    }

    fn due(&mut self, due: &Due, cx: &mut Cx<Act>) {
        match due.id.as_str() {
            SPIN_TIMER => self.spin = self.spin.wrapping_add(1),
            FOCUS_TIMER => self.credit(now(cx), true),
            DIGEST_TIMER => {
                self.digest.at = 0;
                let today = lock(&self.core).book.today.clone();
                if cx.setting::<bool>("digestAuto") && self.digest.written != today {
                    self.digest.tried = today;
                    self.digest(cx);
                }
            }
            DAY => {
                self.armed.remove(DAY);
            }
            SAVE_TIMER => self.saving.waiting = false,
            id => {
                if let Some(armed) = self.armed.get_mut(id) {
                    armed.rung = true;
                }
            }
        }
    }

    fn synced(&mut self, asked: Asked, cx: &mut Cx<Act>) {
        let sync = cx.service::<SyncDataV1>();
        match asked {
            Asked::Changes(since) if since.store == TODOS => {
                let pages = synced::pages(&lock(&self.core).book, since.ask);
                cx.send(async move {
                    for page in pages {
                        sync.give(Caller::default(), page).await?;
                    }
                    Ok::<(), Failure>(())
                });
            }
            Asked::Write(write) if write.store == TODOS => {
                let at = now(cx);
                {
                    let mut guard = lock(&self.core);
                    let core = &mut *guard;
                    synced::write(&mut core.book, &write.entries, &core.rules, &core.marks, at);
                }
                let written = Written::new(write.ask, write.store).with_mark(0).with_failed(None);
                cx.send(async move { sync.wrote(Caller::default(), written).await.map(drop) });
            }
            _ => {}
        }
    }

    fn apply(&mut self, act: Act, cx: &mut Cx<Act>) {
        let at = now(cx);
        let change = |core: &Shared, change: &dyn Fn(&mut Core)| change(&mut lock(core));
        match act {
            Act::Retry => self.saving.waiting = false,
            Act::Synced(asked) => self.synced(*asked, cx),
            Act::Offer => upkeep::offer(cx),
            Act::Tab => {
                self.screen.tab = match cx.value::<String>().as_deref() {
                    Some("upcoming") => Tab::Upcoming,
                    Some("history") => Tab::History,
                    _ => Tab::Today,
                };
                self.screen.open = None;
                self.screen.review = None;
            }
            Act::Filter => {
                let picked: Vec<String> = cx.value().unwrap_or_default();
                self.screen.filter = picked.first().and_then(|picked| match picked.as_str() {
                    "inbox" => Some(String::new()),
                    other => other.strip_prefix('#').map(str::to_owned),
                });
            }
            Act::PickDate => {
                let today = lock(&self.core).book.today.clone();
                self.screen.draft_date = cx.value::<String>().filter(|date| day::valid(date) && date.as_str() > today.as_str());
            }
            Act::ClearDate => self.screen.draft_date = None,
            Act::Add => self.add(cx),
            Act::Check(id) => change(&self.core, &|core| {
                let done = core.book.find(&id).is_some_and(|todo| todo.completed);
                core.book.set_completed(&id, !done, &core.marks, at);
            }),
            Act::Start(id) => change(&self.core, &|core| {
                core.book.toggle_started(&id, at);
            }),
            Act::Page(todo) => widget::open_page(self, todo, cx),
            Act::Open(id) => self.screen.open = Some(id),
            Act::Back => {
                self.screen.open = None;
                self.screen.review = None;
            }
            Act::Rename => {
                if let (Some(id), Some(title)) = (cx.row().map(str::to_owned), cx.value::<String>())
                    && let Some(title) = clean_title(&title)
                    && let Some(todo) = lock(&self.core).book.find_mut(&id)
                {
                    todo.title = title;
                }
            }
            Act::Move => {
                if let Some(id) = cx.row().map(str::to_owned) {
                    if let Some(moved) = cx.value::<fuyu_plugin::view::Moved>() {
                        let project = moved.group.strip_prefix('#').map(str::to_owned);
                        lock(&self.core).book.move_to_project(&id, project.as_deref(), moved.before.as_deref());
                    } else {
                        let before: Option<String> = cx.value();
                        lock(&self.core).book.move_before(&id, before.as_deref());
                    }
                }
            }
            Act::Field(id) => self.field(&id, cx),
            Act::AddSubtask(id) => {
                let title: String = cx.value().unwrap_or_default();
                change(&self.core, &|core| core.book.add_subtask(&id, &title, &core.rules, &core.marks, at));
                if let Some(surface) = cx.surface().cloned() {
                    cx.edit(&surface, "subtask", fuyu_plugin::api::Edit::Clear);
                }
            }
            Act::Subtask(id, subtask) => change(&self.core, &|core| {
                let done = core.book.find(&id).and_then(|todo| todo.subtasks.iter().find(|s| s.id == subtask));
                let done = done.is_some_and(|subtask| subtask.completed);
                core.book.set_subtask(&id, &subtask, !done, &core.rules, &core.marks, at);
            }),
            Act::DropSubtask(id, subtask) => change(&self.core, &|core| {
                core.book.remove_subtask(&id, &subtask, &core.rules, &core.marks, at);
            }),
            Act::StartSubtask(id, subtask) => change(&self.core, &|core| core.book.start_subtask(&id, &subtask, at)),
            Act::Remove(id) => {
                if let Some(removed) = lock(&self.core).book.remove(&id) {
                    self.screen.removals += 1;
                    self.screen.removed = Some((self.screen.removals, removed));
                    self.screen.open = None;
                }
            }
            Act::Undo => {
                if let Some((_, removed)) = self.screen.removed.take() {
                    lock(&self.core).book.restore(removed);
                }
            }
            Act::Gone => self.screen.removed = None,
            Act::ClearDone => lock(&self.core).book.clear_done(),
            Act::Priority(id, priority) => {
                if let Some(todo) = lock(&self.core).book.find_mut(&id) {
                    todo.priority = priority_from(&priority);
                }
            }
            Act::Postpone(id) => change(&self.core, &|core| {
                let tomorrow = day::add(&core.book.today, 1);
                core.book.reschedule(&id, &tomorrow);
            }),
            Act::Today(id) => change(&self.core, &|core| {
                let today = core.book.today.clone();
                core.book.reschedule(&id, &today);
            }),
            Act::Sort(sort) => self.sort = sort,
            Act::Show(done) => self.done = done,
            Act::Expand => self.expand = !self.expand,
            Act::Export => {
                let (date, todos) = {
                    let core = lock(&self.core);
                    (core.book.today.clone(), core.book.live.clone())
                };
                if cx.setting::<String>("saveDirectory").trim().is_empty() {
                    self.screen.problem = Some("problem.no_folder");
                } else {
                    self.export(cx, date, &todos);
                }
            }
            Act::Review(date) => {
                self.screen.review = Some(date.clone());
                let notes = cx.service::<NotesV1>();
                cx.run(async move { notes.get(Default::default(), Ask::new().with_date(Some(date))).await }, Act::ReviewNote);
            }
            Act::ClearHistory => {
                self.screen.review = None;
                self.screen.review_note = None;
                lock(&self.core).book.clear_past();
            }
            Act::ReviewNote(result) => self.screen.review_note = result.ok().map(|daily| (daily.date, daily.note)),
            Act::AddProject => {
                let name: String = cx.value().unwrap_or_default();
                lock(&self.core).book.keep_project(&name);
                if let Some(surface) = cx.surface().cloned() {
                    cx.edit(&surface, "project", fuyu_plugin::api::Edit::Clear);
                }
            }
            Act::DropProject(name) => {
                self.screen.filter = None;
                lock(&self.core).book.drop_project(&name);
            }
            Act::PinProject(name) => lock(&self.core).book.pin_project(&name),
            Act::ShiftProject(name, by) => lock(&self.core).book.move_project(&name, by),
            Act::MoveProject => {
                if let Some(name) = cx.row().map(str::to_owned) {
                    let before: Option<String> = cx.value();
                    lock(&self.core).book.move_project_before(&name, before.as_deref());
                }
            }
            Act::ResetProjects => {
                self.screen.filter = None;
                lock(&self.core).book.reset_projects();
            }
            Act::Digest => self.digest(cx),
            Act::OldRead(found) => self.old_read(found),
            Act::Loaded(result) => self.loaded(result, cx),
            Act::Wrote(result, write) => self.wrote(result, write, cx),
            Act::Due(due) => self.due(&due, cx),
            Act::Acted(acted) => {
                if acted.action == DONE
                    && let Some(id) = remind::todo_of(&acted.id)
                {
                    change(&self.core, &|core| {
                        core.book.set_completed(id, true, &core.marks, at);
                    });
                }
            }
            Act::Clock(clock) => {
                self.offset = clock.utc_offset_minutes;
                self.digest.at = 0;
                remind::forget(&mut self.armed);
                self.roll(cx);
            }
            Act::Holidays(result) => {
                if let Ok(days) = result {
                    lock(&self.core).marks = days.days.into_iter().map(|day| (day.date, day.off)).collect();
                }
            }
            Act::Calendar => self.asked_holidays = None,
            Act::Exported(result) => match result {
                Ok(path) => {
                    if matches!(self.screen.problem, Some("problem.export" | "problem.no_folder")) {
                        self.screen.problem = None;
                    }
                    self.screen.saved_to = path;
                }
                Err(failure) => {
                    eprintln!("the todos could not be exported: {}", failure.code);
                    self.screen.saved_to = None;
                    self.screen.problem = Some("problem.export");
                }
            },
            Act::Noted(result) => self.noted(result, cx),
            Act::Digested(result) => self.digested(result, cx),
            Act::Touched => {}
            Act::Wanted => self.reindex(cx),
            Act::Picked(run) => self.picked(&run, cx),
            Act::Indexed(result) => self.indexed(result, cx),
            Act::ButtonWanted => {}
            Act::Shot(run) => self.add_shot(&run, cx),
        }
    }
}

impl Plugin for Todos {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.offset = startup_offset(cx);
        lock(&self.core).rules = Rules::read(cx);
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(SyncDataV1::asked(), (), |asked| Act::Synced(Box::new(asked)));
        cx.watch(SyncDataV1::wanted(), (), |()| Act::Offer);
        upkeep::offer(cx);
        cx.watch(TimerV1::acted(), (), Act::Acted);
        cx.watch(TimerV1::clock(), (), Act::Clock);
        cx.watch(HolidaysV1::changed(), (), |_| Act::Calendar);
        cx.watch(SearchSourceV1::wanted(), (), |()| Act::Wanted);
        cx.watch(SearchSourceV1::run(), (), Act::Picked);
        cx.watch(ScreenshotActionsV1::wanted(), (), |()| Act::ButtonWanted);
        cx.watch(ScreenshotActionsV1::run(), (), Act::Shot);
        self.offer_button(cx);
        let server = serve::Server { core: Arc::clone(&self.core), handle: cx.handle() };
        cx.provide::<TodosV1>(Arc::new(server));
        self.open(cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        if matches!(&act, Act::Picked(run) if !run.is_for(search::ME, search::SOURCE)) {
            return;
        }
        let act = match act {
            Act::ButtonWanted => return self.wants_button(cx),
            Act::Shot(run) => match self.shot(run, cx) {
                Some(act) => act,
                None => return,
            },
            act => act,
        };
        if !self.ready() {
            match act {
                Act::Loaded(result) => {
                    self.loaded(result, cx);
                    if self.ready() {
                        let started = lock(&self.core).book.latest_started().map(|todo| todo.id.clone());
                        self.settle(cx, started.as_deref());
                    }
                }
                Act::Retry => self.open(cx),
                Act::Clock(clock) => self.offset = clock.utc_offset_minutes,
                other => self.waiting.push(other),
            }
            return;
        }
        if !matches!(act, Act::Clock(_)) {
            self.roll(cx);
        }
        let before = lock(&self.core).book.latest_started().map(|todo| todo.id.clone());
        self.apply(act, cx);
        self.settle(cx, before.as_deref());
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        if surface.point == Point::Widget {
            return widget::widget(self, env.frame().height, env);
        }
        page::view(self, surface, env)
    }

    fn rows(&self, request: fuyu_plugin::RowsRequest<'_>) -> Vec<Row> {
        let fuyu_plugin::RowsRequest { list, from, to, env, .. } = request;
        page::rows(self, list, env).into_iter().skip(from as usize).take(to.saturating_sub(from) as usize).collect()
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if surface.point == Point::IslandPage && visible && self.ready() {
            cx.post(Act::Touched);
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        lock(&self.core).rules = Rules::read(cx);
        self.asked_holidays = None;
        if self.ready() {
            let today = lock(&self.core).book.today.clone();
            let (hour, minute) = day::clock(&cx.setting::<String>("digestTime")).unwrap_or((22, 0));
            if day::wall(&today, hour, minute, self.offset).is_some_and(|at| at <= now(cx)) {
                self.digest.tried = today;
            }
            self.digest.at = 0;
            self.reindex(cx);
            cx.post(Act::Touched);
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        match command {
            "add" => {
                self.screen.tab = Tab::Today;
                self.screen.open = None;
                self.screen.review = None;
                cx.post(Act::Touched);
            }
            "digest" => cx.post(Act::Digest),
            _ => {}
        }
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        self.saving = Saving { unsure: self.saving.busy, ..Saving::default() };
        self.write(cx);
    }
}

fuyu_plugin::export!(Todos);
