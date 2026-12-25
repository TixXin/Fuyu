use serde_json::{Map, Value, json};

use super::args::{Answer, Args, Refused, invalid};
use super::caller::Caller;
use crate::activity::{LONGEST_WAIT, Outcome, check_id, check_state, put, remove, wait_once};
use crate::local_api::LocalApi;

const FIELDS: [&str; 6] = ["title", "body", "progress", "state", "icon", "buttons"];
const USUAL_WAIT: u64 = 60;

pub fn schema() -> Value {
    json!({
        "name": "activity",
        "title": "Show ongoing work on the Fuyu island",
        "description": "Put a long-running task (build, download, test run, deploy) on the Fuyu floating island as a live activity with progress and up to 3 buttons, update it, end it, or wait for the user to press one of its buttons. Use one id per task. Needs \"Allow live activities\" in Fuyu > Settings > Local API.",
        "inputSchema": {
            "type": "object",
            "required": ["action", "id"],
            "properties": {
                "action": { "type": "string", "enum": ["start", "update", "end", "wait", "remove"], "description": "start creates it (title needed); update changes the given fields; end marks it success or failed and clears the buttons; wait blocks until a button is pressed, it ends, or timeoutSeconds pass; remove takes it off the island at once." },
                "id": { "type": "string", "pattern": "^[A-Za-z0-9._-]{1,64}$", "description": "Your id for this activity, e.g. build-main." },
                "title": { "type": "string", "maxLength": 120 },
                "body": { "type": ["string", "null"], "maxLength": 500, "description": "Detail shown on hover; null clears it." },
                "progress": { "type": ["number", "null"], "minimum": 0, "maximum": 1, "description": "0 to 1; null when unknown." },
                "state": { "type": "string", "enum": ["running", "waiting", "success", "failed"], "description": "For end: success (default) or failed." },
                "icon": { "type": ["string", "null"], "enum": ["download", "upload", "build", "test", "deploy", "sync", "terminal", "bell", null] },
                "buttons": {
                    "type": ["array", "null"],
                    "maxItems": 3,
                    "items": {
                        "type": "object",
                        "required": ["id", "label"],
                        "properties": { "id": { "type": "string", "pattern": "^[a-z0-9_-]{1,32}$" }, "label": { "type": "string", "maxLength": 24 } }
                    }
                },
                "timeoutSeconds": { "type": "integer", "minimum": 1, "maximum": LONGEST_WAIT, "description": "For wait: how long to wait (default 60)." }
            }
        }
    })
}

fn fields(action: &str, args: &Args, caller: &Caller) -> Result<Map<String, Value>, Refused> {
    let given = FIELDS.into_iter().filter_map(|name| Some((name.to_owned(), args.0.get(name)?.clone())));
    let mut fields: Map<String, Value> = given.collect();
    let state = fields.get("state").and_then(Value::as_str).map(str::to_owned);
    if let Some(state) = &state {
        check_state(state).map_err(invalid)?;
    }
    if action == "start" {
        if fields.get("title").and_then(Value::as_str).is_none_or(|title| title.trim().is_empty()) {
            return Err(invalid("start needs a title"));
        }
        fields.insert("name".to_owned(), json!(caller.name));
    }
    if action == "end" {
        let state = state.unwrap_or_else(|| "success".to_owned());
        if !matches!(state.as_str(), "success" | "failed") {
            return Err(invalid("end takes state success or failed"));
        }
        if state == "success" {
            fields.entry("progress").or_insert(json!(1));
        }
        fields.insert("state".to_owned(), json!(state));
        fields.entry("buttons").or_insert_with(|| json!([]));
    }
    if fields.is_empty() {
        return Err(invalid("update needs at least one field to change"));
    }
    fields.insert("source".to_owned(), json!(caller.source));
    Ok(fields)
}

fn told(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Pressed(button) => format!("The user pressed the button \"{button}\"."),
        Outcome::Ended(state) => format!("The activity ended ({state}) before a button was pressed."),
        Outcome::TimedOut(state) => format!("No button was pressed in time; the activity is still {state}. Call wait again to keep waiting."),
    }
}

pub fn call(api: &LocalApi, args: &Args, caller: &Caller) -> Answer {
    let word = |name: &str| args.given(name).and_then(Value::as_str);
    let action = word("action").ok_or_else(|| invalid("action must be start, update, end, wait or remove"))?;
    let id = word("id").ok_or_else(|| invalid("id is required"))?;
    check_id(id).map_err(invalid)?;
    match action {
        "start" | "update" | "end" => {
            let data = put(api, id, fields(action, args, caller)?).map_err(Refused::Failed)?;
            let state = data["activity"]["state"].as_str().unwrap_or("running");
            Ok(match action {
                "start" if data["created"] == false => format!("Updated the existing activity \"{id}\" on the Fuyu island ({state})."),
                "start" => format!("Showing \"{id}\" on the Fuyu island."),
                "update" => format!("Updated \"{id}\" ({state})."),
                _ => format!("Ended \"{id}\" ({state}); it leaves the island in a few seconds."),
            })
        }
        "wait" => {
            let seconds = match args.given("timeoutSeconds") {
                None => USUAL_WAIT,
                Some(value) => value.as_u64().filter(|seconds| (1..=LONGEST_WAIT).contains(seconds)).ok_or_else(|| invalid(format!("timeoutSeconds must be from 1 to {LONGEST_WAIT}")))?,
            };
            wait_once(api, id, seconds).map(|outcome| told(&outcome)).map_err(Refused::Failed)
        }
        "remove" => remove(api, id).map(|_| format!("Removed \"{id}\" from the Fuyu island.")).map_err(Refused::Failed),
        other => Err(invalid(format!("unknown action {other}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::tests::{caller, invalid, with};

    fn sent(action: &str, args: Value) -> Value {
        Value::Object(fields(action, &with(args), &caller()).unwrap())
    }

    #[test]
    fn an_activity_goes_out_under_the_name_of_the_caller() {
        let started = sent("start", json!({ "action": "start", "id": "t", "title": "Run tests", "progress": 0.1, "colour": "red" }));
        assert_eq!(started, json!({ "title": "Run tests", "progress": 0.1, "source": "mcp-claude-code", "name": "Claude Code" }));
        assert_eq!(sent("update", json!({ "body": null })), json!({ "body": null, "source": "mcp-claude-code" }));
        assert_eq!(sent("end", json!({})), json!({ "state": "success", "progress": 1, "buttons": [], "source": "mcp-claude-code" }));
        assert_eq!(sent("end", json!({ "state": "failed" })), json!({ "state": "failed", "buttons": [], "source": "mcp-claude-code" }));
    }

    #[test]
    fn an_activity_that_makes_no_sense_is_not_sent() {
        for (action, args, why) in [
            ("start", json!({}), "start needs a title"),
            ("start", json!({ "title": " " }), "start needs a title"),
            ("update", json!({}), "update needs at least one field to change"),
            ("update", json!({ "state": "done" }), "state must be one of running, waiting, success, failed"),
            ("end", json!({ "state": "running" }), "end takes state success or failed"),
        ] {
            assert_eq!(invalid(fields(action, &with(args), &caller())), why);
        }
    }

    #[test]
    fn what_became_of_it_is_put_in_words() {
        assert_eq!(told(&Outcome::Pressed("retry".into())), "The user pressed the button \"retry\".");
        assert_eq!(told(&Outcome::Ended("failed".into())), "The activity ended (failed) before a button was pressed.");
        assert!(told(&Outcome::TimedOut("running".into())).contains("still running"));
    }
}
