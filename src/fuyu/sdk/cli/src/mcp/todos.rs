use serde_json::{Map, Value, json};

use super::args::{Answer, Args, Refused, date_or_blank, invalid};
use super::caller::Caller;
use crate::local_api::{LocalApi, Needs};

const LONGEST_TITLE: usize = 500;
const LONGEST_NOTE: usize = 1000;
const LONGEST_ID: usize = 64;
const LONGEST_SOURCE: usize = 32;
const LONGEST_OTHER_ID: usize = 128;
const MOST_MINUTES: u64 = 600;
const DAY: &str = "^\\d{4}-\\d{2}-\\d{2}$";
const SOURCE: &str = "^[a-z0-9-]{1,32}$";

pub fn list_schema() -> Value {
    json!({
        "name": "list_todos",
        "title": "List todos in Fuyu",
        "description": "List Fuyu's todos (today's list and the later scheduled list). Pass date (YYYY-MM-DD) for a specific future or archived day, or source (and optional externalId) to filter synced todos. Read only.",
        "annotations": { "readOnlyHint": true },
        "inputSchema": {
            "type": "object",
            "properties": {
                "date": { "type": "string", "pattern": DAY, "description": "Optional YYYY-MM-DD for a specific future or archived day." },
                "source": { "type": "string", "pattern": SOURCE, "description": "Optional external sync source filter." },
                "externalId": { "type": "string", "maxLength": LONGEST_OTHER_ID, "description": "Optional external id filter (requires source)." }
            }
        }
    })
}

pub fn add_schema() -> Value {
    json!({
        "name": "add_todo",
        "title": "Add a todo in Fuyu",
        "description": "Add a todo to the top of today's list in Fuyu, or to the later list when date is after today. When both source and externalId are given, updates the matching active todo in place if it already exists. Needs \"Allow changes\" in Fuyu > Settings > Local API.",
        "inputSchema": {
            "type": "object",
            "required": ["title"],
            "properties": {
                "title": { "type": "string", "maxLength": LONGEST_TITLE, "description": "Todo title." },
                "date": { "type": "string", "pattern": DAY, "description": "Optional YYYY-MM-DD; a later date puts it on the later list." },
                "project": { "type": "string", "description": "Optional project name." },
                "note": { "type": "string", "maxLength": LONGEST_NOTE, "description": "Optional todo note (up to 1000 characters)." },
                "deadline": { "type": "string", "pattern": DAY, "description": "Optional deadline date (YYYY-MM-DD)." },
                "source": { "type": "string", "pattern": SOURCE, "description": "Optional external sync source (must be paired with externalId)." },
                "externalId": { "type": "string", "maxLength": LONGEST_OTHER_ID, "description": "Optional external sync id (must be paired with source)." }
            }
        }
    })
}

pub fn update_schema() -> Value {
    json!({
        "name": "update_todo",
        "title": "Update a todo in Fuyu",
        "description": "Update a todo in Fuyu (today's list or later scheduled list) by id: rename, mark completed or incomplete, reschedule with date, change or clear project/note/deadline, or add focus minutes. Needs \"Allow changes\" in Fuyu > Settings > Local API.",
        "inputSchema": {
            "type": "object",
            "required": ["id"],
            "properties": {
                "id": { "type": "string", "maxLength": LONGEST_ID, "description": "Todo id from list_todos or add_todo." },
                "title": { "type": "string", "maxLength": LONGEST_TITLE, "description": "New todo title." },
                "completed": { "type": "boolean", "description": "Completion state (today's list, or pair with date=today for a scheduled todo)." },
                "date": { "type": "string", "pattern": DAY, "description": "Move to today or reschedule to a later YYYY-MM-DD." },
                "project": { "type": ["string", "null"], "description": "Project name, or null/empty to clear." },
                "note": { "type": ["string", "null"], "maxLength": LONGEST_NOTE, "description": "Todo note, or null/empty to clear." },
                "deadline": { "type": ["string", "null"], "description": "Deadline YYYY-MM-DD, or null/empty to clear." },
                "addFocusMinutes": { "type": "integer", "minimum": 1, "maximum": MOST_MINUTES, "description": "Focus minutes to add (1-600, today's list only)." }
            }
        }
    })
}

pub fn delete_schema() -> Value {
    json!({
        "name": "delete_todo",
        "title": "Delete a todo in Fuyu",
        "description": "Delete a todo from today's list or the later scheduled list in Fuyu by id. Needs \"Allow changes\" in Fuyu > Settings > Local API.",
        "annotations": { "destructiveHint": true },
        "inputSchema": {
            "type": "object",
            "required": ["id"],
            "properties": {
                "id": { "type": "string", "maxLength": LONGEST_ID, "description": "Todo id from list_todos or add_todo." }
            }
        }
    })
}

pub fn append_schema() -> Value {
    json!({
        "name": "append_note",
        "title": "Append to today's note in Fuyu",
        "description": "Append one line to today's daily note in Fuyu. Needs \"Allow changes\" in Fuyu > Settings > Local API.",
        "inputSchema": {
            "type": "object",
            "required": ["text"],
            "properties": {
                "text": { "type": "string", "description": "The line to append." }
            }
        }
    })
}

fn id(args: &Args) -> Result<&str, Refused> {
    let id = args.given("id").and_then(Value::as_str).ok_or_else(|| invalid("id must be a non-empty string"))?;
    let fits = (1..=LONGEST_ID).contains(&id.len()) && id.bytes().all(|one| one.is_ascii_alphanumeric() || matches!(one, b'-' | b'_' | b'.'));
    if fits { Ok(id) } else { Err(invalid("id has characters that are not allowed in a todo id")) }
}

fn synced(args: &Args) -> Result<(Option<&str>, Option<&str>), Refused> {
    let source = args.given("source").map(|value| {
        let fits = |text: &&str| (1..=LONGEST_SOURCE).contains(&text.len()) && text.bytes().all(|one| one.is_ascii_lowercase() || one.is_ascii_digit() || one == b'-');
        value.as_str().filter(fits).ok_or_else(|| invalid("source must be 1 to 32 lowercase letters, digits, or '-'"))
    });
    let source = source.transpose()?;
    let other = args.given("externalId").map(|value| {
        let fits = |text: &&str| (1..=LONGEST_OTHER_ID).contains(&text.chars().count()) && !text.chars().any(|one| one.is_control() || one.is_whitespace());
        value.as_str().filter(fits).ok_or_else(|| invalid("externalId must be 1 to 128 non-whitespace characters"))
    });
    Ok((source, other.transpose()?))
}

fn in_a_query(text: &str) -> String {
    let mut written = String::with_capacity(text.len());
    for one in text.bytes() {
        if one.is_ascii_alphanumeric() || matches!(one, b'-' | b'_' | b'.' | b'~') {
            written.push(one.into());
        } else {
            written.push_str(&format!("%{one:02X}"));
        }
    }
    written
}

fn listed(args: &Args) -> Result<String, Refused> {
    let date = args.date("date")?;
    let (source, other) = synced(args)?;
    if other.is_some() && source.is_none() {
        return Err(invalid("externalId requires source"));
    }
    let asked = [("date", date.as_deref()), ("source", source), ("externalId", other)];
    let asked: Vec<String> = asked.into_iter().filter_map(|(name, value)| Some(format!("{name}={}", in_a_query(value?)))).collect();
    Ok(if asked.is_empty() { "/v1/todos".to_owned() } else { format!("/v1/todos?{}", asked.join("&")) })
}

fn added(args: &Args) -> Result<Value, Refused> {
    let mut body = json!({ "title": args.needed_text("title", LONGEST_TITLE)? });
    let mut put = |name: &str, value: Option<String>| {
        if let Some(value) = value {
            body[name] = json!(value);
        }
    };
    put("date", args.date("date")?);
    put("project", args.text("project", LONGEST_TITLE)?);
    put("note", args.text("note", LONGEST_NOTE)?);
    put("deadline", args.date("deadline")?);
    let (source, other) = synced(args)?;
    if source.is_some() != other.is_some() {
        return Err(invalid("source and externalId must be provided together"));
    }
    put("source", source.map(str::to_owned));
    put("externalId", other.map(str::to_owned));
    Ok(body)
}

fn updated(args: &Args) -> Result<Map<String, Value>, Refused> {
    let mut body = Map::new();
    if args.has("title") {
        body.insert("title".into(), json!(args.needed_text("title", LONGEST_TITLE)?));
    }
    if let Some(completed) = args.0.get("completed") {
        body.insert("completed".into(), json!(completed.as_bool().ok_or_else(|| invalid("completed must be true or false"))?));
    }
    if args.has("date") {
        body.insert("date".into(), json!(args.date("date")?.ok_or_else(|| invalid("date must look like YYYY-MM-DD"))?));
    }
    let project = args.text_or_null("project", |_| true, || "project must be a string or null".to_owned())?;
    let note = args.text_or_null("note", |note| note.chars().count() <= LONGEST_NOTE, || format!("note must be a string of at most {LONGEST_NOTE} characters or null"))?;
    let deadline = args.text_or_null("deadline", date_or_blank, || "deadline must look like YYYY-MM-DD or be empty/null".to_owned())?;
    for (name, value) in [("project", project), ("note", note), ("deadline", deadline)] {
        body.extend(value.map(|value| (name.to_owned(), value)));
    }
    if args.has("addFocusMinutes") {
        let minutes = args.whole("addFocusMinutes", 1..=MOST_MINUTES)?;
        body.insert("addFocusMinutes".into(), json!(minutes.ok_or_else(|| invalid(format!("addFocusMinutes must be a whole number from 1 to {MOST_MINUTES}")))?));
    }
    if body.is_empty() {
        return Err(invalid("update_todo needs at least one field to change"));
    }
    Ok(body)
}

pub fn list(api: &LocalApi, args: &Args, _: &Caller) -> Answer {
    let data = api.call("GET", &listed(args)?, None, Needs::Nothing).map_err(Refused::Failed)?;
    Ok(format!("{data:#}"))
}

pub fn add(api: &LocalApi, args: &Args, _: &Caller) -> Answer {
    let data = api.call("POST", "/v1/todos", Some(&added(args)?), Needs::Write).map_err(Refused::Failed)?;
    Ok(format!("Added to Fuyu's todos: {data}"))
}

pub fn update(api: &LocalApi, args: &Args, _: &Caller) -> Answer {
    let path = format!("/v1/todos/{}", id(args)?);
    let data = api.call("PATCH", &path, Some(&Value::Object(updated(args)?)), Needs::Write).map_err(Refused::Failed)?;
    Ok(format!("Updated todo in Fuyu: {data}"))
}

pub fn delete(api: &LocalApi, args: &Args, _: &Caller) -> Answer {
    let data = api.call("DELETE", &format!("/v1/todos/{}", id(args)?), None, Needs::Write).map_err(Refused::Failed)?;
    Ok(format!("Deleted todo from Fuyu: {data}"))
}

pub fn append(api: &LocalApi, args: &Args, _: &Caller) -> Answer {
    let body = json!({ "append": args.needed_text("text", usize::MAX)? });
    api.call("PUT", "/v1/note", Some(&body), Needs::Write).map_err(Refused::Failed)?;
    Ok("Appended to today's note in Fuyu.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::tests::{invalid, with};

    #[test]
    fn a_list_is_asked_for_by_day_and_by_where_it_came_from() {
        assert_eq!(listed(&with(json!({}))).unwrap(), "/v1/todos");
        let asked = json!({ "date": "2026-12-09", "source": "ticktick", "externalId": "a:b/c 好".replace(' ', "") });
        assert_eq!(listed(&with(asked)).unwrap(), "/v1/todos?date=2026-12-09&source=ticktick&externalId=a%3Ab%2Fc%E5%A5%BD");
        assert_eq!(invalid(listed(&with(json!({ "externalId": "abc" })))), "externalId requires source");
        assert_eq!(invalid(listed(&with(json!({ "date": "2026/12/09" })))), "date must look like YYYY-MM-DD");
        assert_eq!(invalid(listed(&with(json!({ "source": "Tick Tick" })))), "source must be 1 to 32 lowercase letters, digits, or '-'");
        assert_eq!(invalid(listed(&with(json!({ "source": "a", "externalId": "b c" })))), "externalId must be 1 to 128 non-whitespace characters");
    }

    #[test]
    fn a_new_one_carries_only_what_was_given() {
        let whole = json!({ "title": "写周报", "date": "2026-12-01", "project": "Work", "note": "摘要", "deadline": "2026-12-05", "source": "ticktick", "externalId": "t-1" });
        assert_eq!(added(&with(whole.clone())).unwrap(), whole);
        assert_eq!(added(&with(json!({ "title": " 写周报 ", "note": " ", "date": null }))).unwrap(), json!({ "title": "写周报" }));
        assert_eq!(invalid(added(&with(json!({ "title": 3 })))), "title must be a non-empty string");
        assert_eq!(invalid(added(&with(json!({ "title": "x", "source": "ticktick" })))), "source and externalId must be provided together");
        assert_eq!(invalid(added(&with(json!({ "title": "x", "note": "x".repeat(1001) })))), "note is longer than 1000 characters");
    }

    #[test]
    fn a_change_says_what_to_clear_and_needs_something_to_change() {
        let whole = json!({ "title": "新标题", "date": "2026-12-10", "project": null, "note": "", "deadline": " ", "completed": true, "addFocusMinutes": 25 });
        assert_eq!(Value::Object(updated(&with(whole.clone())).unwrap()), whole);
        for (args, why) in [
            (json!({ "id": "abc" }), "update_todo needs at least one field to change"),
            (json!({ "title": null }), "title must be a non-empty string"),
            (json!({ "completed": null }), "completed must be true or false"),
            (json!({ "date": null }), "date must look like YYYY-MM-DD"),
            (json!({ "project": 1 }), "project must be a string or null"),
            (json!({ "note": "x".repeat(1001) }), "note must be a string of at most 1000 characters or null"),
            (json!({ "deadline": "soon" }), "deadline must look like YYYY-MM-DD or be empty/null"),
            (json!({ "addFocusMinutes": null }), "addFocusMinutes must be a whole number from 1 to 600"),
            (json!({ "addFocusMinutes": 601 }), "addFocusMinutes must be a whole number from 1 to 600"),
        ] {
            assert_eq!(invalid(updated(&with(args))), why);
        }
    }

    #[test]
    fn an_id_cannot_lead_anywhere_else() {
        assert_eq!(id(&with(json!({ "id": "abc-1_2.3" }))).unwrap(), "abc-1_2.3");
        assert_eq!(invalid(id(&with(json!({})))), "id must be a non-empty string");
        for id_given in ["", "../x", "a b", "a?b"] {
            assert_eq!(invalid(id(&with(json!({ "id": id_given })))), "id has characters that are not allowed in a todo id");
        }
        assert!(id(&with(json!({ "id": "a".repeat(65) }))).is_err());
    }
}
