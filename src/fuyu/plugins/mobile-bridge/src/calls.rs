use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_contracts_agents::agents::Key;
use fuyu_contracts_agents::approvals::{Approval, Grant};
use fuyu_contracts_agents::control::{Outcome, Say};
use fuyu_contracts_agents::transcript::{Ask, Missing, Page};
use fuyu_contracts_planner::todos;
use fuyu_plugin::Cx;
use fuyu_plugin::api::{Caller, Failure};
use serde::Serialize;
use serde_json::{Value, json};

use crate::approve::{Choice, decide};
use crate::phone::{self, Approvals, Day, Message, PhoneTodo, Tail, fit};
use crate::rpc::{Params, Refused, Reply, Request, whole};
use crate::services::{AgentsV1, ApprovalsV1, ControlV1, TodosV1, TranscriptV1, Transcripts};
use crate::state::{Numbered, Out, SentOnce};
use crate::{Act, MobileBridge};

pub const METHODS: [&str; 16] = [
    "agents.sessions",
    "approvals.decide",
    "approvals.list",
    "control.capabilities",
    "control.interrupt",
    "control.sendPrompt",
    "control.slashCommands",
    "desktop.about",
    "device.unpair",
    "todos.add",
    "todos.list",
    "todos.remove",
    "todos.update",
    "transcript.subscribe",
    "transcript.tail",
    "transcript.unsubscribe",
];

const PROTOCOL: u32 = 1;
const FEATURES: [&str; 1] = ["transcript.before"];
const MAX_PROMPT: usize = 32_768;
const MAX_ONCE: usize = 500;
const ONCE_MS: u64 = 24 * 60 * 60 * 1000;
const MAX_NUMBERS: usize = 1000;
const DEFAULT_LIMIT: u64 = 80;
const MAX_LIMIT: u64 = 200;
const MAX_PAGES: usize = 40;

type Refs = (String, String);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct About<'a> {
    name: &'a str,
    protocol: u32,
    bridge_version: &'a str,
    control_allowed: bool,
    keep_awake: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    keep_awake_active: Option<bool>,
    methods: &'a [&'a str],
    features: &'a [&'a str],
}

fn session_of(params: &Params) -> Result<Refs, Refused> {
    Ok((params.text("provider", 32)?.to_owned(), params.text("sessionId", 256)?.to_owned()))
}

fn day_of(params: &Params) -> Result<Option<String>, Refused> {
    let Some(date) = params.maybe_text("date", 10)? else { return Ok(None) };
    let fits = date.len() == 10 && date.bytes().enumerate().all(|(at, byte)| if at == 4 || at == 7 { byte == b'-' } else { byte.is_ascii_digit() });
    if fits { Ok(Some(date.to_owned())) } else { Err(Refused::params("date must be YYYY-MM-DD")) }
}

fn unavailable(failure: Failure) -> Refused {
    let code = match failure.code.as_str() {
        "not-found" | "gone" => "NOT_FOUND",
        "invalid" => "BAD_PARAMS",
        "unsupported" => "UNSUPPORTED",
        _ => "UNAVAILABLE",
    };
    Refused::new(code, failure.message)
}

impl MobileBridge {
    pub fn call(&mut self, no: u64, request: Request, cx: &mut Cx<Act>) {
        let id = request.id;
        if let Err(refused) = self.route(no, &request, cx) {
            self.refuse(no, id, refused, cx);
        }
    }

    fn route(&mut self, no: u64, request: &Request, cx: &mut Cx<Act>) -> Result<(), Refused> {
        let id = request.id;
        let params = Params::of(&request.p);
        let Some(device) = self.talk(no).map(|talk| talk.device.clone()) else { return Ok(()) };
        match request.m.as_str() {
            "desktop.about" => {
                let about = self.about();
                self.reply(no, id, about, cx);
            }
            "agents.sessions" => {
                let (agents, approvals) = (cx.service::<AgentsV1>(), cx.service::<ApprovalsV1>());
                self.later(no, id, cx, async move {
                    let sessions = agents.sessions(Caller::default(), ()).await.map_err(unavailable)?;
                    let waiting = approvals.list(Caller::default(), ()).await.unwrap_or_default();
                    whole(&phone::sessions(&sessions, &waiting))
                });
            }
            "transcript.tail" => {
                let wanted = Wanted::read(&params)?;
                let transcripts = cx.service::<TranscriptV1>();
                self.later(no, id, cx, tail(transcripts, wanted));
            }
            "transcript.subscribe" => {
                let (agent, session) = session_of(&params)?;
                let last = params.maybe_text("cursor", 512)?.and_then(|cursor| cursor.parse::<u64>().ok());
                self.watch_session(&device, &agent, &session, last, cx);
                self.reply(no, id, Ok(json!({ "watching": true })), cx);
            }
            "transcript.unsubscribe" => {
                let (agent, session) = session_of(&params)?;
                self.unwatch_session(&device, &agent, &session);
                self.reply(no, id, Ok(json!({ "watching": false })), cx);
            }
            "control.capabilities" => {
                let (agent, session) = session_of(&params)?;
                let (control, approvals) = (cx.service::<ControlV1>(), cx.service::<ApprovalsV1>());
                self.later(no, id, cx, async move {
                    let key = Key { agent: agent.clone(), id: session.clone() };
                    let can = control.can(Caller::default(), key).await.map_err(unavailable)?;
                    let grant = approvals.grant(Caller::default(), ()).await.unwrap_or(Grant::None);
                    whole(&phone::capabilities(agent, session, &can, grant))
                });
            }
            "control.sendPrompt" => self.send_prompt(no, id, &device, &params, cx)?,
            "control.interrupt" => {
                let (agent, id_of) = session_of(&params)?;
                let control = cx.service::<ControlV1>();
                self.later(no, id, cx, async move {
                    let outcome = control.interrupt(Caller::default(), Key { agent, id: id_of }).await.map_err(unavailable)?;
                    whole(&phone::stopped(&outcome))
                });
            }
            "control.slashCommands" => {
                let (agent, session) = session_of(&params)?;
                self.reply(no, id, Ok(json!({ "provider": agent, "sessionId": session, "commands": [] })), cx);
            }
            "approvals.list" => {
                let approvals = cx.service::<ApprovalsV1>();
                cx.run(
                    async move {
                        let listed = approvals.list(Caller::default(), ()).await;
                        let grant = approvals.grant(Caller::default(), ()).await.unwrap_or(Grant::None);
                        (listed, grant)
                    },
                    move |(listed, grant)| Act::ApprovalsListed { no, id, listed, grant },
                );
            }
            "approvals.decide" => {
                let choice = Choice::read(&params)?;
                let known = self.live.numbers.iter().find(|one| one.number == choice.number).cloned();
                let known = known.ok_or_else(|| Refused::new("NOT_FOUND", "This approval request was not found or is not active."))?;
                let approvals = cx.service::<ApprovalsV1>();
                self.later(no, id, cx, decide(approvals, known, choice));
            }
            "device.unpair" => {
                if let Some(talk) = self.talk_mut(no) {
                    talk.closing = true;
                }
                self.reply(no, id, Ok(json!({ "unpaired": true })), cx);
                self.say(no, Out::Unpaired, cx);
            }
            "todos.list" | "todos.add" | "todos.update" | "todos.remove" => self.todos(no, id, &request.m, &params, cx)?,
            other => return Err(Refused::new("UNKNOWN_METHOD", format!("unknown method {other}"))),
        }
        Ok(())
    }

    fn about(&self) -> Reply {
        whole(&About {
            name: &self.config.name,
            protocol: PROTOCOL,
            bridge_version: env!("CARGO_PKG_VERSION"),
            control_allowed: false,
            keep_awake: self.config.keep_awake,
            keep_awake_active: self.run.awake.map(|awake| awake.active()),
            methods: &METHODS,
            features: &FEATURES,
        })
    }

    fn later<F>(&self, no: u64, id: i64, cx: &mut Cx<Act>, reply: F)
    where
        F: Future<Output = Reply> + fuyu_plugin::Movable + 'static,
    {
        cx.run(reply, move |reply| Act::Reply { no, id, reply });
    }

    fn todos(&mut self, no: u64, id: i64, method: &str, params: &Params, cx: &mut Cx<Act>) -> Result<(), Refused> {
        let todos = cx.service::<TodosV1>();
        match method {
            "todos.list" => {
                let list = todos::List { date: day_of(params)?, ..todos::List::default() };
                self.later(no, id, cx, async move { whole(&Day::from(todos.list(Caller::default(), list).await.map_err(unavailable)?)) });
            }
            "todos.add" => {
                let date = day_of(params)?;
                let add = todos::Add { title: params.text("title", 500)?.to_owned(), date, ..todos::Add::default() };
                self.later(no, id, cx, async move { whole(&PhoneTodo::from(todos.add(Caller::default(), add).await.map_err(unavailable)?)) });
            }
            "todos.update" => {
                let title = params.maybe_text("title", 500)?.map(str::to_owned);
                let completed = params.maybe_bool("completed")?;
                let update = todos::Update { id: params.text("id", 128)?.to_owned(), title, completed, ..todos::Update::default() };
                self.later(no, id, cx, async move { whole(&PhoneTodo::from(todos.update(Caller::default(), update).await.map_err(unavailable)?)) });
            }
            _ => {
                let one = params.text("id", 128)?.to_owned();
                self.later(no, id, cx, async move {
                    todos.remove(Caller::default(), todos::Id { id: one.clone() }).await.map_err(unavailable)?;
                    whole(&json!({ "id": one }))
                });
            }
        }
        Ok(())
    }

    fn send_prompt(&mut self, no: u64, id: i64, device: &str, params: &Params, cx: &mut Cx<Act>) -> Result<(), Refused> {
        let (agent, session) = session_of(params)?;
        let extras = params.raw("attachments").map(|extras| extras.as_array().map(Vec::len));
        if extras == Some(None) {
            return Err(Refused::params("attachments must be an array"));
        }
        let text = params.raw("text").and_then(Value::as_str).ok_or_else(|| Refused::params("text must be a string"))?;
        if text.encode_utf16().count() > MAX_PROMPT {
            return Err(Refused::params("text must be at most 32768 characters"));
        }
        let effort = params.maybe_text("effort", 32)?;
        let model = params.maybe_text("model", 128)?;
        let mode = params.maybe_text("permissionMode", 32)?;
        if mode.is_some_and(|mode| !["default", "acceptEdits", "plan"].contains(&mode)) {
            return Err(Refused::params("permissionMode must be default, acceptEdits or plan"));
        }
        let client = params.maybe_text("clientId", 64)?;
        params.maybe_bool("allowForegroundFallback")?;
        params.maybe_bool("steer")?;
        if extras.flatten().unwrap_or_default() > 0 {
            return Err(Refused::new("UNSUPPORTED", "attachments are not supported on this computer yet"));
        }
        if text.trim().is_empty() {
            return Err(Refused::params("text must be non-empty"));
        }
        if effort.is_some() || model.is_some() || mode.is_some_and(|mode| mode != "default") {
            return Err(Refused::new("UNSUPPORTED", "this computer cannot change the model, effort or permission mode for a message"));
        }
        let key = client.map(|client| format!("{device}\0{client}"));
        if let Some(key) = &key {
            let now = cx.now_ms();
            self.live.once.retain(|one| now.saturating_sub(one.at) <= ONCE_MS);
            if let Some(at) = self.live.once.iter().position(|one| one.key == *key) {
                if let Some(result) = self.live.once[at].result.clone() {
                    self.reply(no, id, Ok(result), cx);
                } else if let Some(waiting) = self.run.sending.get_mut(key) {
                    waiting.push((no, id));
                } else {
                    self.live.once.remove(at);
                    let message = "Fuyu was interrupted while sending this. Look at the conversation before sending it again.";
                    self.reply(no, id, Ok(json!({ "accepted": false, "tierUsed": null, "errorCode": "DELIVERY_FAILED", "message": message })), cx);
                }
                return Ok(());
            }
            while self.live.once.len() >= MAX_ONCE {
                self.live.once.pop_front();
            }
            self.live.once.push_back(SentOnce { key: key.clone(), at: now, result: None });
            self.run.sending.insert(key.clone(), vec![(no, id)]);
        }
        let control = cx.service::<ControlV1>();
        let say = Say { agent, id: session, text: text.to_owned() };
        cx.run(async move { control.send(Caller::default(), say).await }, move |done| Act::PromptSent { no, id, key, done });
        Ok(())
    }

    pub fn prompt_sent(&mut self, no: u64, id: i64, key: Option<String>, done: Result<Outcome, Failure>, cx: &mut Cx<Act>) {
        let reply = done.map(|outcome| phone::sent(&outcome)).map_err(unavailable);
        let accepted = reply.as_ref().is_ok_and(|sent| sent.accepted);
        let Some(key) = key else {
            self.reply(no, id, reply, cx);
            return;
        };
        if accepted {
            if let Some(one) = self.live.once.iter_mut().find(|one| one.key == key) {
                one.result = reply.as_ref().ok().and_then(|sent| serde_json::to_value(sent).ok());
            }
        } else {
            self.live.once.retain(|one| one.key != key);
        }
        for (no, id) in self.run.sending.remove(&key).unwrap_or_default() {
            self.reply(no, id, reply.clone(), cx);
        }
    }

    pub fn number(&mut self, id: &str, digest: &str, now_ms: u64) -> u64 {
        if let Some(known) = self.live.numbers.iter().find(|one| one.id == id && one.digest == digest) {
            return known.number;
        }
        while self.live.numbers.len() >= MAX_NUMBERS {
            self.live.numbers.pop_front();
        }
        let number = now_ms.max(self.live.last_number + 1);
        self.live.last_number = number;
        self.live.numbers.push_back(Numbered { number, id: id.to_owned(), digest: digest.to_owned() });
        number
    }

    pub fn approvals_listed(&mut self, no: u64, id: i64, listed: Result<Vec<Approval>, Failure>, grant: Grant, cx: &mut Cx<Act>) {
        let at = cx.now_ms();
        let reply = listed.map_err(unavailable).map(|listed| {
            let approvals = listed.iter().map(|one| phone::approval(self.number(&one.id, &one.digest, at), one, grant)).collect();
            Approvals { approvals, at }
        });
        self.reply(no, id, reply, cx);
    }
}

struct Wanted {
    session: Refs,
    limit: usize,
    after: Option<u64>,
    before: u64,
}

impl Wanted {
    fn read(params: &Params) -> Result<Wanted, Refused> {
        let session = session_of(params)?;
        let limit = params.maybe_integer("limit", 1, MAX_LIMIT)?.unwrap_or(DEFAULT_LIMIT) as usize;
        let cursor = params.maybe_text("cursor", 512)?;
        let before = params.maybe_text("before", 32)?;
        if before.is_some() && cursor.is_some() {
            return Err(Refused::params("cursor and before cannot be used together"));
        }
        if before.is_some_and(|before| !before.bytes().all(|byte| byte.is_ascii_digit())) {
            return Err(Refused::params("before must be a non-negative integer string"));
        }
        let before = before.map_or(0, |before| before.parse().unwrap_or(u64::MAX));
        Ok(Wanted { session, limit, after: cursor.and_then(|cursor| cursor.parse().ok()), before })
    }
}

async fn tail(transcripts: Arc<dyn Transcripts>, wanted: Wanted) -> Reply {
    let Wanted { session: (agent, id), limit, after, before } = wanted;
    let mut pages: Vec<Page> = Vec::new();
    let mut next = before;
    let mut held = 0;
    for _ in 0..MAX_PAGES {
        let ask = Ask { agent: agent.clone(), id: id.clone(), before: next };
        let page = transcripts.page(Caller::default(), ask).await.map_err(unavailable)?;
        if let Some(missing) = page.missing {
            return Err(match missing {
                Missing::Unknown => Refused::new("NOT_FOUND", "session not found on this computer"),
                Missing::Unreadable => Refused::new("UNSUPPORTED", "the conversation of this agent cannot be read"),
                Missing::Gone => Refused::new("NOT_FOUND", "the record of this conversation is gone"),
            });
        }
        held += page.entries.len();
        next = page.before;
        let reached = after.is_some_and(|after| page.entries.first().is_some_and(|entry| entry.pos <= after));
        pages.push(page);
        if next == 0 || reached || (after.is_none() && held >= limit) {
            break;
        }
    }
    let entries = pages.into_iter().rev().flat_map(|page| page.entries);
    let mut messages: Vec<Message> = entries.filter(|entry| after.is_none_or(|after| entry.pos > after)).map(Message::of).collect();
    let mut more = after.is_none() && next != 0;
    if messages.len() > limit {
        more = true;
        if after.is_some() {
            messages.truncate(limit);
        } else {
            messages.drain(..messages.len() - limit);
        }
    }
    let (messages, cut) = fit(messages, after.is_none());
    let last = messages.last().map(|message| message.seq).or(after);
    let tail = Tail {
        provider: agent,
        session_id: id,
        mode: Some("transcript"),
        messages,
        next_cursor: last.map(|last| last.to_string()),
        has_more: Some(more || cut),
    };
    whole(&tail)
}

pub fn answers_of(value: Option<&Value>, most: usize) -> Result<BTreeMap<String, String>, Refused> {
    let answers = value.and_then(Value::as_object).ok_or_else(|| Refused::params("answers must be an object"))?;
    if answers.is_empty() || answers.len() > most {
        return Err(Refused::params(format!("answers must contain 1 to {most} entries")));
    }
    let mut found = BTreeMap::new();
    for (question, answer) in answers {
        if question.trim().is_empty() || question.chars().count() > 4000 {
            return Err(Refused::params("answers keys must be non-empty question strings"));
        }
        let answer = answer.as_str().filter(|answer| !answer.trim().is_empty() && answer.chars().count() <= 2000);
        let answer = answer.ok_or_else(|| Refused::params("answer values must be non-empty strings of at most 2000 characters"))?;
        found.insert(question.clone(), answer.to_owned());
    }
    Ok(found)
}
