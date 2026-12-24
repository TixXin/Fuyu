use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_contracts_ai::ai::AiV1;
use fuyu_contracts_ai::translator::TranslatorV1;
use fuyu_contracts_island::{IslandV1, Open as IslandOpen};
use fuyu_contracts_planner::notes::NotesV1;
use fuyu_contracts_planner::todos::TodosV1;
use fuyu_contracts_plugins::commands::CommandsV1;
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Banner, Tone};
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::timer::{TimerV1, Wait};
use fuyu_system_data::fs::FsV1;
use fuyu_system_input::clipboard::ClipboardV1;
use fuyu_system_input::paste::PasteV1;
use fuyu_system_integration::shell::ShellIntegrationV1;
use fuyu_system_machine::process::ProcessV1;
use fuyu_system_machine::secrets::{List, SecretsV1};
use fuyu_system_net::net::NetV1;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::check::{check, input_of};
use crate::gate::{Why, content_print, digest, resolve_params, trust_of, why_ask};
use crate::json::{self, Json};
use crate::run::{Control, Job, Outcome, run};
use crate::schedule::{LastRun, RunState};
use crate::state::{Asking, Card, Running, Screen};
use crate::steps::{self, Host};
use crate::summary::summarize;
use crate::transform::js_trim;
use crate::{Act, Actions, PAGE};

pub const BANNER: &str = "result";
const SLOW_MS: u64 = 600;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Via {
    #[default]
    Island,
    Trial,
    Search,
    Hotkey,
    Widget,
    Schedule,
}

impl Via {
    pub fn on_page(self) -> bool {
        matches!(self, Via::Island | Via::Trial)
    }

    pub fn from_outside(self) -> bool {
        matches!(self, Via::Hotkey | Via::Widget)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticket {
    pub schedule: String,
    pub at: Option<i64>,
    pub catch_up: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Request {
    pub id: String,
    pub from: Via,
    pub text: Option<String>,
    pub params: Option<BTreeMap<String, Value>>,
    pub approved: Option<String>,
    pub always: bool,
    pub checked: bool,
    pub missing: Vec<String>,
    pub ticket: Option<Ticket>,
}

impl Request {
    pub fn new(id: impl Into<String>, from: Via) -> Self {
        Self { id: id.into(), from, ..Self::default() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launched {
    Started,
    Asking,
    Refused(&'static str),
}

pub fn secret_prefix(id: &str) -> String {
    digest(id)[..12].to_owned()
}

fn read_input(kind: &str, text: &str) -> Result<Json, &'static str> {
    Ok(match kind {
        "json" => json::parse(text).map_err(|_| "refused.bad_json")?,
        "files" => Json::Arr(text.lines().map(js_trim).filter(|line| !line.is_empty()).map(|line| Json::Str(line.into())).collect()),
        _ => Json::Str(text.into()),
    })
}

fn host(cx: &Cx<Act>) -> Host {
    Host {
        net: cx.service::<NetV1>(),
        process: cx.service::<ProcessV1>(),
        secrets: cx.service::<SecretsV1>(),
        clipboard: cx.service::<ClipboardV1>(),
        paste: cx.service::<PasteV1>(),
        open: cx.service::<ShellIntegrationV1>(),
        translator: cx.service::<TranslatorV1>(),
        ai: cx.service::<AiV1>(),
        todos: cx.service::<TodosV1>(),
        notes: cx.service::<NotesV1>(),
        commands: cx.service::<CommandsV1>(),
        timer: cx.service::<TimerV1>(),
        files: cx.service::<FsV1>(),
    }
}

impl Actions {
    pub(crate) fn launch(&mut self, mut request: Request, cx: &mut Cx<Act>) -> Launched {
        let entry = match self.library.available(&request.id, cx.system(), request.from == Via::Trial) {
            Ok(entry) => entry.clone(),
            Err(why) => return self.refuse(&request, why.key(), cx),
        };
        let doc = entry.doc();
        if !check(&doc).is_empty() {
            return self.refuse(&request, "refused.broken", cx);
        }
        if let Err(key) = steps::supported(&doc) {
            return self.refuse(&request, key, cx);
        }
        let kind = input_of(&doc);
        let input = match (kind, &request.text) {
            ("none", _) => Some(Json::Null),
            (_, None) => None,
            ("text" | "url", Some(text)) if js_trim(text).is_empty() => return self.refuse(&request, "refused.no_input", cx),
            (kind, Some(text)) => match read_input(kind, text) {
                Ok(input) => Some(input),
                Err(key) => return self.refuse(&request, key, cx),
            },
        };
        let params = resolve_params(&doc, request.params.as_ref(), &entry.remembered);
        if !request.checked && !steps::secrets_of(&doc).is_empty() {
            let secrets = cx.service::<SecretsV1>();
            cx.run(
                async move { secrets.list(Caller::default(), List::default()).await.map(|found| found.names) },
                move |names| Act::Listed(Box::new(request), names),
            );
            return Launched::Started;
        }
        let summary = summarize(&doc);
        let print = content_print(&doc);
        let why = why_ask(entry.origin, &summary, &print, entry.trust.as_ref());
        let approved = request.approved.as_deref() == Some(print.as_str());
        let why = why.filter(|_| !approved);
        let Some(input) = input.filter(|_| params.ask.is_empty() && request.missing.is_empty() && why.is_none()) else {
            return self.ask(request, why, print, params.values, cx);
        };
        if let Some(entry) = self.library.actions.get_mut(&request.id) {
            entry.remembered.extend(params.keep);
            if approved {
                entry.trust = Some(trust_of(&summary, request.always, entry.trust.as_ref(), &print));
                self.changed(cx);
            }
        }
        request.approved = None;
        request.missing.clear();
        self.begin(request, doc, input, &params.values, cx);
        Launched::Started
    }

    pub(crate) fn listed(&mut self, mut request: Request, names: Result<Vec<String>, Failure>, cx: &mut Cx<Act>) {
        let Some(entry) = self.library.actions.get(&request.id) else { return };
        let names = match names {
            Ok(names) => names,
            Err(_) => {
                self.refuse(&request, "refused.secrets", cx);
                return;
            }
        };
        let prefix = secret_prefix(&request.id);
        request.missing = steps::secrets_of(&entry.doc()).into_iter().filter(|name| !names.contains(&format!("{prefix}.{name}"))).collect();
        request.checked = true;
        let from = request.from;
        if self.launch(request, cx) == Launched::Asking && from.from_outside() {
            self.show_page(cx);
        }
    }

    pub(crate) fn show_page(&mut self, cx: &mut Cx<Act>) {
        let island = cx.service::<IslandV1>();
        cx.send(async move { island.open(Caller::default(), IslandOpen { page: PAGE.into() }).await });
    }

    fn ask(&mut self, request: Request, why: Option<Why>, print: String, params: BTreeMap<String, Value>, cx: &mut Cx<Act>) -> Launched {
        if request.from == Via::Schedule {
            let key = if why.is_some() {
                "blocked.confirm"
            } else if !request.missing.is_empty() {
                "blocked.secrets"
            } else {
                "blocked.params"
            };
            self.record(&request, RunState::Blocked, Some(cx.t(key).to_owned()), cx);
            return Launched::Refused(key);
        }
        self.ticket += 1;
        let missing = request.missing.clone();
        let text = request.text.clone().unwrap_or_default();
        let from = request.from;
        self.live.card = None;
        self.live.secret_drafts.clear();
        self.screen = Screen::Ask(Box::new(Asking { request, ticket: self.ticket, why, print, text, params, missing }));
        if from.from_outside() {
            self.show_page(cx);
        }
        Launched::Asking
    }

    pub(crate) fn refuse(&mut self, request: &Request, key: &'static str, cx: &mut Cx<Act>) -> Launched {
        let title = self.library.title(&request.id, Actions::zh(cx));
        let message = cx.t(key).to_owned();
        match request.from {
            Via::Schedule => self.record(request, RunState::Blocked, Some(message), cx),
            Via::Hotkey | Via::Widget => cx.banner(BANNER, &Banner { title, body: message, tone: Tone::Warn, ..Banner::default() }),
            Via::Island | Via::Trial | Via::Search => self.live.note = Some(format!("{title}: {message}")),
        }
        Launched::Refused(key)
    }

    fn begin(&mut self, request: Request, doc: Value, input: Json, params: &BTreeMap<String, Value>, cx: &mut Cx<Act>) {
        self.live.next += 1;
        let run_id = self.live.next;
        let control = Arc::new(Control::default());
        let job = Job {
            input_kind: input_of(&doc).into(),
            doc,
            input,
            params: Actions::values(params),
            secret_prefix: secret_prefix(&request.id),
            mac: cx.system() == "macos",
            zh: Actions::zh(cx),
            now_ms: Actions::now(cx),
            offset_min: Actions::offset(cx),
        };
        let title = self.library.title(&request.id, job.zh);
        if request.from.on_page() {
            self.live.card = None;
        }
        self.live.note = None;
        let from = request.from;
        self.live.runs.insert(run_id, Running { request, title, control: control.clone(), step: 0 });
        let host = Arc::new(host(cx));
        let handle = cx.handle();
        cx.run(run(host, job, control, move |step| handle.post(Act::Step(run_id, step))), move |outcome| Act::Done(run_id, Box::new(outcome)));
        if !from.on_page() {
            let timer = cx.service::<TimerV1>();
            cx.run(async move { timer.wait(Caller::default(), Wait { millis: SLOW_MS }).await }, move |_| Act::Slow(run_id));
        }
    }

    pub(crate) fn record(&mut self, request: &Request, state: RunState, error: Option<String>, cx: &mut Cx<Act>) {
        let Some(ticket) = &request.ticket else { return };
        let now = Actions::now(cx);
        let title = self.library.title(&request.id, Actions::zh(cx));
        let Some(schedule) = self.library.schedules.iter_mut().find(|schedule| schedule.id == ticket.schedule) else { return };
        schedule.last_run = Some(LastRun { at: now, scheduled_at: ticket.at, state, error: error.clone(), catch_up: ticket.catch_up });
        if schedule.notify_on_failure && matches!(state, RunState::Failed | RunState::Blocked) {
            let body = error.unwrap_or_default();
            cx.banner(BANNER, &Banner { title, body, tone: Tone::Warn, ..Banner::default() });
        }
    }

    pub(crate) fn done(&mut self, run_id: u64, outcome: Outcome, cx: &mut Cx<Act>) {
        let Some(running) = self.live.runs.remove(&run_id) else { return };
        let request = running.request;
        let trouble = outcome.stopped.as_ref().map(|stopped| crate::page::reason(cx, stopped));
        let state = if outcome.canceled {
            RunState::Canceled
        } else if trouble.is_some() {
            RunState::Failed
        } else {
            RunState::Done
        };
        if !request.from.on_page() {
            cx.hide_banner(BANNER);
        }
        self.record(&request, state, trouble.clone(), cx);
        if outcome.canceled {
            return;
        }
        let card = Card { action: request.id.clone(), title: running.title, shown: outcome.shown, ai_local: outcome.ai_local, stopped: outcome.stopped };
        if card.shown.is_empty() && card.stopped.is_none() {
            return;
        }
        if request.from == Via::Search || request.from.from_outside() || (request.from == Via::Schedule && card.stopped.is_none()) {
            cx.banner(BANNER, &crate::page::result_banner(cx, &card));
        }
        self.live.card = Some(card);
    }

    pub(crate) fn turn_off(&mut self, id: &str) {
        self.live.runs.values().filter(|running| running.request.id == id).for_each(|running| running.control.turn_off());
    }
}
