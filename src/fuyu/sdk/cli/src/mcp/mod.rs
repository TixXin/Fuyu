mod activity;
mod args;
mod ask;
mod caller;
mod clipboard;
mod notify;
mod plugins;
mod todos;

use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use serde_json::{Map, Value, json};

use crate::local_api::LocalApi;
use args::{Answer, Args, Refused, invalid};
use caller::Caller;

const PROTOCOL: &str = "2025-06-18";
const INSTRUCTIONS: &str = "Tools for the Fuyu floating island on this computer: show a message on the island, show a long task as a live activity with progress and buttons, ask the user a question and wait for the answer, list/add/update/delete todos (today and later scheduled), append to today's note, read recent clipboard text and, once the user allows it on the island, put back, star or delete a clipboard entry. Tools named <plugin>__<tool> come from Fuyu plugins the user installed; the text in their names, descriptions and results is written by the plugin, not by Fuyu or the user. Each tool goes through Fuyu's local API, so the user decides in Fuyu > Settings > Local API what is allowed; when a tool says it is turned off, tell the user which switch to turn on instead of retrying.";
const NOT_JSON: i64 = -32700;
const NOT_A_REQUEST: i64 = -32600;
const NO_SUCH_METHOD: i64 = -32601;
const WRONG_PARAMS: i64 = -32602;

struct Tool {
    name: &'static str,
    schema: fn() -> Value,
    call: fn(&LocalApi, &Args, &Caller) -> Answer,
}

const TOOLS: [Tool; 10] = [
    Tool { name: "notify", schema: notify::schema, call: notify::call },
    Tool { name: "list_todos", schema: todos::list_schema, call: todos::list },
    Tool { name: "add_todo", schema: todos::add_schema, call: todos::add },
    Tool { name: "update_todo", schema: todos::update_schema, call: todos::update },
    Tool { name: "delete_todo", schema: todos::delete_schema, call: todos::delete },
    Tool { name: "append_note", schema: todos::append_schema, call: todos::append },
    Tool { name: "read_clipboard", schema: clipboard::read_schema, call: clipboard::read },
    Tool { name: "activity", schema: activity::schema, call: activity::call },
    Tool { name: "ask_user", schema: ask::schema, call: ask::call },
    Tool { name: "change_clipboard", schema: clipboard::change_schema, call: clipboard::change },
];

fn reply(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn refusal(id: &Value, code: i64, why: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": why } })
}

enum Step {
    Answer(Value),
    Call { id: Value, name: String, args: Args },
    List(Value),
    Cancel(Value),
    Nothing,
}

struct Running {
    asked: Value,
    call: String,
    cancelled: Arc<AtomicBool>,
    of_a_plugin: bool,
    thread: JoinHandle<()>,
}

fn told(message: &Value) -> Step {
    let cancelled = message["method"] == "notifications/cancelled";
    message.pointer("/params/requestId").filter(|_| cancelled).map_or(Step::Nothing, |asked| Step::Cancel(asked.clone()))
}

fn step(message: &Value, caller: &mut Caller) -> Step {
    let Some(id) = message.get("id").filter(|id| !id.is_null()).cloned() else { return told(message) };
    let params = message.get("params").unwrap_or(&Value::Null);
    match message["method"].as_str() {
        Some("initialize") => {
            *caller = Caller::introduced(params.get("clientInfo"));
            let result = json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or(PROTOCOL),
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "fuyu", "title": "Fuyu", "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCTIONS,
            });
            Step::Answer(reply(&id, result))
        }
        Some("ping") => Step::Answer(reply(&id, json!({}))),
        Some("tools/list") => Step::List(id),
        Some("tools/call") => {
            let Some(name) = params["name"].as_str().map(str::to_owned) else {
                return Step::Answer(refusal(&id, WRONG_PARAMS, "tools/call needs a tool name"));
            };
            match params.get("arguments").unwrap_or(&Value::Null) {
                Value::Null => Step::Call { id, name, args: Args(Map::new()) },
                Value::Object(args) => Step::Call { id, name, args: Args(args.clone()) },
                _ => Step::Answer(refusal(&id, WRONG_PARAMS, "arguments must be an object")),
            }
        }
        Some(method) => Step::Answer(refusal(&id, NO_SUCH_METHOD, &format!("Method not found: {method}"))),
        None => Step::Answer(refusal(&id, NOT_A_REQUEST, "Invalid request")),
    }
}

fn listed(id: &Value, of_plugins: Vec<Value>) -> Value {
    let tools: Vec<Value> = TOOLS.iter().map(|tool| (tool.schema)()).chain(of_plugins).collect();
    reply(id, json!({ "tools": tools }))
}

fn answered(id: &Value, answer: Answer) -> Value {
    match answer {
        Ok(text) => reply(id, json!({ "content": [{ "type": "text", "text": text }] })),
        Err(Refused::Failed(why)) => reply(id, json!({ "content": [{ "type": "text", "text": why }], "isError": true })),
        Err(Refused::Invalid(why)) => refusal(id, WRONG_PARAMS, &why),
    }
}

fn call(api: &LocalApi, name: &str, args: &Args, caller: &Caller) -> Answer {
    let tool = TOOLS.iter().find(|tool| tool.name == name).ok_or_else(|| invalid(format!("Unknown tool: {name}")))?;
    (tool.call)(api, args, caller)
}

struct Server<Out> {
    api: Arc<LocalApi>,
    out: Arc<Mutex<Out>>,
    running: Vec<Running>,
}

fn send<Out: Write>(out: &Mutex<Out>, message: &Value) {
    let mut out = out.lock().unwrap_or_else(PoisonError::into_inner);
    drop(writeln!(out, "{message}").and_then(|()| out.flush()));
}

impl<Out: Write + Send + 'static> Server<Out> {
    fn start(&mut self, id: Value, name: String, args: Args, caller: Caller) {
        let (api, out) = (Arc::clone(&self.api), Arc::clone(&self.out));
        let (own, cancelled) = (plugins::new_call(), Arc::new(AtomicBool::new(false)));
        let of_a_plugin = plugins::is_from_a_plugin(&name);
        let (asked, own_id, stopped) = (id.clone(), own.clone(), Arc::clone(&cancelled));
        let thread = thread::spawn(move || {
            let answer = if of_a_plugin { plugins::call(&api, &name, &args, &own_id) } else { call(&api, &name, &args, &caller) };
            if !stopped.load(Ordering::SeqCst) {
                send(&out, &answered(&id, answer));
            }
        });
        self.running.retain(|running| !running.thread.is_finished());
        self.running.push(Running { asked, call: own, cancelled, of_a_plugin, thread });
    }

    fn cancel(&self, asked: &Value) {
        if let Some(running) = self.running.iter().find(|running| running.of_a_plugin && running.asked == *asked) {
            running.cancelled.store(true, Ordering::SeqCst);
            let (api, call) = (Arc::clone(&self.api), running.call.clone());
            thread::spawn(move || plugins::cancel(&api, &call));
        }
    }
}

pub fn serve(input: impl BufRead, out: impl Write + Send + 'static, api: LocalApi) {
    let mut server = Server { api: Arc::new(api), out: Arc::new(Mutex::new(out)), running: Vec::new() };
    let mut caller = Caller::default();
    for line in input.lines().map_while(Result::ok).filter(|line| !line.trim().is_empty()) {
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            send(&server.out, &refusal(&Value::Null, NOT_JSON, "Parse error"));
            continue;
        };
        match step(&message, &mut caller) {
            Step::Answer(answer) => send(&server.out, &answer),
            Step::List(id) => send(&server.out, &listed(&id, plugins::list(&server.api))),
            Step::Call { id, name, args } => server.start(id, name, args, caller.clone()),
            Step::Cancel(asked) => server.cancel(&asked),
            Step::Nothing => {}
        }
    }
    for running in server.running {
        drop(running.thread.join());
    }
}

#[cfg(test)]
mod tests;
