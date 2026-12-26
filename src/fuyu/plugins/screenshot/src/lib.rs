pub mod actions;
mod deliver;
mod give;
pub mod history;
pub mod last;
mod library;
pub mod notice;
pub mod old;
mod page;
pub mod redact;
mod run_action;
pub mod save;
mod shoot;
mod translate;
mod trigger;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use fuyu_contracts_capture::screenshots::Take;
use fuyu_contracts_plugins::commands::{Command, CommandsV1, Plugin as Installed};
use fuyu_plugin::api::Point as Place;
use fuyu_plugin::{Closed, Cx, Env, Failure, Node, Plugin, Row, Surface, Texts};
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_capture::pick::{Open, Picked, ScreenPickV1, Style};
use fuyu_system_capture::screen::{Displays, Rect};
use fuyu_system_desktop::windows::Window;
use fuyu_system_image::ocr::Recognized;
use fuyu_system_input::hotkey::{Hit, HotkeyV1};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::actions::{PreparedRun, RunSlot, SharedBook};
use crate::deliver::Delivered;
use crate::give::{SharedTickets, TakeFinished};
use crate::history::{Entry, Pool};
use crate::last::Last;
use crate::notice::CardInfo;
use crate::shoot::{Mode, Want};

const LIST: &str = "history";
const SEARCH: &str = "search";

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Screenshot {
    history: Vec<Entry>,
    last: Last,
    hints: Option<bool>,
    hints_setting: bool,
    style: Option<Style>,
    style_setting: Option<Style>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    imported: bool,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    imported_files: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pending_adopted: BTreeMap<String, Value>,
    #[serde(skip)]
    adopted: BTreeMap<String, Value>,
    #[serde(skip)]
    old_queue: VecDeque<old::Candidate>,
    #[serde(skip)]
    brought: bool,
    #[serde(default, skip_serializing_if = "SharedBook::is_empty")]
    actions: SharedBook,
    #[serde(skip)]
    opening: Option<Want>,
    #[serde(skip)]
    current: Option<(u64, Want)>,
    #[serde(skip)]
    delay: Option<u64>,
    #[serde(skip)]
    query: String,
    #[serde(skip)]
    reading: bool,
    #[serde(skip)]
    cannot_read: bool,
    #[serde(skip)]
    told_latin: bool,
    #[serde(skip)]
    print_screen: bool,
    #[serde(skip)]
    region_key: Option<String>,
    #[serde(skip)]
    asked_wanted: bool,
    #[serde(skip)]
    preparing: BTreeSet<(String, String, String)>,
    #[serde(skip)]
    card: Option<CardInfo>,
    #[serde(skip)]
    reserved_history: Pool,
    #[serde(skip)]
    reserved_saves: Pool,
    #[serde(skip)]
    tickets: SharedTickets,
    #[serde(skip)]
    translation: Option<translate::Translation>,
    #[serde(skip)]
    stamp: u64,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Shoot,
    Search,
    Copy(String),
    HistoryAction(String, String, String),
    Delete(String),
    Forget,
    CardAction(String, String),
    OpenFolder(String),
    CardDragged,
    CancelDelay,
    #[serde(skip)]
    Front(Box<Open>, Result<Option<Window>, Failure>),
    #[serde(skip)]
    Displays(Result<Displays, Failure>),
    #[serde(skip)]
    Opened(Result<u64, Failure>),
    #[serde(skip)]
    Picked(Picked),
    #[serde(skip)]
    Delivered(Box<Delivered>),
    #[serde(skip)]
    Redacted(u64, Result<Vec<Rect>, Failure>),
    #[serde(skip)]
    Colored(u64, String, Result<(), Failure>),
    #[serde(skip)]
    Copied(String, Result<bool, Failure>),
    #[serde(skip)]
    Removed(String, Result<(), Failure>),
    #[serde(skip)]
    Forgot(Result<(), Failure>),
    #[serde(skip)]
    Read(String, Result<Recognized, Failure>),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Counting(Result<(), Failure>),
    #[serde(skip)]
    Pressed(Hit),
    #[serde(skip)]
    Claimed(Result<(), Failure>),
    #[serde(skip)]
    KeysChanged,
    #[serde(skip)]
    Commands(Result<Vec<Command>, Failure>),
    #[serde(skip)]
    Plugins(u64, Result<Vec<Installed>, Failure>),
    #[serde(skip)]
    ActionsChanged,
    #[serde(skip)]
    PreparedRun(Box<PreparedRun>),
    #[serde(skip)]
    ActionRan(Box<RunSlot>, Option<String>, String),
    #[serde(skip)]
    BeginTake(u64, Take),
    #[serde(skip)]
    EndTake(u64, Box<Result<TakeFinished, Failure>>),
    #[serde(skip)]
    Words(u64, Result<Recognized, Failure>),
    #[serde(skip)]
    Translated(u64, Vec<translate::Piece>, Result<String, Failure>),
    #[serde(skip)]
    OldPlanned(Result<old::Planned, Failure>),
    #[serde(skip)]
    OldBatch(old::BatchOutcome),
}

impl Screenshot {
    pub(crate) fn setting<T: DeserializeOwned + Default>(&self, env: &Env, key: &str) -> T {
        self.adopted
            .get(key)
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_else(|| env.setting(key))
    }
}

impl Plugin for Screenshot {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        if surface.point == Place::IslandPage {
            self.page(env)
        } else {
            fuyu_plugin::view::column(Vec::<Node>::new()).into()
        }
    }

    fn rows(&self, request: fuyu_plugin::RowsRequest<'_>) -> Vec<Row> {
        let fuyu_plugin::RowsRequest { list, from, to, env, .. } = request;
        if list == LIST { self.history_rows(env, from, to) } else { Vec::new() }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        if !self.imported && !self.pending_adopted.is_empty() {
            self.adopted = self.pending_adopted.clone();
        }
        cx.watch(ScreenPickV1::picked(), (), Act::Picked);
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(HotkeyV1::pressed(), (), Act::Pressed);
        cx.watch(CommandsV1::changed(), (), |()| Act::KeysChanged);
        self.start_actions(cx);
        self.start_give(cx);
        self.ask_commands(cx);
        self.hints_setting = self.setting(cx, "shortcutPanel");
        self.follow_style(cx);
        self.claim_print_screen(cx);
        if self.imported || self.imported_files.is_empty() {
            self.prune(cx);
            self.read_next(cx);
        }
        self.import(cx);
    }

    fn banner_closed(&mut self, id: &str, why: Closed, _cx: &mut Cx<Act>) {
        if id == notice::ID && why != Closed::Acted {
            self.card = None;
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.adopted.clear();
        self.pending_adopted.clear();
        let hints: bool = self.setting(cx, "shortcutPanel");
        if hints != self.hints_setting {
            self.hints_setting = hints;
            self.hints = None;
        }
        self.follow_style(cx);
        self.claim_print_screen(cx);
        self.prune(cx);
        self.read_next(cx);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        let mode = match command {
            "region" => Mode::Region,
            "copy" => Mode::Copy,
            "text" => Mode::Text,
            "fullscreen" => Mode::Fullscreen,
            "last" => Mode::Last,
            "long" => Mode::Long,
            "delayed" => return self.delayed(cx),
            _ => return,
        };
        self.shoot(mode, cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Shoot => self.shoot(Mode::Region, cx),
            Act::Search => self.query = cx.value().unwrap_or_default(),
            Act::Copy(name) => self.copy_entry(name, cx),
            Act::HistoryAction(name, plugin, action) => self.run_history_action(name, plugin, action, cx),
            Act::Delete(name) => self.delete(name, cx),
            Act::Forget => self.forget(cx),
            Act::CardAction(plugin, action) => self.run_card_action(plugin, action, cx),
            Act::OpenFolder(path) => Self::open_folder(path, cx),
            Act::CardDragged => self.hide_card(cx),
            Act::CancelDelay => self.cancel_delay(cx),
            Act::Front(open, front) => self.front(*open, front, cx),
            Act::Displays(told) => self.told_displays(told, cx),
            Act::Opened(opened) => self.opened(opened, cx),
            Act::Picked(picked) => self.picked(picked, cx),
            Act::Delivered(delivered) => self.delivered(*delivered, cx),
            Act::Redacted(session, areas) => self.redacted(session, areas, cx),
            Act::Colored(session, color, Ok(())) => {
                let notice = cx.tf("cover.colorCopied", &[("color", &color)]);
                self.go_on(session, notice, cx);
            }
            Act::Colored(session, _, Err(failure)) => {
                eprintln!("the colour was not copied: {failure}");
                let notice = cx.t("notice.notCopied").to_owned();
                self.go_on(session, notice, cx);
            }
            Act::Copied(name, copied) => self.copied(&name, copied, cx),
            Act::Removed(name, removed) => self.removed(&name, removed, cx),
            Act::Forgot(removed) => self.forgot(removed, cx),
            Act::Read(name, text) => self.read(&name, text, cx),
            Act::Due(due) => self.due(&due.id, cx),
            Act::Counting(set) => self.counting(set, cx),
            Act::Pressed(hit) => {
                if hit.id == trigger::PRINT_SCREEN {
                    self.shoot(Mode::Region, cx);
                }
            }
            Act::Claimed(claimed) => self.claimed(claimed, cx),
            Act::KeysChanged => self.ask_commands(cx),
            Act::Commands(commands) => self.told_key(commands),
            Act::OldPlanned(planned) => self.old_planned(planned, cx),
            Act::OldBatch(batch) => self.old_batch(batch, cx),
            Act::Plugins(stamp, plugins) => self.told_plugins(stamp, plugins, cx),
            Act::ActionsChanged => self.refresh_card_buttons(cx),
            Act::PreparedRun(prepared) => self.prepared_run(*prepared, cx),
            Act::ActionRan(slot, problem, message) => self.action_ran(*slot, problem, message, cx),
            Act::BeginTake(ticket, request) => self.begin_take(ticket, request, cx),
            Act::EndTake(ticket, done) => self.end_take(ticket, *done, cx),
            Act::Words(stamp, text) => self.words(stamp, text, cx),
            Act::Translated(stamp, batch, answer) => self.translated(stamp, batch, answer, cx),
        }
    }
}

fuyu_plugin::export!(Screenshot);
