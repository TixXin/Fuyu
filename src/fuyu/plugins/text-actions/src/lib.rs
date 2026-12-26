pub mod actions;
pub mod page;
mod run;
mod stop;
mod system;

use fuyu_contracts_ai::ai::{AiV1, Piece, Status};
use fuyu_contracts_ai::translator::{Engines, Translated, TranslatorV1};
use fuyu_contracts_plugins::commands::{Command, CommandsV1, Plugin as InstalledPlugin};
use fuyu_plugin::view::{Tone, column};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface, Texts};
use fuyu_system_input::selection::Selection;
use serde::{Deserialize, Serialize};

use crate::actions::{BuiltInAction, Problem, ResultAction};
use crate::stop::Stop;

pub const PAGE: &str = "main";

pub fn surface() -> Surface {
    Surface::page(PAGE)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CaptureIssue {
    #[default]
    None,
    Nothing,
    Elevated,
    Unsaved,
    Unpermitted,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunState {
    #[default]
    Idle,
    Running,
    Done,
    Failed,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResultView {
    pub action: Option<ResultAction>,
    pub state: RunState,
    pub text: String,
    pub local: Option<bool>,
    pub problem: Option<Problem>,
    pub sent_cut: bool,
    pub answer_cut: bool,
    pub question: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusNote {
    pub id: u64,
    pub text: String,
    pub tone: Tone,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum ServiceState<T> {
    #[default]
    Unknown,
    Off,
    NotConfigured,
    Ready(T),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum TranslatorState {
    #[default]
    Unknown,
    Off,
    Available,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PluginAvailability {
    pub todo: bool,
    pub search: bool,
    pub ask: bool,
}

impl Default for PluginAvailability {
    fn default() -> Self {
        Self { todo: true, search: true, ask: false }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct BoundKeys {
    pub open: Option<String>,
    pub explain: Option<String>,
}

pub(crate) struct ActiveRun {
    pub id: u64,
    pub stop: Stop,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TextActions {
    #[serde(skip)]
    pub selection: String,
    #[serde(skip)]
    pub selection_cut: bool,
    #[serde(skip)]
    pub issue: CaptureIssue,
    #[serde(skip)]
    pub result: Option<ResultView>,
    #[serde(skip)]
    pub question_draft: String,
    #[serde(skip)]
    pub copied_answer: Option<String>,
    #[serde(skip)]
    pub note: Option<StatusNote>,
    #[serde(skip)]
    pub(crate) ai_status: ServiceState<Status>,
    #[serde(skip)]
    pub(crate) translator_ready: TranslatorState,
    #[serde(skip)]
    pub(crate) plugins: PluginAvailability,
    #[serde(skip)]
    pub(crate) keys: Option<BoundKeys>,
    #[serde(skip)]
    pub(crate) running: Option<ActiveRun>,
    #[serde(skip)]
    pub(crate) holding: bool,
    #[serde(skip)]
    pub(crate) seq: u64,
    #[serde(skip)]
    pub(crate) copy_seq: u64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    selection: String,
    selection_cut: bool,
    question: String,
    result: Option<ResultView>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Run(BuiltInAction),
    QuestionTyped,
    QuestionSubmit,
    AskCustom,
    Copy,
    Clear,
    StopRun,
    Retry,
    OpenSettings,
    OpenSystemSettings,
    NoteGone,
    #[serde(skip)]
    AiStatus(Result<Status, Failure>),
    #[serde(skip)]
    Engines(Result<Engines, Failure>),
    #[serde(skip)]
    Plugins(Result<Vec<InstalledPlugin>, Failure>),
    #[serde(skip)]
    Commands(Result<Vec<Command>, Failure>),
    #[serde(skip)]
    ServicesChanged,
    #[serde(skip)]
    PluginsChanged,
    #[serde(skip)]
    Piece(u64, Piece),
    #[serde(skip)]
    AiDone(u64, Option<Result<(), Failure>>),
    #[serde(skip)]
    Translated(u64, Option<Result<Translated, Failure>>),
    #[serde(skip)]
    TodoAdded(Result<(), Failure>),
    #[serde(skip)]
    Searched(Result<(), Failure>),
    #[serde(skip)]
    Handed(Result<(), Failure>),
    #[serde(skip)]
    Copied(u64, String, Result<(), Failure>),
    #[serde(skip)]
    SettingsOpened(Result<(), Failure>),
    #[serde(skip)]
    SystemSettingsOpened(Result<(), Failure>),
}

impl Plugin for TextActions {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(AiV1::changed(), (), |()| Act::ServicesChanged);
        cx.watch(TranslatorV1::changed(), (), |()| Act::ServicesChanged);
        cx.watch(CommandsV1::changed(), (), |()| Act::PluginsChanged);
        self.refresh_services(cx);
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        if surface.id == PAGE { self.page(env) } else { column(Vec::<Node>::new()).into() }
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if surface.id != PAGE {
            return;
        }
        if visible {
            self.refresh_services(cx);
        } else {
            self.on_hide(cx);
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        let Ok(Some(selection)) = cx.try_value::<Selection>() else { return };
        if selection == Selection::Unknown { return; }
        match command {
            "open" => self.handle_selection(selection, false, cx),
            "explain" => self.handle_selection(selection, true, cx),
            _ => {}
        }
    }

    fn in_memory(&self) -> Option<serde_json::Value> {
        let result = self.result.as_ref().filter(|result| result.state != RunState::Running);
        if self.selection.is_empty() && self.question_draft.is_empty() && result.is_none() {
            return None;
        }
        serde_json::to_value(Kept {
            selection: self.selection.clone(),
            selection_cut: self.selection_cut,
            question: self.question_draft.clone(),
            result: result.cloned(),
        })
        .ok()
    }

    fn bring_back(&mut self, kept: serde_json::Value) {
        let kept: Kept = serde_json::from_value(kept).unwrap_or_default();
        self.selection = kept.selection;
        self.selection_cut = kept.selection_cut;
        self.question_draft = kept.question;
        self.result = kept.result;
    }

    fn stop(&mut self, cx: &mut Cx<Act>) {
        self.cancel_run(cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Run(action) => self.run_action(action, cx),
            Act::QuestionTyped => self.question_draft = cx.value().unwrap_or_default(),
            Act::QuestionSubmit => {
                let raw: String = cx.value().unwrap_or_else(|| self.question_draft.clone());
                self.start_custom_question(raw, cx);
            }
            Act::AskCustom => {
                let raw = self.question_draft.clone();
                self.start_custom_question(raw, cx);
            }
            Act::Copy => self.copy_result(cx),
            Act::Clear => self.clear_result(cx),
            Act::StopRun => self.stop_current(cx),
            Act::Retry => self.retry(cx),
            Act::OpenSettings => self.open_ai_settings(cx),
            Act::OpenSystemSettings => Self::open_system_settings(cx),
            Act::NoteGone => {
                let gone: String = cx.value().unwrap_or_default();
                if self.note.as_ref().is_some_and(|note| format!("note-{}", note.id) == gone) {
                    self.note = None;
                }
            }
            Act::AiStatus(answer) => self.on_ai_status(answer),
            Act::Engines(answer) => self.on_engines(answer),
            Act::Plugins(answer) => self.on_plugins(answer),
            Act::Commands(answer) => self.on_commands(answer),
            Act::ServicesChanged | Act::PluginsChanged => self.refresh_services(cx),
            Act::Piece(id, piece) => self.on_piece(id, piece),
            Act::AiDone(id, answer) => self.on_ai_done(id, answer, cx),
            Act::Translated(id, answer) => self.on_translated(id, answer, cx),
            Act::TodoAdded(result) => self.on_todo_added(result, cx),
            Act::Handed(result) => self.on_handed(result, cx),
            Act::Searched(result) => self.on_searched(result, cx),
            Act::Copied(id, copied, result) => self.on_copied(id, copied, result, cx),
            Act::SettingsOpened(result) => self.on_settings_opened(result, cx),
            Act::SystemSettingsOpened(result) => self.on_system_settings_opened(result, cx),
        }
    }
}

fuyu_plugin::export!(TextActions);
