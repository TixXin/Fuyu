use std::time::Duration;

use serde_json::{Value, json};

use super::args::{Answer, Args, Refused, invalid};
use super::caller::Caller;
use crate::local_api::{LocalApi, Needs};

const ACTIONS: [&str; 4] = ["copy", "pin", "unpin", "delete"];
const LONGEST_ID: usize = 128;
const MOST: u64 = 50;
const USUAL: u64 = 20;
const TO_ALLOW: Duration = Duration::from_secs(135);

pub fn read_schema() -> Value {
    json!({
        "name": "read_clipboard",
        "title": "Read Fuyu's clipboard history",
        "description": "Recent text entries of Fuyu's clipboard history, newest first, each with an id for change_clipboard; masked secrets stay masked. Read only. Needs \"Allow the local API to read history\" in Fuyu > Settings > Clipboard.",
        "annotations": { "readOnlyHint": true },
        "inputSchema": {
            "type": "object",
            "properties": {
                "limit": { "type": "integer", "minimum": 1, "maximum": MOST, "description": "How many entries (default 20)." },
                "query": { "type": "string", "description": "Only entries containing this text (case-insensitive)." }
            }
        }
    })
}

pub fn change_schema() -> Value {
    json!({
        "name": "change_clipboard",
        "title": "Change an entry in Fuyu's clipboard history",
        "description": "Put an entry from Fuyu's clipboard history back on the clipboard, star or unstar it, or delete it. Take the id from read_clipboard. Every call asks the user on the Fuyu island first and waits up to two minutes; if they decline or nobody answers, nothing changes, so do not retry without asking them. Needs \"Allow the local API to read history\" in Fuyu > Settings > Clipboard.",
        "annotations": { "destructiveHint": true },
        "inputSchema": {
            "type": "object",
            "required": ["id", "action"],
            "properties": {
                "id": { "type": "string", "maxLength": LONGEST_ID, "description": "Entry id from read_clipboard." },
                "action": { "type": "string", "enum": ACTIONS, "description": "copy puts it back on the clipboard; pin / unpin stars it; delete removes it." }
            }
        }
    })
}

fn found(data: &Value, most: u64, query: Option<String>) -> String {
    let query = query.unwrap_or_default().to_lowercase();
    let holds = |item: &&Value| query.is_empty() || item["text"].as_str().is_some_and(|text| text.to_lowercase().contains(&query));
    let kept = |item: &Value| json!({ "id": item["id"], "text": item["text"], "copiedAt": item["copiedAt"], "favorite": item["favorite"], "truncated": item["truncated"] });
    let items = data["items"].as_array().into_iter().flatten();
    let items: Vec<Value> = items.filter(holds).take(usize::try_from(most).unwrap_or(usize::MAX)).map(kept).collect();
    if items.is_empty() { "No matching text in Fuyu's clipboard history.".to_owned() } else { format!("{:#}", Value::Array(items)) }
}

pub fn read(api: &LocalApi, args: &Args, _: &Caller) -> Answer {
    let most = args.whole("limit", 1..=MOST)?.unwrap_or(USUAL);
    let query = args.text("query", usize::MAX)?;
    let data = api.call("GET", &format!("/v1/clipboard?limit={MOST}"), None, Needs::ClipboardRead).map_err(Refused::Failed)?;
    Ok(found(&data, most, query))
}

fn asked(args: &Args, caller: &Caller) -> Result<(String, Value), Refused> {
    let id = args.given("id").and_then(Value::as_str).map(str::trim).filter(|id| (1..=LONGEST_ID).contains(&id.len()));
    let id = id.ok_or_else(|| invalid(format!("id must be a non-empty string of at most {LONGEST_ID} characters")))?;
    if !id.bytes().all(|one| one.is_ascii_alphanumeric() || matches!(one, b'-' | b'_')) {
        return Err(invalid("id must come from read_clipboard"));
    }
    let action = args.given("action").and_then(Value::as_str).filter(|action| ACTIONS.contains(action));
    let action = action.ok_or_else(|| invalid("action must be copy, pin, unpin or delete"))?;
    Ok((format!("/v1/clipboard/{id}"), json!({ "action": action, "source": caller.source, "name": caller.name })))
}

fn answered(data: &Value) -> &'static str {
    match data["status"].as_str() {
        Some("allowed") => "Done: the user allowed it on the Fuyu island.",
        Some("denied") => "The user declined on the Fuyu island; nothing was changed.",
        _ => "Nobody answered on the Fuyu island in time; nothing was changed.",
    }
}

pub fn change(api: &LocalApi, args: &Args, caller: &Caller) -> Answer {
    let (path, body) = asked(args, caller)?;
    let data = api.call_within(TO_ALLOW, "POST", &path, Some(&body), Needs::ClipboardRead).map_err(Refused::Failed)?;
    Ok(answered(&data).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::tests::{caller, invalid, with};

    #[test]
    fn what_was_copied_is_searched_here_and_cut_to_the_number_asked_for() {
        let entry = |id: &str, text: &str| json!({ "id": id, "text": text, "copiedAt": 1, "favorite": false, "truncated": false, "app": "left out" });
        let data = json!({ "items": [entry("1", "alpha"), entry("2", "Beta"), entry("3", "beta two")] });
        let read = |most, query: Option<&str>| serde_json::from_str::<Value>(&found(&data, most, query.map(str::to_owned))).unwrap();
        assert_eq!(read(1, Some("BETA")), json!([{ "id": "2", "text": "Beta", "copiedAt": 1, "favorite": false, "truncated": false }]));
        assert_eq!(read(20, None).as_array().unwrap().len(), 3);
        for (data, query) in [(data, Some("zzz".to_owned())), (json!({}), None)] {
            assert_eq!(found(&data, 20, query), "No matching text in Fuyu's clipboard history.");
        }
    }

    #[test]
    fn a_change_names_the_entry_and_the_caller() {
        let (path, body) = asked(&with(json!({ "id": " 1764-abc ", "action": "delete" })), &caller()).unwrap();
        assert_eq!((path.as_str(), body), ("/v1/clipboard/1764-abc", json!({ "action": "delete", "source": "mcp-claude-code", "name": "Claude Code" })));
        for (args, why) in [
            (json!({ "id": " ", "action": "copy" }), "id must be a non-empty string of at most 128 characters"),
            (json!({ "id": "../x", "action": "copy" }), "id must come from read_clipboard"),
            (json!({ "id": "a", "action": "wipe" }), "action must be copy, pin, unpin or delete"),
        ] {
            assert_eq!(invalid(asked(&with(args), &caller())), why);
        }
    }

    #[test]
    fn only_a_yes_counts_as_one() {
        assert!(answered(&json!({ "status": "allowed" })).starts_with("Done"));
        assert!(answered(&json!({ "status": "denied" })).contains("declined"));
        for silent in [json!({ "status": "unanswered" }), json!({}), Value::Null] {
            assert!(answered(&silent).starts_with("Nobody answered"));
        }
    }
}
