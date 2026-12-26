mod act;
mod check;
mod clock;
mod gate;
mod json;
mod launch;
mod library;
mod map;
mod old;
mod page;
mod regex;
mod run;
mod schedule;
mod services;
mod share;
mod steps;
mod summary;
mod template;
mod timing;
mod transform;
mod url;
mod state;
mod zip;

use fuyu_contracts_island::Handed;
use fuyu_contracts_search::source::{Asked, Run};
use fuyu_plugin::api::{Point, Surface};
use fuyu_plugin::view::Row;
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Texts};
use fuyu_system_base::timer::Due;
use fuyu_system_input::hotkey::Hit;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::map::{Map, Set};

pub use check::{Problem, check as check_action};
pub use regex::{Fault, Regex};
pub use schedule::{Schedule, Trigger, next as next_run, parse_cron};
pub use share::{file_name, from_link, link};
pub use transform::{input_matches, transform as transform_text};

use library::Library;
use state::{Live, Screen};
use crate::services::{HotkeyV1, SearchSourceV1, TimerV1};

pub const ME: &str = "@fuyu/actions";
pub const PAGE: &str = "main";
pub const MOST_PINNED: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Field {
    Input,
    Draft,
    Paste,
    Every,
    At,
    Cron,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Home,
    Open(String),
    New,
    Edit(String),
    Import,
    Start { id: String, trial: bool },
    Typed(Field),
    Param(u64),
    Secret(u64),
    Confirm { ticket: u64, always: bool },
    Switch(String),
    Pin(String),
    Tile(String),
    Delete(String),
    Forget(String),
    Save,
    Preview,
    Accept,
    OpenWaiting,
    Dropped,
    Export(String),
    CopyLink(String),
    Stop(u64),
    Dismiss,
    CopyShown(usize),
    PasteShown(usize),
    TodoShown(usize),
    Settings(String),
    SaveSecret { id: String, name: String },
    ScheduleKind(String),
    SchedulePage(usize),
    ScheduleOption(String),
    AddSchedule(String),
    ScheduleSwitch(String),
    ScheduleDelete(String),
    ScheduleNow(String),
    #[serde(skip)]
    Done(u64, Box<run::Outcome>),
    #[serde(skip)]
    Step(u64, usize),
    #[serde(skip)]
    Slow(u64),
    #[serde(skip)]
    Listed(Box<launch::Request>, Result<Vec<String>, Failure>),
    #[serde(skip)]
    Selected(String, Option<String>),
    #[serde(skip)]
    Told(Option<String>),
    #[serde(skip)]
    Old(Result<Option<old::Found>, Failure>),
    #[serde(skip)]
    KeysOwed(bool),
    #[serde(skip)]
    Timer(Due),
    #[serde(skip)]
    Clock,
    #[serde(skip)]
    Hotkey(Hit),
    #[serde(skip)]
    Bound(String, Result<(), Failure>),
    #[serde(skip)]
    Wanted,
    #[serde(skip)]
    Indexed(Result<(), Failure>),
    #[serde(skip)]
    Search(Asked),
    #[serde(skip)]
    Picked(Run),
    #[serde(skip)]
    FromFile(Result<String, Failure>),
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Actions {
    library: Library,
    #[serde(skip_serializing_if = "Screen::too_big_to_keep")]
    screen: Screen,
    waiting: Vec<String>,
    old_done: bool,
    keys_owed: bool,
    key_tries: u8,
    ticket: u64,
    #[serde(skip)]
    live: Live,
}

impl Actions {
    pub(crate) fn zh(env: &Env) -> bool {
        env.locale().starts_with("zh")
    }

    pub(crate) fn now(env: &Env) -> i64 {
        i64::try_from(env.now_ms()).unwrap_or(i64::MAX)
    }

    pub(crate) fn offset(env: &Env) -> i32 {
        let millis = i64::try_from(env.local_ms()).unwrap_or(0) - Self::now(env);
        i32::try_from(millis / clock::MINUTE).unwrap_or(0)
    }

    pub(crate) fn runnable(&self, env: &Env) -> Set<String> {
        self.library.runnable(env.system())
    }

    pub(crate) fn values(map: &Map<String, Value>) -> Map<String, json::Json> {
        map.iter().map(|(key, value)| (key.clone(), json::parse(&value.to_string()).unwrap_or_default())).collect()
    }
}

impl Plugin for Actions {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        page::view(self, surface, env)
    }

    fn rows(&self, request: fuyu_plugin::RowsRequest<'_>) -> Vec<Row> {
        let fuyu_plugin::RowsRequest { list, from, to, env, .. } = request;
        if list == "actions" {
            page::rows(self, env, from, to)
        } else {
            Vec::new()
        }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(TimerV1::due(), (), Act::Timer);
        cx.watch(TimerV1::clock(), (), |_| Act::Clock);
        cx.watch(HotkeyV1::pressed(), (), Act::Hotkey);
        cx.watch(SearchSourceV1::wanted(), (), |()| Act::Wanted);
        cx.watch(SearchSourceV1::asked(), (), Act::Search);
        cx.watch(SearchSourceV1::run(), (), Act::Picked);
        if self.old_done {
            if self.keys_owed {
                self.carry_keys(cx);
            }
            self.changed(cx);
            self.plan(cx);
        } else {
            self.carry(cx);
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        self.apply(act, cx);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, _cx: &mut Cx<Act>) {
        if surface.point == Point::IslandPage && !visible {
            self.live.note = None;
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        match command {
            "new" => self.apply(Act::New, cx),
            "import" => match cx.value::<Handed>() {
                Some(handed) => self.handed(handed, cx),
                None if !self.is_busy() => self.apply(Act::Import, cx),
                None => {}
            },
            _ => {}
        }
    }
}

fuyu_plugin::export!(Actions);
