mod access;
mod act;
mod book;
mod code;
mod dock;
mod feed;
mod flash;
mod hear;
mod inbox;
mod later;
mod mask;
mod notice;
mod old;
mod open;
mod page;
mod panel;
mod reader;
mod repair;
mod serve;
mod source;
#[cfg(test)]
mod tests;
mod uses;
mod widget;
mod words;

use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_contracts_messages::{MessagesV1, Post, Source};
use fuyu_contracts_plugins::commands::Plugin as Installed;
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::Trail;
use fuyu_plugin::{
    Closed, Cx, Env, Failure, Node, Plugin, Point, Row, Surface, Texts, Watch,
};
use fuyu_system_base::timer::{Cancel, Due, Every, TimerV1};
use fuyu_system_desktop::apps::App;
use fuyu_system_desktop::windows::Window;
use fuyu_system_integration::notify::{Access, Allowed, Badges, Notices, Rule, Sender};
use fuyu_system_machine::power::PowerV1;
use fuyu_system_machine::process::Output;
use serde::{Deserialize, Serialize};

use crate::uses::{PowerCalls, TimerCalls};
use crate::book::{Book, Marks};
use crate::dock::Dock;
use crate::flash::Flashes;
use crate::notice::Up;
use crate::open::{Outcome, Programs};
use crate::later::Put;
use crate::serve::{Service, Shared, Told};
use crate::source::{Picked, SOURCES};

pub const PAGE: &str = "main";
pub const FEED: &str = "feed";
pub const NEW: &str = "new";
pub const SAID: &str = "said";
pub const UNREAD: &str = "unread";
pub const HEADER: &str = "bell";

const HERE: &str = "here";
const YEAR_MS: u64 = 365 * 86_400_000;

#[derive(Default)]
enum Run {
    #[default]
    Asking,
    Going,
}

#[derive(Default)]
struct Today {
    day: i64,
    count: u32,
    last_ms: i64,
    last_source: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MessagesPlugin {
    marks: Marks,
    dock: BTreeMap<String, Dock>,
    picked: Vec<Picked>,
    #[serde(skip_serializing_if = "old::is_false")]
    imported: bool,
    #[serde(skip)]
    book: Book,
    #[serde(skip)]
    flashes: Flashes,
    #[serde(skip)]
    posters: BTreeMap<String, String>,
    #[serde(skip)]
    run: Run,
    #[serde(skip)]
    early_notices: Option<Notices>,
    #[serde(skip)]
    early_badges: Option<Badges>,
    #[serde(skip)]
    badge_texts: BTreeMap<String, String>,
    #[serde(skip)]
    access: Option<Access>,
    #[serde(skip)]
    asking: bool,
    #[serde(skip)]
    repairing: bool,
    #[serde(skip)]
    rules: Vec<Rule>,
    #[serde(skip)]
    others: Option<Watch>,
    #[serde(skip)]
    icons: Vec<String>,
    #[serde(skip)]
    badges: Option<Watch>,
    #[serde(skip)]
    flashing: Option<Watch>,
    #[serde(skip)]
    fronts: Option<Watch>,
    #[serde(skip)]
    front: Option<Option<App>>,
    #[serde(skip)]
    plugins: Option<Watch>,
    #[serde(skip)]
    installs: Option<Watch>,
    #[serde(skip)]
    programs: Programs,
    #[serde(skip)]
    locked: bool,
    #[serde(skip)]
    lock_known: bool,
    #[serde(skip)]
    missed: BTreeMap<String, u32>,
    #[serde(skip)]
    up: Option<Up>,
    #[serde(skip)]
    later: Vec<Put>,
    #[serde(skip)]
    bar: Option<Trail>,
    #[serde(skip)]
    staying_since: Option<u64>,
    #[serde(skip)]
    holding: bool,
    #[serde(skip)]
    today: Today,
    #[serde(skip)]
    filter: Option<String>,
    #[serde(skip)]
    chosen: Option<(String, String)>,
    #[serde(skip)]
    panel: bool,
    #[serde(skip)]
    senders: Vec<Sender>,
    #[serde(skip)]
    note: Option<(u64, String)>,
    #[serde(skip)]
    shared: Shared,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Filter(Option<String>),
    Choose(String, String),
    Back,
    Open(String, String),
    Copy(String, String),
    CopyCode(String, String),
    Later(String, String),
    See(Option<String>),
    SeeThread(String, String),
    Drop(String, String),
    Clear(Option<String>),
    Panel(bool),
    Pick(String),
    Ask,
    Repair,
    SystemSettings,
    Settings,
    Show(Option<String>),
    NoteGone,
    #[serde(skip)]
    OldRead(Result<Option<Vec<Picked>>, Failure>),
    #[serde(skip)]
    Known(bool),
    #[serde(skip)]
    Notices(Notices),
    #[serde(skip)]
    Badges(Badges),
    #[serde(skip)]
    BadgeGone(String),
    #[serde(skip)]
    Flashed(Window),
    #[serde(skip)]
    Flash(String, Option<App>),
    #[serde(skip)]
    Front(Option<App>),
    #[serde(skip)]
    Locked(bool),
    #[serde(skip)]
    Asked(Result<Allowed, Failure>),
    #[serde(skip)]
    Repaired(Result<Output, Failure>),
    #[serde(skip)]
    Senders(Result<Vec<Sender>, Failure>),
    #[serde(skip)]
    Posted(String, Post),
    #[serde(skip)]
    PluginsChanged,
    #[serde(skip)]
    ProgramsChanged,
    #[serde(skip)]
    Installed(Result<Vec<Installed>, Failure>),
    #[serde(skip)]
    Outcome(String, i64, Outcome),
    #[serde(skip)]
    Say(String),
    #[serde(skip)]
    Stayed,
    #[serde(skip)]
    Due(Due),
}

impl MessagesPlugin {
    pub fn sources(&self) -> Vec<Source> {
        self.shared.get().sources
    }

    pub fn told(&self) -> Told {
        self.shared.get()
    }

    pub(crate) fn name(&self, id: &str, env: &Env) -> String {
        if source::spec(id).is_some() {
            return env.t(&format!("source.{id}")).to_owned();
        }
        let picked = self
            .picked
            .iter()
            .find(|picked| picked.source() == id)
            .map(Picked::label);
        picked
            .or_else(|| self.posters.get(id).map(String::as_str))
            .filter(|name| !name.is_empty())
            .unwrap_or(id)
            .to_owned()
    }

    pub(crate) fn sources_on(&self, env: &Env) -> Vec<String> {
        let specs = SOURCES
            .iter()
            .filter(|spec| env.setting(spec.id))
            .map(|spec| spec.id.to_owned());
        let picked = self
            .picked
            .iter()
            .filter(|_| env.system() == "windows")
            .map(Picked::source);
        specs
            .chain(picked)
            .chain(self.posters.keys().cloned())
            .collect()
    }
}

pub(crate) fn now(env: &Env) -> i64 {
    i64::try_from(env.now_ms()).unwrap_or(i64::MAX)
}

pub(crate) fn offset(env: &Env) -> i64 {
    i64::try_from(env.local_ms()).unwrap_or(0) - now(env)
}

impl Plugin for MessagesPlugin {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        match surface.point {
            Point::Widget => widget::widget(self, env),
            Point::Header => widget::bell(self, env),
            _ => page::page(self, env.frame().width, env),
        }
    }

    fn rows(&self, _: &Surface, list: &str, from: u32, to: u32, env: &Env) -> Vec<Row> {
        if list == FEED {
            page::rows(self, from, to, env)
        } else {
            Vec::new()
        }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.provide::<MessagesV1>(Arc::new(Service {
            handle: cx.handle(),
            shared: self.shared.clone(),
        }));
        let timer = cx.service::<TimerCalls>();
        let going = async move {
            let known = timer
                .cancel(
                    Caller::default(),
                    Cancel {
                        id: HERE.to_owned(),
                    },
                )
                .await
                .unwrap_or(false);
            let every = Every {
                id: HERE.to_owned(),
                millis: YEAR_MS,
            };
            let _ = timer.every(Caller::default(), every).await;
            known
        };
        cx.run(going, Act::Known);
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(PowerV1::lock(), (), |()| Act::Locked(true));
        cx.watch(PowerV1::unlock(), (), |()| Act::Locked(false));
        let power = cx.service::<PowerCalls>();
        cx.run(
            async move { power.is_locked(Caller::default(), ()).await },
            |found| Act::Locked(found.is_ok_and(|found| found.locked)),
        );
        self.follow_sources(cx);
        self.import(cx);
        self.settle(cx);
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.follow_sources(cx);
        self.settle(cx);
    }

    fn banner_closed(&mut self, id: &str, _: Closed, _: &mut Cx<Act>) {
        if id == NEW {
            self.up = None;
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        self.take(act, cx);
        self.settle(cx);
    }
}

fuyu_plugin::export!(MessagesPlugin);
