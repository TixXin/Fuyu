mod bar;
pub mod day;
pub mod form;
pub mod labels;
pub mod lunar;
pub mod model;
pub mod old;
mod page;
pub mod remind;
pub mod store;

use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Row, Surface, Texts};
use fuyu_system_base::timer::{After, At, Cancel, Due, Now, TimerV1, retry_after};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::form::{FieldAction, FormDraft};
use crate::labels::is_zh;
use crate::model::{Book, CountdownItem, DraftError, MAX_BG_FILE, MAX_ITEMS, Settings};
use crate::old::{DiskV1, LegacyV1, Old, PicturesV1};
use crate::remind::{Armed, MIDNIGHT, SAVE_RETRY};
use crate::store::{Change, DbV1, Loaded, Saved, Statement};

fuyu_plugin::service! {
    pub(crate) trait Island as IslandV1 = "island/v1" {
        async fn settings(Value) -> ();
    }
}

pub const PAGE: &str = "main";
pub const BAR: &str = "bar";
pub const WIDGET: &str = "card";
pub const MANAGE: &str = "manage";
pub const ISLAND_LIST: &str = "countdown-list";
pub const MANAGE_LIST: &str = "countdown-manage";

const MINUTE_MS: i64 = 60_000;
const BG_MAX_WIDTH: u32 = 960;
const BG_MAX_HEIGHT: u32 = 540;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScreenMode {
    #[default]
    List,
    Manage,
    Calendar,
}

#[derive(Clone, Debug)]
pub struct Removed {
    pub seq: u64,
    pub at: usize,
    pub item: CountdownItem,
}

#[derive(Default)]
pub struct Screen {
    pub mode: ScreenMode,
    pub draft: Option<FormDraft>,
    pub in_island_form: bool,
    pub calendar_month: Option<String>,
    pub removed: Option<Removed>,
    pub removals: u64,
    pub notice: Option<String>,
    pub open_failed: bool,
    pub damaged: bool,
    pub skipped: usize,
    pub write_failed: bool,
    pub old_failed: bool,
    pub submitting: bool,
}

#[derive(Default)]
struct Saving {
    busy: bool,
    unsure: bool,
    more: bool,
    waiting: bool,
    failures: u32,
    unsaved: Vec<Statement>,
    rollback: Option<(Book, FormDraft)>,
}

#[derive(Default)]
struct Migration {
    brought: bool,
    landed: bool,
    asked: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Countdown {
    pub armed: BTreeMap<String, Armed>,
    pub widget_index: usize,
    #[serde(skip)]
    pub book: Book,
    #[serde(skip)]
    pub ready: bool,
    #[serde(skip)]
    pub screen: Screen,
    #[serde(skip)]
    saved: Saved,
    #[serde(skip)]
    saving: Saving,
    #[serde(skip)]
    db: Option<u64>,
    #[serde(skip)]
    opening: bool,
    #[serde(skip)]
    offset: i32,
    #[serde(skip)]
    waiting: Vec<Act>,
    #[serde(skip)]
    migration: Migration,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    OpenManage,
    OpenSettings,
    ShowList,
    ShowCalendar,
    CalendarTurn,
    CalendarPick,
    FormField,
    FormSubmit,
    FormCancel,
    StartEdit(String),
    Pin(String),
    Remove(String),
    UndoRemove,
    GoneRemove,
    Move,
    Shift(String, isize),
    RestoreSample,
    WidgetNext,
    RetryOpen,
    RetrySave,
    #[serde(skip)]
    Loaded(Result<Loaded, Failure>),
    #[serde(skip)]
    Wrote(Result<(), Failure>, Option<Change>),
    #[serde(skip)]
    BgDone(String, Result<String, Failure>),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Clock(Now),
    #[serde(skip)]
    OldRead(Result<Option<Old>, Failure>),
    #[serde(skip)]
    Touched,
}

fn now_ms(env: &Env) -> i64 {
    i64::try_from(env.now_ms()).unwrap_or(i64::MAX)
}

fn startup_offset(env: &Env) -> i32 {
    let diff = i64::try_from(env.local_ms()).unwrap_or(0) - now_ms(env);
    i32::try_from(diff / MINUTE_MS).unwrap_or(0)
}

fn sample_titles(env: &Env, today: &str) -> [String; 3] {
    let year = day::parts(today).map_or(2027, |(year, _, _)| year);
    [env.t("sample.newYear").to_owned(), env.t("sample.springFestival").to_owned(), env.tf("sample.thisYear", &[("year", &year)])]
}

fn safe_id_part(id: &str) -> String {
    let clean: String = id.chars().filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_').take(40).collect();
    if clean.is_empty() { "item".to_owned() } else { clean }
}

impl Countdown {
    pub fn today(&self, env: &Env) -> String {
        day::today_from(now_ms(env), self.offset)
    }

    fn open(&mut self, cx: &mut Cx<Act>) {
        if !self.opening && self.db.is_none() {
            self.opening = true;
            self.screen.open_failed = false;
            cx.run(store::open(cx.service::<DbV1>()), Act::Loaded);
        }
    }

    fn loaded(&mut self, result: Result<Loaded, Failure>, cx: &mut Cx<Act>) {
        self.opening = false;
        let loaded = match result {
            Ok(loaded) => loaded,
            Err(failure) => {
                eprintln!("the countdown database could not be opened: {}", failure.code);
                self.screen.open_failed = true;
                return;
            }
        };
        self.db = Some(loaded.db);
        self.saved = loaded.saved;
        self.book = loaded.book;
        self.screen.damaged = loaded.set_aside.is_some();
        self.screen.skipped = loaded.skipped;
        self.ready = true;
        if !self.book.seeded && !self.screen.damaged {
            let today = self.today(cx);
            self.book.items = model::sample_items(is_zh(cx), &today, sample_titles(cx, &today));
            self.book.sample = true;
            self.book.seeded = true;
        }
        self.import_old(cx);
        for act in std::mem::take(&mut self.waiting) {
            cx.post(act);
        }
    }

    fn import_old(&mut self, cx: &mut Cx<Act>) {
        if self.book.imported {
            return;
        }
        let today = self.today(cx);
        let work = old::fetch(
            cx.service::<LegacyV1>(),
            cx.service::<DiskV1>(),
            cx.service::<PicturesV1>(),
            cx.service::<TimerV1>(),
            today,
        );
        cx.run(work, Act::OldRead);
    }

    fn old_read(&mut self, found: Result<Option<Old>, Failure>, cx: &mut Cx<Act>) {
        match found {
            Ok(None) => {}
            Ok(Some(old)) => {
                self.screen.old_failed = false;
                if !self.book.imported {
                    let today = self.today(cx);
                    self.migration.brought = old::merge_into(&mut self.book, old, &today);
                }
            }
            Err(failure) => {
                eprintln!("the old countdown data could not be read: {}", failure.code);
                self.screen.old_failed = true;
            }
        }
    }

    fn start_afresh(&mut self, cx: &mut Cx<Act>) {
        let wanted = self.migration.brought && self.migration.landed && !self.screen.write_failed;
        if wanted != self.migration.asked {
            self.migration.asked = wanted;
            cx.start_afresh(wanted);
        }
    }

    fn quiet_if_past(&mut self, id: &str, cx: &Env) {
        let settings = Settings::read(cx);
        if remind::is_past_remind_time(&settings, now_ms(cx), self.offset) {
            let today = self.today(cx);
            self.book.reminded.mark(&today, id);
        }
    }

    fn submit_form(&mut self, cx: &mut Cx<Act>) {
        let today = self.today(cx);
        let mut draft = self.screen.draft.clone().unwrap_or_else(|| FormDraft::blank(&today));
        if self.saving.waiting {
            draft.error = Some(cx.t("form.savingBlocked").to_owned());
            self.screen.draft = Some(draft);
            return;
        }
        let snapshot = self.book.clone();
        let input = draft.to_input();
        let outcome = match draft.editing_id.clone() {
            Some(id) => self.book.update(&id, input).map(|_| id),
            None => self.book.add(input),
        };
        match outcome {
            Ok(id) => {
                self.quiet_if_past(&id, cx);
                draft.error = None;
                self.screen.submitting = true;
                self.saving.rollback = Some((snapshot, draft));
                self.screen.notice = None;
            }
            Err(err) => {
                let message = match err {
                    DraftError::EmptyTitle => cx.t("form.invalidTitle").to_owned(),
                    DraftError::InvalidDate => cx.t("form.invalidDate").to_owned(),
                    DraftError::InvalidRepeat => cx.t("repeat.weekdaysNeeded").to_owned(),
                    DraftError::Full => cx.tf("form.full", &[("max", &MAX_ITEMS)]),
                };
                draft.error = Some(message);
                self.screen.draft = Some(draft);
            }
        }
    }

    fn pick_bg(&mut self, id: String, path: String, cx: &mut Cx<Act>) {
        let rev = self.book.items.iter().find(|i| i.id == id).and_then(|i| i.bg_rev).unwrap_or(0) + 1;
        let rel = format!("backgrounds/{}-{rev}.png", safe_id_part(&id));
        let image = cx.service::<PicturesV1>();
        let too_large = cx.t("form.bgTooLarge").to_owned();
        let work = async move {
            let info = image.info(Caller::default(), json!({ "source": { "path": path } })).await?;
            if info["size"].as_u64().unwrap_or(0) > MAX_BG_FILE {
                return Err(Failure::new("too-large", too_large));
            }
            let run = json!({
                "source": { "path": path },
                "steps": [{ "resize": { "width": BG_MAX_WIDTH, "height": BG_MAX_HEIGHT, "stretch": false } }],
                "format": "png",
                "output": { "file": rel }
            });
            image.run(Caller::default(), run).await?;
            Ok(rel)
        };
        cx.run(work, move |res| Act::BgDone(id, res));
    }

    fn bg_done(&mut self, id: String, result: Result<String, Failure>, cx: &Env) {
        match result {
            Ok(path) => {
                if let Some(item) = self.book.items.iter_mut().find(|i| i.id == id) {
                    item.bg_path = Some(path);
                    item.bg_rev = Some(item.bg_rev.unwrap_or(0) + 1);
                    self.book.sample = false;
                }
                if let Some(draft) = &mut self.screen.draft {
                    draft.error = None;
                }
                self.screen.notice = None;
            }
            Err(failure) => {
                let message = if failure.code == "too-large" {
                    failure.message
                } else {
                    cx.tf("form.bgFailed", &[("why", &failure.message)])
                };
                if let Some(draft) = &mut self.screen.draft {
                    draft.error = Some(message);
                } else {
                    self.screen.notice = Some(message);
                }
            }
        }
    }

    fn apply(&mut self, act: Act, cx: &mut Cx<Act>) {
        let today = self.today(cx);
        match act {
            Act::OpenManage => {
                self.screen.mode = ScreenMode::Manage;
                self.screen.in_island_form = true;
                if self.screen.draft.is_none() {
                    self.screen.draft = Some(FormDraft::blank(&today));
                }
            }
            Act::OpenSettings => {
                let island = cx.service::<IslandV1>();
                cx.send(async move { island.settings(Caller::default(), json!({ "plugin": "" })).await });
            }
            Act::ShowList => {
                self.screen.mode = ScreenMode::List;
                self.screen.in_island_form = false;
                self.screen.draft = None;
            }
            Act::ShowCalendar => {
                self.screen.mode = ScreenMode::Calendar;
                if self.screen.calendar_month.is_none() {
                    self.screen.calendar_month = Some(today[..7].to_owned());
                }
            }
            Act::CalendarTurn => {
                if let Some(month) = cx.value::<String>()
                    && !month.is_empty()
                {
                    self.screen.calendar_month = Some(month);
                }
            }
            Act::CalendarPick => {
                if let Some(date) = cx.value::<String>()
                    && day::valid(&date)
                {
                    let mut draft = FormDraft::blank(&today);
                    draft.date = date;
                    self.screen.draft = Some(draft);
                    self.screen.mode = ScreenMode::Manage;
                    self.screen.in_island_form = true;
                }
            }
            Act::FormField => {
                let Some(field) = cx.row().map(str::to_owned) else {
                    return;
                };
                let value = cx.value::<serde_json::Value>();
                let mut draft = self.screen.draft.clone().unwrap_or_else(|| FormDraft::blank(&today));
                let extra = draft.apply_field(&field, value, &today, cx);
                self.screen.draft = Some(draft);
                match extra {
                    Some(FieldAction::PickBg(id, path)) => self.pick_bg(id, path, cx),
                    Some(FieldAction::ClearBg(id)) => {
                        if let Some(item) = self.book.items.iter_mut().find(|i| i.id == id) {
                            item.bg_path = None;
                            item.bg_rev = None;
                            self.book.sample = false;
                        }
                    }
                    None => {}
                }
            }
            Act::FormSubmit => self.submit_form(cx),
            Act::FormCancel => {
                if self.screen.in_island_form && self.screen.draft.as_ref().is_some_and(|d| d.editing_id.is_none()) {
                    self.screen.mode = ScreenMode::List;
                    self.screen.in_island_form = false;
                }
                self.screen.draft = Some(FormDraft::blank(&today));
            }
            Act::StartEdit(id) => {
                if let Some(item) = self.book.items.iter().find(|i| i.id == id).cloned() {
                    self.screen.draft = Some(FormDraft::from_item(&item, &today));
                    if cx.surface().is_some_and(|s| s.point == Point::IslandPage) {
                        self.screen.mode = ScreenMode::Manage;
                        self.screen.in_island_form = true;
                    }
                }
            }
            Act::Pin(id) => {
                self.book.toggle_pin(&id);
            }
            Act::Remove(id) => {
                if let Some((at, item)) = self.book.remove(&id) {
                    self.screen.removals += 1;
                    self.screen.removed = Some(Removed { seq: self.screen.removals, at, item });
                    if self.screen.draft.as_ref().and_then(|d| d.editing_id.as_deref()) == Some(id.as_str()) {
                        self.screen.draft = Some(FormDraft::blank(&today));
                    }
                }
            }
            Act::UndoRemove => {
                if let Some(removed) = self.screen.removed.take() {
                    self.book.restore(removed.at, removed.item);
                }
            }
            Act::GoneRemove => self.screen.removed = None,
            Act::Move => {
                if let Some(id) = cx.row().map(str::to_owned) {
                    let before = cx.value::<Option<String>>().flatten();
                    self.book.move_before(&id, before.as_deref());
                }
            }
            Act::Shift(id, delta) => {
                self.book.shift(&id, delta);
            }
            Act::RestoreSample => {
                self.book.restore_sample(is_zh(cx), &today, sample_titles(cx, &today));
            }
            Act::WidgetNext => {
                self.widget_index = self.widget_index.wrapping_add(1);
            }
            Act::RetryOpen => self.open(cx),
            Act::RetrySave => self.saving.waiting = false,
            Act::Loaded(result) => self.loaded(result, cx),
            Act::Wrote(result, change) => self.wrote(result, change, cx),
            Act::BgDone(id, result) => self.bg_done(id, result, cx),
            Act::Due(due) => self.due(&due),
            Act::Clock(clock) => {
                self.offset = clock.utc_offset_minutes;
                remind::forget(&mut self.armed);
            }
            Act::OldRead(found) => self.old_read(found, cx),
            Act::Touched => {}
        }
    }

    fn due(&mut self, due: &Due) {
        match due.id.as_str() {
            MIDNIGHT => {
                self.armed.remove(MIDNIGHT);
            }
            SAVE_RETRY => {
                self.saving.waiting = false;
            }
            id => {
                if let Some(armed) = self.armed.get_mut(id) {
                    armed.rung = true;
                }
                if let Some((day_str, item_id)) = remind::parse_timer_id(id) {
                    self.book.reminded.mark(day_str, item_id);
                }
            }
        }
    }

    fn write(&mut self, cx: &mut Cx<Act>) {
        let Some(db) = self.db.filter(|_| !self.saving.busy) else {
            return;
        };
        let mut change = self.saved.change(&self.book);
        if self.saving.waiting {
            self.saving.unsaved = std::mem::take(&mut change.statements);
            self.saved.put_back(change);
            return;
        }
        if self.saving.unsure {
            change.leave_out_mark();
        }
        if change.statements.is_empty() {
            if let Some((_, draft)) = self.saving.rollback.take() {
                self.finish_submit(draft, cx);
            }
            return;
        }
        self.saving.more = change.more;
        let statements = std::mem::take(&mut change.statements);
        self.saving.busy = true;
        cx.run(store::write(cx.service::<DbV1>(), db, statements), move |res| Act::Wrote(res, Some(change)));
    }

    fn finish_submit(&mut self, draft: FormDraft, cx: &Env) {
        self.screen.submitting = false;
        let today = self.today(cx);
        if draft.editing_id.is_some() {
            self.screen.draft = Some(FormDraft::blank(&today));
            if self.screen.in_island_form {
                self.screen.mode = ScreenMode::List;
                self.screen.in_island_form = false;
            }
        } else {
            let mut next = draft;
            next.title.clear();
            next.error = None;
            self.screen.draft = Some(next);
        }
    }

    fn wrote(&mut self, result: Result<(), Failure>, change: Option<Change>, cx: &mut Cx<Act>) {
        self.saving.busy = false;
        match result {
            Ok(()) => {
                self.saving.failures = 0;
                self.saving.unsaved.clear();
                self.screen.write_failed = false;
                self.migration.landed |= change.is_some_and(|one| one.marks_imported());
                if !self.saving.more
                    && let Some((_, draft)) = self.saving.rollback.take()
                {
                    self.finish_submit(draft, cx);
                }
            }
            Err(failure) => {
                eprintln!("the countdown data could not be written: {}", failure.code);
                if let Some(change) = change {
                    self.saved.put_back(change);
                }
                self.screen.submitting = false;
                if let Some((before, mut draft)) = self.saving.rollback.take() {
                    self.book = before;
                    draft.error = Some(cx.t("page.writeFailed").to_owned());
                    self.screen.draft = Some(draft);
                    self.screen.write_failed = true;
                } else {
                    self.saving.failures = self.saving.failures.saturating_add(1);
                    self.saving.waiting = true;
                    self.screen.write_failed = true;
                    let after = After::new(SAVE_RETRY.to_owned(), retry_after(self.saving.failures));
                    let timer = cx.service::<TimerV1>();
                    cx.send(async move { timer.after(Caller::default(), after).await });
                }
            }
        }
        self.start_afresh(cx);
    }

    fn arm(&mut self, cx: &mut Cx<Act>) {
        let settings = Settings::read(cx);
        let wanted = remind::wanted(&self.book, &settings, cx, now_ms(cx), self.offset);
        let plan = remind::plan(&mut self.armed, wanted);
        let timer = cx.service::<TimerV1>();
        for id in plan.cancel {
            let timer = Arc::clone(&timer);
            cx.send(async move { timer.cancel(Caller::default(), Cancel::new(id)).await.map(drop) });
        }
        for one in plan.set {
            let timer = Arc::clone(&timer);
            let request = At::new(one.id, one.at).with_notice(one.notice);
            cx.send(async move { timer.at(Caller::default(), request).await });
        }
    }

    fn settle(&mut self, cx: &mut Cx<Act>) {
        self.write(cx);
        self.arm(cx);
        let today = self.today(cx);
        bar::place(self, &today, cx);
    }
}

impl Plugin for Countdown {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.offset = startup_offset(cx);
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(TimerV1::clock(), (), Act::Clock);
        self.open(cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        if !self.ready {
            match act {
                Act::Loaded(result) => {
                    self.loaded(result, cx);
                    if self.ready {
                        self.settle(cx);
                    }
                }
                Act::RetryOpen => self.open(cx),
                Act::Clock(clock) => self.offset = clock.utc_offset_minutes,
                other => self.waiting.push(other),
            }
            return;
        }
        self.apply(act, cx);
        self.settle(cx);
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        let today = self.today(env);
        page::view(self, surface, &today, env)
    }

    fn rows(&self, request: fuyu_plugin::RowsRequest<'_>) -> Vec<Row> {
        let fuyu_plugin::RowsRequest { list, from, to, env, .. } = request;
        if list == MANAGE_LIST && self.ready {
            let today = self.today(env);
            page::manage_rows(self, &today, env, from, to)
        } else {
            Vec::new()
        }
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if visible && self.ready {
            if surface.point == Point::Settings && self.screen.draft.is_none() {
                let today = self.today(cx);
                self.screen.draft = Some(FormDraft::blank(&today));
            }
            cx.post(Act::Touched);
        } else if !visible && surface.point == Point::IslandPage {
            self.screen.notice = None;
            self.screen.removed = None;
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        if self.ready {
            remind::forget(&mut self.armed);
            cx.post(Act::Touched);
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command == "open" {
            self.screen.mode = ScreenMode::List;
            self.screen.in_island_form = false;
            if self.ready {
                cx.post(Act::Touched);
            }
        }
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        self.saving = Saving { unsure: self.saving.busy, ..Saving::default() };
        self.write(cx);
    }
}

fuyu_plugin::export!(Countdown);
