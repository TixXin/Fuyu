use fuyu_contracts_ai::ai::{Ai as _, AiV1, Piece, Status, Which};
use fuyu_contracts_ai::ask::{QuickAsk as _, AskV1, Open as AskOpen};
use fuyu_contracts_ai::translator::{Engines, Translate, Translated, Translator as _, TranslatorV1};
use fuyu_contracts_island::{Hold, IslandV1, Settings};
use fuyu_contracts_planner::todos::{Todos as _, TodosV1};
use fuyu_contracts_plugins::commands::{Command, Commands as _, CommandsV1, Plugin as InstalledPlugin};
use fuyu_contracts_search::search::{Open as SearchOpen, Search as _, SearchV1};
use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::view::Tone;
use fuyu_plugin::{Cx, Failure, each};
use fuyu_system_input::clipboard::{Clipboard as _, ClipboardV1, Content, Write};
use fuyu_system_input::selection::Selection;

use crate::actions::{
    AiAction, Availability, BuiltInAction, MAX_ANSWER_CHARS, MAX_QUESTION_CHARS,
    MAX_STORED_TEXT, MAX_TRANSLATE_TEXT, Problem, ResultAction, ai_request, custom_question_request, default_action_from_setting,
    problem_of, search_query_of, take_safe, todo_of,
};
use crate::stop::Stop;
use crate::system::{ACCESSIBILITY, Open, Shell as _, ShellV1};
use crate::{Act, ActiveRun, BoundKeys, CaptureIssue, PAGE, PluginAvailability, ResultView, RunState, ServiceState, StatusNote, TextActions, TranslatorState, surface};

const OWN: &str = "@fuyu/text-actions";
const SERVICES_PLUGIN: &str = "@fuyu/ai-services";
const ASK_PLUGIN: &str = "@fuyu/ask";
const TODOS_PLUGIN: &str = "@fuyu/todos";
const SEARCH_PLUGIN: &str = "@fuyu/search";

impl TextActions {
    pub(crate) fn next_seq(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }

    pub(crate) fn refresh_services(&self, cx: &mut Cx<Act>) {
        let ai = cx.client::<AiV1>();
        cx.run(async move { ai.status(Caller::default(), Which::default()).await }, Act::AiStatus);
        let translator = cx.client::<TranslatorV1>();
        cx.run(async move { translator.engines(Caller::default(), ()).await }, Act::Engines);
        let commands = cx.client::<CommandsV1>();
        let keys = commands.clone();
        cx.run(async move { commands.plugins(Caller::default(), ()).await }, Act::Plugins);
        cx.run(async move { keys.list(Caller::default(), ()).await }, Act::Commands);
    }

    pub(crate) fn availability(&self) -> Availability {
        let translate = !matches!(self.translator_ready, TranslatorState::Off)
            && !(matches!(self.translator_ready, TranslatorState::Unknown) && matches!(self.ai_status, ServiceState::Off));
        let ai = matches!(&self.ai_status, ServiceState::Ready(status) if status.ready);
        Availability { translate, ai, ask: self.plugins.ask, todo: self.plugins.todo, search: self.plugins.search }
    }

    pub(crate) fn needs_setup(&self) -> bool {
        match &self.ai_status {
            ServiceState::Ready(status) => !status.ready,
            ServiceState::NotConfigured => true,
            ServiceState::Unknown | ServiceState::Off => false,
        }
    }

    pub(crate) fn on_commands(&mut self, answer: Result<Vec<Command>, Failure>) {
        let Ok(commands) = answer else { return };
        let key = |id: &str| commands.iter().find(|one| one.plugin == OWN && one.id == id).and_then(|one| one.key.clone());
        self.keys = Some(BoundKeys { open: key("open"), explain: key("explain") });
    }

    pub(crate) fn on_ai_status(&mut self, answer: Result<Status, Failure>) {
        self.ai_status = match answer {
            Ok(status) => ServiceState::Ready(status),
            Err(failure) if failure.is(Failure::NOT_READY) => ServiceState::Off,
            Err(failure) if matches!(problem_of(&failure), Problem::NotConfigured { .. }) => ServiceState::NotConfigured,
            Err(failure) => {
                eprintln!("ai status failed: {}", failure.code);
                ServiceState::Unknown
            }
        };
    }

    pub(crate) fn on_engines(&mut self, answer: Result<Engines, Failure>) {
        self.translator_ready = match answer {
            Ok(_) => TranslatorState::Available,
            Err(failure) if failure.is(Failure::NOT_READY) => TranslatorState::Off,
            Err(failure) => {
                eprintln!("translator engines failed: {}", failure.code);
                TranslatorState::Unknown
            }
        };
    }

    pub(crate) fn on_plugins(&mut self, answer: Result<Vec<InstalledPlugin>, Failure>) {
        match answer {
            Ok(list) if !list.is_empty() => {
                self.plugins = PluginAvailability {
                    todo: list.iter().any(|plugin| plugin.id == TODOS_PLUGIN && plugin.on),
                    ask: list.iter().any(|plugin| plugin.id == ASK_PLUGIN && plugin.on),
                    search: list.iter().any(|plugin| plugin.id == SEARCH_PLUGIN && plugin.on),
                };
            }
            Ok(_) => {}
            Err(failure) if failure.is(Failure::NOT_READY) => {}
            Err(failure) => eprintln!("plugins list failed: {}", failure.code),
        }
    }

    pub(crate) fn set_hold(&mut self, held: bool, cx: &mut Cx<Act>) {
        if self.holding == held {
            return;
        }
        self.holding = held;
        let island = cx.service::<IslandV1>();
        let request = Hold::new(PAGE.to_owned(), held);
        cx.send(async move { island.hold(Caller::default(), request).await });
    }

    pub(crate) fn cancel_run(&mut self, cx: &mut Cx<Act>) {
        if let Some(active) = self.running.take() {
            active.stop.stop();
        }
        self.set_hold(false, cx);
    }

    pub(crate) fn flash(&mut self, text: String, tone: Tone) {
        let id = self.next_seq();
        self.note = Some(StatusNote { id, text, tone });
    }

    pub(crate) fn clear_note(&mut self) {
        self.note = None;
    }

    pub(crate) fn handle_selection(&mut self, selection: Selection, force_explain: bool, cx: &mut Cx<Act>) {
        if selection == Selection::Busy {
            return;
        }
        self.cancel_run(cx);
        self.result = None;
        self.copied_answer = None;
        self.clear_note();
        self.question_draft.clear();
        cx.edit(&surface(), crate::page::QUESTION_INPUT, Edit::Clear);
        self.refresh_services(cx);
        match selection {
            Selection::Text { text, cut, .. } => {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    self.selection.clear();
                    self.selection_cut = false;
                    self.issue = CaptureIssue::Nothing;
                    return;
                }
                let (stored, own_cut) = take_safe(trimmed, MAX_STORED_TEXT);
                self.selection = stored.to_owned();
                self.selection_cut = cut || own_cut;
                self.issue = CaptureIssue::None;
                let auto = if force_explain {
                    Some(BuiltInAction::Explain)
                } else {
                    let setting: String = cx.setting("defaultAction");
                    default_action_from_setting(&setting)
                };
                if let Some(action) = auto {
                    self.run_action(action, cx);
                }
            }
            Selection::Nothing => {
                self.selection.clear();
                self.selection_cut = false;
                self.issue = CaptureIssue::Nothing;
            }
            Selection::Elevated => {
                self.selection.clear();
                self.selection_cut = false;
                self.issue = CaptureIssue::Elevated;
            }
            Selection::Unsaved => {
                self.selection.clear();
                self.selection_cut = false;
                self.issue = CaptureIssue::Unsaved;
            }
            Selection::Unpermitted => {
                self.selection.clear();
                self.selection_cut = false;
                self.issue = CaptureIssue::Unpermitted;
            }
            _ => {}
        }
    }

    pub(crate) fn run_action(&mut self, action: BuiltInAction, cx: &mut Cx<Act>) {
        if self.selection.trim().is_empty() {
            return;
        }
        match action {
            BuiltInAction::Translate => self.start_translate(cx),
            BuiltInAction::Explain | BuiltInAction::Summarize | BuiltInAction::Rewrite => {
                if let Some(ai_action) = action.as_ai() {
                    self.start_ai(ai_action, cx);
                }
            }
            BuiltInAction::Ask => self.hand_to_ask(cx),
            BuiltInAction::Todo => self.save_todo(cx),
            BuiltInAction::Search => self.open_search(cx),
        }
    }

    fn start_translate(&mut self, cx: &mut Cx<Act>) {
        self.cancel_run(cx);
        self.copied_answer = None;
        self.clear_note();
        let text = self.selection.trim().to_owned();
        if text.chars().nth(MAX_TRANSLATE_TEXT).is_some() {
            self.result = Some(ResultView {
                action: Some(ResultAction::Translate),
                state: RunState::Failed,
                problem: Some(Problem::TooLongTranslate),
                ..ResultView::default()
            });
            return;
        }
        let id = self.next_seq();
        let stop = Stop::default();
        self.running = Some(ActiveRun { id, stop: stop.clone() });
        self.result = Some(ResultView {
            action: Some(ResultAction::Translate),
            state: RunState::Running,
            ..ResultView::default()
        });
        self.set_hold(true, cx);
        let translator = cx.client::<TranslatorV1>();
        let request = Translate::new(text);
        let work = stop.until(async move { translator.translate(Caller::default(), request).await });
        cx.run(work, move |answer| Act::Translated(id, answer));
    }

    pub(crate) fn on_translated(&mut self, id: u64, answer: Option<Result<Translated, Failure>>, cx: &mut Cx<Act>) {
        let current = self.running.as_ref().is_some_and(|active| active.id == id);
        if !current {
            return;
        }
        self.running = None;
        self.set_hold(false, cx);
        let Some(answer) = answer else {
            return;
        };
        let Some(result) = self.result.as_mut() else {
            return;
        };
        match answer {
            Ok(translated) => {
                let (kept, cut) = take_safe(&translated.text, MAX_ANSWER_CHARS);
                result.text = kept.to_owned();
                result.answer_cut = cut;
                result.state = RunState::Done;
                result.problem = None;
            }
            Err(failure) => {
                eprintln!("translate failed: {}", failure.code);
                result.state = RunState::Failed;
                result.problem = Some(problem_of(&failure));
            }
        }
    }

    fn start_ai(&mut self, action: AiAction, cx: &mut Cx<Act>) {
        let (request, cut) = ai_request(action, &self.selection, cx.locale());
        self.launch_ai(ResultAction::from_ai(action), request, cut, String::new(), cx);
    }

    pub(crate) fn start_custom_question(&mut self, raw: String, cx: &mut Cx<Act>) {
        if self.selection.trim().is_empty() {
            return;
        }
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return;
        }
        if trimmed.chars().nth(MAX_QUESTION_CHARS).is_some() {
            self.question_draft = raw;
            let message = cx.tf("status.questionTooLong", &[("n", &MAX_QUESTION_CHARS)]);
            self.flash(message, Tone::Warn);
            return;
        }
        let question = trimmed.to_owned();
        self.question_draft.clear();
        cx.edit(&surface(), crate::page::QUESTION_INPUT, Edit::Clear);
        let (request, cut) = custom_question_request(&question, &self.selection, cx.locale());
        self.launch_ai(ResultAction::Custom, request, cut, question, cx);
    }

    fn launch_ai(&mut self, action: ResultAction, request: fuyu_contracts_ai::ai::Ask, sent_cut: bool, question: String, cx: &mut Cx<Act>) {
        self.cancel_run(cx);
        self.copied_answer = None;
        self.clear_note();
        let id = self.next_seq();
        let stop = Stop::default();
        self.running = Some(ActiveRun { id, stop: stop.clone() });
        self.result = Some(ResultView {
            action: Some(action),
            state: RunState::Running,
            sent_cut,
            question,
            ..ResultView::default()
        });
        self.set_hold(true, cx);
        let ai = cx.client::<AiV1>();
        let handle = cx.handle();
        let piece_stop = stop.clone();
        let (out, handled) = each::<Piece>(move |piece| {
            if !piece_stop.is_stopped() {
                handle.post(Act::Piece(id, piece));
            }
        });
        let work = stop.until(async move {
            let outcome = ai.ask(Caller::default(), request, out).await;
            outcome.and_then(|()| handled.done())
        });
        cx.run(work, move |answer| Act::AiDone(id, answer));
    }

    pub(crate) fn on_piece(&mut self, id: u64, piece: Piece) {
        if !self.running.as_ref().is_some_and(|active| active.id == id) {
            return;
        }
        let Some(result) = self.result.as_mut() else {
            return;
        };
        match piece {
            Piece::From { local, .. } => result.local = Some(local),
            Piece::Text { text, .. } => {
                let current_chars = result.text.chars().count();
                if current_chars >= MAX_ANSWER_CHARS {
                    result.answer_cut = true;
                    return;
                }
                let room = MAX_ANSWER_CHARS - current_chars;
                let (part, cut) = take_safe(&text, room);
                result.text.push_str(part);
                if cut {
                    result.answer_cut = true;
                }
            }
            _ => {},
        }
    }

    pub(crate) fn on_ai_done(&mut self, id: u64, answer: Option<Result<(), Failure>>, cx: &mut Cx<Act>) {
        if !self.running.as_ref().is_some_and(|active| active.id == id) {
            return;
        }
        self.running = None;
        self.set_hold(false, cx);
        let Some(answer) = answer else {
            return;
        };
        let Some(result) = self.result.as_mut() else {
            return;
        };
        match answer {
            Ok(()) => {
                result.state = RunState::Done;
                result.problem = None;
            }
            Err(failure) => {
                eprintln!("ai ask failed: {}", failure.code);
                result.state = RunState::Failed;
                result.problem = Some(problem_of(&failure));
            }
        }
    }

    pub(crate) fn stop_current(&mut self, cx: &mut Cx<Act>) {
        self.cancel_run(cx);
        if let Some(result) = self.result.as_mut()
            && result.state == RunState::Running
        {
            if result.text.is_empty() {
                self.result = None;
            } else {
                result.state = RunState::Done;
            }
        }
    }

    pub(crate) fn on_hide(&mut self, cx: &mut Cx<Act>) {
        if self.running.is_none() {
            return;
        }
        self.cancel_run(cx);
        if let Some(result) = self.result.as_mut()
            && result.state == RunState::Running
        {
            if result.text.is_empty() {
                self.result = None;
            } else {
                result.state = RunState::Failed;
                result.problem = Some(Problem::CutOff);
            }
        }
    }

    pub(crate) fn clear_result(&mut self, cx: &mut Cx<Act>) {
        self.cancel_run(cx);
        self.result = None;
        self.copied_answer = None;
    }

    pub(crate) fn retry(&mut self, cx: &mut Cx<Act>) {
        let Some(last) = self.result.clone() else {
            return;
        };
        let Some(action) = last.action else {
            return;
        };
        self.refresh_services(cx);
        match action {
            ResultAction::Translate => self.start_translate(cx),
            ResultAction::Explain => self.start_ai(AiAction::Explain, cx),
            ResultAction::Summarize => self.start_ai(AiAction::Summarize, cx),
            ResultAction::Rewrite => self.start_ai(AiAction::Rewrite, cx),
            ResultAction::Custom => {
                if !last.question.trim().is_empty() {
                    let (request, cut) = custom_question_request(&last.question, &self.selection, cx.locale());
                    self.launch_ai(ResultAction::Custom, request, cut, last.question, cx);
                }
            }
        }
    }

    fn save_todo(&mut self, cx: &mut Cx<Act>) {
        let Some(todo) = todo_of(&self.selection) else {
            return;
        };
        self.clear_result(cx);
        let todos = cx.client::<TodosV1>();
        cx.run(async move { todos.add(Caller::default(), todo).await.map(|_| ()) }, Act::TodoAdded);
    }

    pub(crate) fn on_todo_added(&mut self, result: Result<(), Failure>, cx: &mut Cx<Act>) {
        match result {
            Ok(()) => self.flash(cx.t("status.savedTodo").to_owned(), Tone::Good),
            Err(failure) if failure.is(Failure::NOT_READY) => self.flash(cx.t("status.todosOff").to_owned(), Tone::Warn),
            Err(failure) => {
                let message = if failure.message.is_empty() { cx.t("status.failed").to_owned() } else { failure.message };
                self.flash(message, Tone::Danger);
            }
        }
    }

    fn hand_to_ask(&mut self, cx: &mut Cx<Act>) {
        let ask = cx.client::<AskV1>();
        let request = AskOpen::new().with_text(self.selection.clone());
        cx.run(async move { ask.open(Caller::default(), request).await }, Act::Handed);
    }

    pub(crate) fn on_handed(&mut self, result: Result<(), Failure>, cx: &mut Cx<Act>) {
        if let Err(failure) = result {
            eprintln!("quick ask failed: {}", failure.code);
            self.flash(cx.t("status.askOff").to_owned(), Tone::Danger);
        }
    }

    fn open_search(&mut self, cx: &mut Cx<Act>) {
        let query = search_query_of(&self.selection);
        let search = cx.client::<SearchV1>();
        cx.run(async move { search.open(Caller::default(), SearchOpen::new().with_text(query)).await }, Act::Searched);
    }

    pub(crate) fn on_searched(&mut self, result: Result<(), Failure>, cx: &mut Cx<Act>) {
        if let Err(failure) = result {
            let message = if failure.is(Failure::NOT_READY) {
                cx.t("status.searchOff").to_owned()
            } else if failure.message.is_empty() {
                cx.t("status.failed").to_owned()
            } else {
                failure.message
            };
            self.flash(message, Tone::Danger);
        }
    }

    pub(crate) fn copy_result(&mut self, cx: &mut Cx<Act>) {
        let Some(answer) = self.result.as_ref().map(|result| result.text.clone()).filter(|text| !text.is_empty()) else {
            return;
        };
        let id = self.next_seq();
        self.copy_seq = id;
        let clipboard = cx.client::<ClipboardV1>();
        let write = Write::new(Content::text(answer.clone())).with_unrecorded(false);
        cx.run(async move { clipboard.write(Caller::default(), write).await }, move |result| Act::Copied(id, answer, result));
    }

    pub(crate) fn on_copied(&mut self, id: u64, copied: String, result: Result<(), Failure>, cx: &mut Cx<Act>) {
        if id != self.copy_seq {
            return;
        }
        match result {
            Ok(()) => {
                if self.result.as_ref().is_some_and(|current| current.text == copied) {
                    self.copied_answer = Some(copied);
                }
                self.flash(cx.t("status.copied").to_owned(), Tone::Good);
            }
            Err(_) => self.flash(cx.t("status.copyFailed").to_owned(), Tone::Danger),
        }
    }

    pub(crate) fn open_ai_settings(&mut self, cx: &mut Cx<Act>) {
        let island = cx.service::<IslandV1>();
        let request = Settings::new().with_plugin(SERVICES_PLUGIN.to_owned());
        cx.run(async move { island.settings(Caller::default(), request).await }, Act::SettingsOpened);
    }

    pub(crate) fn on_settings_opened(&mut self, result: Result<(), Failure>, cx: &mut Cx<Act>) {
        if let Err(failure) = result {
            eprintln!("settings failed: {}", failure.code);
            let key = if cx.system() == "macos" { "status.settingsFailedMac" } else { "status.settingsFailed" };
            self.flash(cx.t(key).to_owned(), Tone::Warn);
        }
    }

    pub(crate) fn open_system_settings(cx: &mut Cx<Act>) {
        let shell = cx.client::<ShellV1>();
        let request = Open { target: ACCESSIBILITY.to_owned() };
        cx.run(async move { shell.open(Caller::default(), request).await }, Act::SystemSettingsOpened);
    }

    pub(crate) fn on_system_settings_opened(&mut self, result: Result<(), Failure>, cx: &mut Cx<Act>) {
        if let Err(failure) = result {
            eprintln!("system settings failed: {}", failure.code);
            self.flash(cx.t("status.systemSettingsFailed").to_owned(), Tone::Warn);
        }
    }
}
