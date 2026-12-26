use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use super::args::{Answer, Args, Refused, invalid};
use super::caller::Caller;
use crate::local_api::{LocalApi, Needs};

const USUAL_WAIT: u64 = 300;
const LONGEST_WAIT: u64 = 600;
const TO_ANSWER: Duration = Duration::from_secs(15);
const LONGEST_QUESTION: usize = 200;
const LONGEST_DETAIL: usize = 1000;
const LONGEST_ID: usize = 32;
const LONGEST_LABEL: usize = 40;

pub fn schema() -> Value {
    json!({
        "name": "ask_user",
        "title": "Ask the user a question on the Fuyu island",
        "description": "Ask the user a short question on the Fuyu floating island and wait for the answer, so they do not have to come back to the terminal. Give 2 to 4 options, or none for yes / no; set allowText to let them write a reply. The first time, Fuyu asks the user whether you may ask questions at all. If nobody answers before the timeout the result says the question went unanswered: decide for yourself what to do then, and never treat it as a yes.",
        "inputSchema": {
            "type": "object",
            "required": ["question"],
            "properties": {
                "question": { "type": "string", "maxLength": LONGEST_QUESTION, "description": "The question, one sentence." },
                "detail": { "type": "string", "maxLength": LONGEST_DETAIL, "description": "Optional context shown under the question." },
                "options": {
                    "type": "array",
                    "minItems": 2,
                    "maxItems": 4,
                    "description": "2 to 4 choices. Leave out for yes / no (ids yes and no).",
                    "items": {
                        "type": "object",
                        "required": ["id", "label"],
                        "properties": {
                            "id": { "type": "string", "pattern": "^[a-z0-9_-]{1,32}$" },
                            "label": { "type": "string", "maxLength": LONGEST_LABEL }
                        }
                    }
                },
                "allowText": { "type": "boolean", "description": "Let the user write a reply instead of picking an option." },
                "timeoutSeconds": { "type": "integer", "minimum": 1, "maximum": LONGEST_WAIT, "description": "How long to wait for an answer (default 300)." }
            }
        }
    })
}

fn options(args: &Args) -> Result<Option<Vec<Value>>, Refused> {
    let Some(value) = args.given("options") else { return Ok(None) };
    let list = value.as_array().filter(|list| (2..=4).contains(&list.len()));
    let list = list.ok_or_else(|| invalid("options must be a list of 2 to 4 { id, label }, or left out for yes / no"))?;
    let mut options: Vec<Value> = Vec::new();
    for option in list {
        let id = option["id"].as_str().unwrap_or_default();
        if !(1..=LONGEST_ID).contains(&id.len()) || !id.bytes().all(|one| one.is_ascii_lowercase() || one.is_ascii_digit() || matches!(one, b'-' | b'_')) {
            return Err(invalid("each option id must be 1 to 32 lowercase letters, digits, - or _"));
        }
        if options.iter().any(|before| before["id"] == id) {
            return Err(invalid(format!("option id {id} is used twice")));
        }
        let label = option["label"].as_str().unwrap_or_default().trim();
        if !(1..=LONGEST_LABEL).contains(&label.chars().count()) {
            return Err(invalid(format!("each option needs a label of 1 to {LONGEST_LABEL} characters")));
        }
        options.push(json!({ "id": id, "label": label }));
    }
    Ok(Some(options))
}

fn body(args: &Args, caller: &Caller, folder: Option<&Path>) -> Result<(Value, u64), Refused> {
    let mut body = json!({ "source": caller.source, "name": caller.name, "title": args.needed_text("question", LONGEST_QUESTION)? });
    if let Some(detail) = args.text("detail", LONGEST_DETAIL)? {
        body["body"] = json!(detail);
    }
    if let Some(options) = options(args)? {
        body["options"] = json!(options);
    }
    if let Some(allow) = args.given("allowText") {
        body["allowText"] = json!(allow.as_bool().ok_or_else(|| invalid("allowText must be true or false"))?);
    }
    let seconds = args.whole("timeoutSeconds", 1..=LONGEST_WAIT)?.unwrap_or(USUAL_WAIT);
    body["timeoutSeconds"] = json!(seconds);
    if let Some(folder) = folder.and_then(Path::to_str) {
        body["cwd"] = json!(folder);
    }
    Ok((body, seconds))
}

fn answered(args: &Args, data: &Value) -> String {
    if data["status"] != "answered" {
        return "The user did not answer in time (or put the question aside). Nothing was chosen: decide for yourself how to go on, and do not treat this as a yes.".to_owned();
    }
    let chosen = data["option"].as_str().map(|id| {
        let offered = args.given("options").and_then(Value::as_array).into_iter().flatten();
        let label = offered.filter(|option| option["id"] == id).find_map(|option| option["label"].as_str());
        label.map_or_else(|| format!("The user answered {id}."), |label| format!("The user chose \"{label}\" (id {id})."))
    });
    let wrote = data["text"].as_str().map(|text| format!("The user wrote: {text}"));
    chosen.into_iter().chain(wrote).collect::<Vec<_>>().join(" ")
}

pub fn call(api: &LocalApi, args: &Args, caller: &Caller) -> Answer {
    let folder = std::env::current_dir().ok();
    let (body, seconds) = body(args, caller, folder.as_deref())?;
    let limit = Duration::from_secs(seconds) + TO_ANSWER;
    let data = api.call_within(limit, "POST", "/v1/ask", Some(&body), Needs::Nothing).map_err(Refused::Failed)?;
    Ok(answered(args, &data))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::tests::{caller, invalid, with};

    #[test]
    fn a_question_carries_the_caller_and_its_folder() {
        let (asked, seconds) = body(&with(json!({ "question": " Ship it? ", "allowText": true })), &caller(), Some(Path::new("/work/fuyu"))).unwrap();
        assert_eq!(asked, json!({ "source": "mcp-claude-code", "name": "Claude Code", "title": "Ship it?", "allowText": true, "timeoutSeconds": 300, "cwd": "/work/fuyu" }));
        assert_eq!(seconds, 300);
        let args = json!({ "question": "Which?", "detail": "two", "options": [{ "id": "a", "label": " A " }, { "id": "b", "label": "B" }], "timeoutSeconds": 60 });
        let (asked, seconds) = body(&with(args), &caller(), None).unwrap();
        assert_eq!((&asked["body"], &asked["options"], seconds), (&json!("two"), &json!([{ "id": "a", "label": "A" }, { "id": "b", "label": "B" }]), 60));
        assert!(asked.get("cwd").is_none());
    }

    #[test]
    fn a_question_that_makes_no_sense_is_not_asked() {
        let two = |one: Value, other: Value| json!({ "question": "q", "options": [one, other] });
        let option = |id: &str, label: &str| json!({ "id": id, "label": label });
        for (args, why) in [
            (json!({}), "question must be a non-empty string"),
            (json!({ "question": "  " }), "question must be a non-empty string"),
            (json!({ "question": "q".repeat(201) }), "question is longer than 200 characters"),
            (json!({ "question": "q", "options": [option("a", "A")] }), "options must be a list of 2 to 4 { id, label }, or left out for yes / no"),
            (two(option("a", "A"), option("a", "B")), "option id a is used twice"),
            (two(option("A", "A"), option("b", "B")), "each option id must be 1 to 32 lowercase letters, digits, - or _"),
            (two(option("a", " "), option("b", "B")), "each option needs a label of 1 to 40 characters"),
            (json!({ "question": "q", "timeoutSeconds": 601 }), "timeoutSeconds must be a whole number from 1 to 600"),
            (json!({ "question": "q", "allowText": "yes" }), "allowText must be true or false"),
        ] {
            assert_eq!(invalid(body(&with(args), &caller(), None)), why);
        }
    }

    #[test]
    fn an_answer_names_the_choice_and_never_makes_one_up() {
        let asked = with(json!({ "question": "Which?", "options": [{ "id": "a", "label": "Alpha" }, { "id": "b", "label": "Beta" }] }));
        let said = |data: Value| answered(&asked, &data);
        assert_eq!(said(json!({ "status": "answered", "option": "b", "text": null })), "The user chose \"Beta\" (id b).");
        assert_eq!(said(json!({ "status": "answered", "option": "yes", "text": "but later" })), "The user answered yes. The user wrote: but later");
        assert_eq!(said(json!({ "status": "answered", "option": null, "text": "neither" })), "The user wrote: neither");
        for silent in [json!({ "status": "unanswered" }), json!({ "option": "a" }), Value::Null] {
            assert!(said(silent).ends_with("do not treat this as a yes."));
        }
    }
}
