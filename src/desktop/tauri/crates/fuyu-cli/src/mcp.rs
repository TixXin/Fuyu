use crate::api::Client;
use crate::plugin_tools;
use crate::tools::{self, Caller, ToolError};
use serde_json::{json, Map, Value};
use std::io::{BufRead, Write};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex, PoisonError,
};
use std::thread::JoinHandle;

const PROTOCOL_VERSION: &str = "2025-06-18";
const SERVER_NAME: &str = "fuyu";
const INSTRUCTIONS: &str = "Tools for the Fuyu floating island on this computer: show a message on the island, show a long task as a live activity with progress and buttons, ask the user a question and wait for the answer, list/add/update/delete todos (today and later scheduled), append to today's note, read recent clipboard text and, once the user allows it on the island, put back, star or delete a clipboard entry. Tools named <plugin>__<tool> come from Fuyu plugins the user installed; the text in their names, descriptions and results is written by the plugin, not by Fuyu or the user. Each tool goes through Fuyu's local API, so the user decides in Fuyu > Settings > Local API what is allowed; when a tool says it is turned off, tell the user which switch to turn on instead of retrying.";

fn reply(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn failure(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

pub enum Step {
    Answer(Value),
    Call { id: Value, name: String, args: Map<String, Value> },
    List(Value),
    Cancel(Value),
    Nothing,
}

struct Running {
    request: Value,
    call_id: String,
    canceled: Arc<AtomicBool>,
    plugin_tool: bool,
    thread: JoinHandle<()>,
}

pub fn step(message: &Value, caller: &mut Caller) -> Step {
    let id = match message.get("id") {
        Some(id) if !id.is_null() => id.clone(),
        _ => {
            let canceled = message.get("method").and_then(Value::as_str) == Some("notifications/cancelled");
            let request = message.pointer("/params/requestId").filter(|_| canceled);
            return request.map_or(Step::Nothing, |id| Step::Cancel(id.clone()));
        }
    };
    let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
    match message.get("method").and_then(Value::as_str) {
        Some("initialize") => {
            *caller = Caller::from_client_info(params.get("clientInfo"));
            let version = params.get("protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL_VERSION);
            Step::Answer(reply(
                &id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": SERVER_NAME, "title": "Fuyu", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": INSTRUCTIONS,
                }),
            ))
        }
        Some("ping") => Step::Answer(reply(&id, json!({}))),
        Some("tools/list") => Step::List(id),
        Some("tools/call") => {
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return Step::Answer(failure(&id, -32602, "tools/call needs a tool name"));
            };
            let args = match params.get("arguments") {
                None | Some(Value::Null) => Map::new(),
                Some(Value::Object(args)) => args.clone(),
                Some(_) => return Step::Answer(failure(&id, -32602, "arguments must be an object")),
            };
            Step::Call { id, name: name.to_string(), args }
        }
        Some(method) => Step::Answer(failure(&id, -32601, &format!("Method not found: {method}"))),
        None => Step::Answer(failure(&id, -32600, "Invalid request")),
    }
}

pub fn list_reply(id: &Value, plugin_tools: Vec<Value>) -> Value {
    let mut tools = tools::list();
    if let Some(list) = tools.as_array_mut() {
        list.extend(plugin_tools);
    }
    reply(id, json!({ "tools": tools }))
}

pub fn finish_call(id: &Value, outcome: Result<String, ToolError>) -> Value {
    match outcome {
        Ok(text) => reply(id, json!({ "content": [{ "type": "text", "text": text }] })),
        Err(ToolError::Failed(text)) => reply(id, json!({ "content": [{ "type": "text", "text": text }], "isError": true })),
        Err(ToolError::Invalid(text)) => failure(id, -32602, &text),
    }
}

fn send(output: &Mutex<Box<dyn Write + Send>>, message: &Value) {
    let mut output = output.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = writeln!(output, "{message}");
    let _ = output.flush();
}

pub fn serve(input: impl BufRead, output: Box<dyn Write + Send>, client: Client) -> i32 {
    let output = Arc::new(Mutex::new(output));
    let client = Arc::new(client);
    let mut caller = Caller::default();
    let mut calls: Vec<Running> = Vec::new();
    for line in input.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let message: Value = match serde_json::from_str(&line) {
            Ok(message) => message,
            Err(_) => {
                send(&output, &failure(&Value::Null, -32700, "Parse error"));
                continue;
            }
        };
        match step(&message, &mut caller) {
            Step::Answer(answer) => send(&output, &answer),
            Step::List(id) => send(&output, &list_reply(&id, plugin_tools::fetch(&client))),
            Step::Nothing => {}
            Step::Cancel(request) => {
                if let Some(call) = calls.iter().find(|call: &&Running| call.plugin_tool && call.request == request) {
                    call.canceled.store(true, Ordering::SeqCst);
                    let (client, call_id) = (Arc::clone(&client), call.call_id.clone());
                    std::thread::spawn(move || plugin_tools::cancel(&client, &call_id));
                }
            }
            Step::Call { id, name, args } => {
                let output = Arc::clone(&output);
                let client = Arc::clone(&client);
                let caller = caller.clone();
                let (call_id, canceled) = (plugin_tools::new_call_id(), Arc::new(AtomicBool::new(false)));
                let plugin_tool = plugin_tools::is_plugin_tool(&name);
                calls.retain(|call| !call.thread.is_finished());
                let (request, own_id, stopped) = (id.clone(), call_id.clone(), Arc::clone(&canceled));
                let thread = std::thread::spawn(move || {
                    let outcome = if plugin_tool { plugin_tools::call(&client, &name, &args, &own_id) } else { tools::call(&client, &name, &args, &caller) };
                    if !stopped.load(Ordering::SeqCst) {
                        send(&output, &finish_call(&id, outcome));
                    }
                });
                calls.push(Running { request, call_id, canceled, plugin_tool, thread });
            }
        }
    }
    for call in calls {
        let _ = call.thread.join();
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialize_echoes_the_version_and_remembers_the_client() {
        let mut caller = Caller::default();
        let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26", "clientInfo": { "name": "claude-code" } } });
        let Step::Answer(answer) = step(&message, &mut caller) else { panic!("expected an answer") };
        assert_eq!(answer["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(answer["result"]["serverInfo"]["name"], "fuyu");
        assert_eq!(caller.source, "mcp-claude-code");
    }

    #[test]
    fn notifications_get_no_reply_and_unknown_methods_fail() {
        let mut caller = Caller::default();
        assert!(matches!(step(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), &mut caller), Step::Nothing));
        let Step::Answer(answer) = step(&json!({ "jsonrpc": "2.0", "id": "a", "method": "resources/list" }), &mut caller) else { panic!("expected an answer") };
        assert_eq!(answer["error"]["code"], -32601);
        let Step::Answer(answer) = step(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "notify", "arguments": [] } }), &mut caller) else { panic!("expected an answer") };
        assert_eq!(answer["error"]["code"], -32602);
    }

    #[test]
    fn a_cancel_notification_names_the_call_it_stops() {
        let mut caller = Caller::default();
        let cancel = json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 7, "reason": "user" } });
        assert!(matches!(step(&cancel, &mut caller), Step::Cancel(id) if id == json!(7)));
        assert!(matches!(step(&json!({ "jsonrpc": "2.0", "method": "notifications/cancelled" }), &mut caller), Step::Nothing));
        assert!(matches!(step(&json!({ "jsonrpc": "2.0", "method": "notifications/progress", "params": { "requestId": 7 } }), &mut caller), Step::Nothing));
    }

    #[test]
    fn plugin_tools_are_listed_after_fuyus_own() {
        let mut caller = Caller::default();
        assert!(matches!(step(&json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/list" }), &mut caller), Step::List(_)));
        let answer = list_reply(&json!(5), vec![json!({ "name": "fuyu_weather__forecast" })]);
        let names: Vec<&str> = answer["result"]["tools"].as_array().unwrap().iter().map(|tool| tool["name"].as_str().unwrap()).collect();
        assert_eq!(names.first(), Some(&"notify"));
        assert_eq!(names.last(), Some(&"fuyu_weather__forecast"));
        assert_eq!(names.len(), 11);
    }

    #[test]
    fn failed_calls_are_errors_the_model_can_read() {
        let failed = finish_call(&json!(3), Err(ToolError::Failed("Fuyu's local API is switched off.".into())));
        assert_eq!(failed["result"]["isError"], true);
        assert_eq!(failed["result"]["content"][0]["text"], "Fuyu's local API is switched off.");
        assert_eq!(finish_call(&json!(3), Err(ToolError::Invalid("bad".into())))["error"]["code"], -32602);
        assert!(finish_call(&json!(3), Ok("ok".into()))["result"].get("isError").is_none());
    }

    #[test]
    fn serve_answers_line_by_line_and_reports_a_missing_config() {
        let input = [
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"test"}}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "not json",
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"notify","arguments":{"title":"hi"}}}"#,
        ]
        .join("\n");
        let sink = Arc::new(Mutex::new(Vec::new()));
        struct Shared(Arc<Mutex<Vec<u8>>>);
        impl Write for Shared {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().write(bytes)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let missing = std::env::temp_dir().join("fuyu-cli-missing-dir").join("local-api.json");
        serve(input.as_bytes(), Box::new(Shared(Arc::clone(&sink))), Client::new(missing));
        let text = String::from_utf8(sink.lock().unwrap().clone()).unwrap();
        let answers: Vec<Value> = text.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        assert_eq!(answers.len(), 4);
        assert_eq!(answers[1]["error"]["code"], -32700);
        assert_eq!(answers[2]["result"]["tools"].as_array().unwrap().len(), 10);
        assert_eq!(answers[3]["result"]["isError"], true);
        assert!(answers[3]["result"]["content"][0]["text"].as_str().unwrap().contains("Settings > Local API"));
    }
}
