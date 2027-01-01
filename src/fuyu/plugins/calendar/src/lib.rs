pub mod agenda;
pub mod alerts;
pub mod civil;
pub mod fetch;
pub mod ics;
pub mod link;
mod manage;
pub mod model;
mod old;
mod page;
pub mod recur;
pub mod serve;
mod sync;
pub mod widget;
pub mod zone;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

use fuyu_contracts_planner::calendar::{CalendarV1, Event};
use fuyu_contracts_planner::calendar_source::CalendarSourceV1;
use fuyu_contracts_planner::holidays::HolidaysV1;
use fuyu_contracts_planner::todos::{Add, Changed, List, Listing, TodosV1};
use fuyu_contracts_plugins::commands::{CommandsV1, Plugin as Installed};
use fuyu_plugin::api::{Caller, Failure};
use fuyu_plugin::{Closed, Cx, Env, Node, Plugin, Point, Surface, Texts};
use fuyu_system_base::timer::{Due, Now, TimerV1};
use fuyu_system_integration::shell::{Open, ShellIntegrationV1};
use fuyu_system_machine::power::PowerV1;
use fuyu_system_machine::secrets::SecretsV1;
use fuyu_system_net::net::NetV1;
use serde::{Deserialize, Serialize};

pub use crate::manage::{Added, Draft};
use crate::alerts::Health;
use crate::fetch::{Fetched, Services};
use crate::model::{MINUTES_OFFSET, Prefs, Problem, Source, clipped, pick};
use crate::serve::{Served, Shared, Year, lock};

pub const PAGE: &str = "main";
pub const RANGES: [&str; 3] = ["twoDays", "sevenDays", "week"];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Held {
    pub events: Vec<Event>,
    pub problem: Option<Problem>,
    pub synced_ms: Option<i64>,
    pub owner: String,
    pub name: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Calendar {
    pub sources: Vec<Source>,
    pub held: BTreeMap<String, Held>,
    pub range: String,
    pub hidden: Vec<String>,
    pub quiet: Vec<String>,
    pub eve_reminded: String,
    pub health: BTreeMap<String, Health>,
    pub dismissed: BTreeMap<String, String>,
    pub reminded: Vec<(String, i64)>,
    pub fetched_ms: i64,
    pub years: BTreeMap<i32, Year>,
    next_id: u64,
    pub imported: bool,
    pub keys_owed: bool,
    #[serde(skip)]
    prefs: Prefs,
    #[serde(skip)]
    offset: i32,
    #[serde(skip)]
    secrets: HashMap<String, String>,
    #[serde(skip)]
    blocked: BTreeSet<String>,
    #[serde(skip)]
    reading: BTreeSet<String>,
    #[serde(skip)]
    started_ms: i64,
    #[serde(skip)]
    todos: Listing,
    #[serde(skip)]
    shared: Arc<Mutex<Shared>>,
    #[serde(skip)]
    ui: Ui,
}

#[derive(Default)]
pub(crate) struct Ui {
    pub selected: Option<i64>,
    pub month: String,
    pub managing: bool,
    pub draft: Draft,
    pub on_bar: Option<bool>,
    pub banner_health: Option<String>,
    pub shown_meeting: Option<String>,
    pub notice: Option<Problem>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Refresh,
    Range,
    Pick,
    Turn,
    Today,
    Join(String),
    Manage(bool),
    Remove(String),
    Visible(String),
    Counted(String),
    Form,
    Submit,
    Subscribe,
    NewTodo,
    OpenPage,
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Clock(Now),
    #[serde(skip)]
    Woke,
    #[serde(skip)]
    TodosChanged(Changed),
    #[serde(skip)]
    Todos(Result<Listing, Failure>),
    #[serde(skip)]
    Read(Source, Result<Fetched, Problem>, Option<String>),
    #[serde(skip)]
    Added(Result<Added, Problem>),
    #[serde(skip)]
    Done(Result<(), Failure>),
    #[serde(skip)]
    PluginsChanged,
    #[serde(skip)]
    Plugins(Result<Vec<Installed>, Failure>),
    #[serde(skip)]
    OldRead(Result<Option<old::Found>, Failure>),
}

fn prefs_of(cx: &Cx<Act>) -> Prefs {
    let number = |key: &str, allowed: &[i64], or: i64| pick(Some(cx.setting::<Option<f64>>(key).map_or(or, |v| v as i64)), allowed, or);
    let flag = |key: &str, or: bool| cx.setting::<Option<bool>>(key).unwrap_or(or);
    let word = |key: &str, or: &str| {
        let written = cx.setting::<String>(key);
        if written.is_empty() { or.to_owned() } else { written }
    };
    Prefs {
        remind_minutes: number("remindMinutes", &[0, 5, 10, 15, 30, 60], 10),
        meetings_only: word("countdownScope", "all") == "meetingsOnly",
        format: word("countdownFormat", "titleMinutes"),
        hold_minutes: number("holdMinutes", &[0, 5, 15, -1], 5),
        show_title: flag("showTitle", true),
        banner: flag("bannerEnabled", true),
        banner_minutes: number("bannerMinutes", &[0, 1, 3, 5], 1),
        eve_reminder: flag("holidayEveReminder", true),
        hide_declined: flag("hideDeclined", true),
        ignore_free: flag("ignoreFreeInCountdown", true),
        merge: flag("mergeDuplicateEvents", true),
        timed_todos: flag("includeTimedTodos", true),
        fold_all_day: flag("foldAllDay", false),
        week_numbers: flag("showWeekNumbers", false),
        world_days: flag("showInternationalFestivals", true),
        week_start: word("weekStartsOn", "auto"),
        domain: clipped(word("customMeetingDomain", "").replace(['\r', '\n', '\t'], "").trim(), 200),
    }
}

impl Calendar {
    pub fn prefs(&self) -> &Prefs {
        &self.prefs
    }

    pub fn offset(&self) -> i32 {
        self.offset
    }

    pub fn reading(&self) -> bool {
        !self.reading.is_empty()
    }

    fn services(cx: &Cx<Act>) -> Services {
        Services { net: cx.service::<NetV1>(), secrets: cx.service::<SecretsV1>() }
    }

    fn read_todos(&mut self, cx: &mut Cx<Act>) {
        if !self.prefs.timed_todos && self.todos.todos.is_empty() {
            return;
        }
        let todos = cx.service::<TodosV1>();
        cx.run(async move { todos.list(Caller::default(), List::default()).await }, Act::Todos);
    }

    fn open(&mut self, link: String, cx: &mut Cx<Act>) {
        if !link.starts_with("https://") {
            return;
        }
        let shell = cx.service::<ShellIntegrationV1>();
        let open = Open::new(link);
        cx.run(async move { shell.open(Caller::default(), open).await }, Act::Done);
    }

    fn picked_range(&mut self, cx: &mut Cx<Act>) {
        if let Some(range) = cx.value::<String>().filter(|range| RANGES.contains(&range.as_str())) {
            self.range = range;
        }
    }

    fn toggled(listed: &mut Vec<String>, name: String, out: bool) {
        listed.retain(|known| *known != name);
        if out && listed.len() < 100 {
            listed.push(clipped(&name, 120));
        }
    }
}

impl Plugin for Calendar {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        if surface.point == Point::Widget {
            return widget::widget(self, env.frame().height, env);
        }
        page::page(self, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.prefs = prefs_of(cx);
        self.offset = ((cx.local_ms() as i64 - cx.now_ms() as i64) / MINUTES_OFFSET) as i32;
        let served = Served {
            shared: self.shared.clone(),
            timer: cx.service::<TimerV1>(),
            net: cx.service::<NetV1>(),
            clock: sync::clock(&self.shared),
        };
        cx.provide::<CalendarV1>(Arc::new(served.clone()));
        cx.provide::<CalendarSourceV1>(Arc::new(served.clone()));
        cx.provide::<HolidaysV1>(Arc::new(served));
        {
            let mut shared = lock(&self.shared);
            shared.years = self.years.clone();
            shared.feeds = self
                .held
                .iter()
                .filter(|(_, held)| !held.owner.is_empty())
                .filter_map(|(key, held)| key.rsplit('/').next().map(|id| (held.owner.clone(), id.to_owned())))
                .collect();
        }
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(TimerV1::clock(), (), Act::Clock);
        cx.watch(PowerV1::wake(), (), |()| Act::Woke);
        cx.watch(TodosV1::changed(), (), Act::TodosChanged);
        cx.watch(CommandsV1::changed(), (), |()| Act::PluginsChanged);
        self.check_plugins(cx);
        self.import(cx);
        self.read_todos(cx);
        self.round(false, cx);
        self.settle(cx);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if visible {
            if surface.point == Point::IslandPage {
                self.ui.selected = None;
                self.ui.month.clear();
            }
            self.round(false, cx);
            self.read_todos(cx);
            self.settle(cx);
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Refresh => {
                self.blocked.clear();
                self.round(true, cx);
                self.read_todos(cx);
            }
            Act::Range => self.picked_range(cx),
            Act::Pick => {
                if let Some(day) = cx.value::<String>().and_then(|day| civil::parse_date(&day)) {
                    self.ui.selected = Some(day);
                    self.ui.month.clear();
                }
            }
            Act::Turn => {
                if let Some(month) = cx.value::<String>() {
                    self.ui.month = month;
                }
            }
            Act::Today => {
                self.ui.selected = None;
                self.ui.month.clear();
            }
            Act::Join(link) => self.open(link, cx),
            Act::Manage(on) => {
                self.ui.managing = on;
                self.ui.draft = Draft::default();
                self.ui.notice = None;
            }
            Act::Remove(id) => self.remove_source(&id, cx),
            Act::Visible(name) => {
                let on = cx.value::<bool>().unwrap_or(true);
                Self::toggled(&mut self.hidden, name, !on);
            }
            Act::Counted(name) => {
                let on = cx.value::<bool>().unwrap_or(true);
                Self::toggled(&mut self.quiet, name, !on);
            }
            Act::Form => self.edit_draft(cx),
            Act::Submit => self.submit(cx),
            Act::Subscribe => self.subscribe(cx),
            Act::NewTodo => self.new_todo(cx),
            Act::OpenPage => widget::open_page(cx),
            Act::Due(due) => match due.id.as_str() {
                serve::REFRESH_TIMER => self.round(true, cx),
                serve::INBOX_TIMER => self.take_inbox(cx),
                _ => {}
            },
            Act::Clock(now) => {
                let moved = now.utc_offset_minutes != self.offset;
                self.offset = now.utc_offset_minutes;
                self.round(moved, cx);
                self.read_todos(cx);
            }
            Act::Woke => {
                self.round(false, cx);
                self.read_todos(cx);
            }
            Act::TodosChanged(_) => self.read_todos(cx),
            Act::PluginsChanged => self.check_plugins(cx),
            Act::Plugins(Ok(installed)) => self.keep_feeds_of(&installed),
            Act::Plugins(Err(_)) => {}
            Act::OldRead(found) => self.old_read(found, cx),
            Act::Todos(Ok(listing)) => self.todos = listing,
            Act::Todos(Err(_)) => self.todos = Listing::default(),
            Act::Read(source, outcome, secret) => self.read_done(source, outcome, secret, cx),
            Act::Added(outcome) => self.added(outcome, cx),
            Act::Done(Ok(())) => {}
            Act::Done(Err(failure)) => self.ui.notice = Some(Problem::with("calendar.failed", fetch::scrub(&failure.message, &[]))),
        }
        self.settle(cx);
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.prefs = prefs_of(cx);
        self.read_todos(cx);
        self.settle(cx);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command == "join"
            && let Some(link) = self.join_target(cx.now_ms() as i64)
        {
            self.open(link, cx);
        }
    }

    fn banner_closed(&mut self, id: &str, why: Closed, cx: &mut Cx<Act>) {
        if id == sync::HEALTH_BANNER {
            self.ui.banner_health = None;
        }
        if id == sync::MEETING_BANNER && matches!(why, Closed::Dismissed | Closed::Acted) {
            self.ui.shown_meeting = None;
        }
        self.settle(cx);
    }
}

impl Calendar {
    fn new_todo(&mut self, cx: &mut Cx<Act>) {
        let title = cx.value::<String>().unwrap_or_default().trim().to_owned();
        if title.is_empty() {
            return;
        }
        let today = civil::day_of(cx.local_ms() as i64);
        let day = self.ui.selected.unwrap_or(today).max(today);
        let add = Add::new(clipped(&title, 500)).with_date((day > today).then(|| civil::date_string(day)));
        if let Some(surface) = cx.surface().cloned() {
            cx.edit(&surface, page::TODO_INPUT, fuyu_plugin::api::Edit::Clear);
        }
        let todos = cx.service::<TodosV1>();
        cx.run(async move { todos.add(Caller::default(), add).await.map(drop) }, Act::Done);
    }
}

fuyu_plugin::export!(Calendar);
