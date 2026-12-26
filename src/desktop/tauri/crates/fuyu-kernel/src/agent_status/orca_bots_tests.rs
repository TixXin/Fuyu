use super::*;
use serde_json::json;

const SESSION: &str = "0d4c1b7e-1111-4222-8333-444455556666";

fn wanted<'a>(title: &'a str, last_message: &'a str) -> Wanted<'a> {
    Wanted { session_id: Some(SESSION), title: Some(title), last_message: Some(last_message) }
}

fn refusal(code: &str, message: &str) -> Value {
    json!({ "id": "local", "ok": false, "error": { "code": code, "message": message } })
}

fn unknown() -> Value {
    refusal("agent_unknown", "No agent here has that ID.")
}

fn named(ids: &str) -> Value {
    refusal("agent_provider_id", &format!("{SESSION} is the agent's own conversation id, not its Orca session ID. Address it as {ids}."))
}

fn list(chats: Value) -> Value {
    json!({ "id": "1", "ok": true, "result": { "bot": "helper", "chats": chats } })
}

fn three_chats() -> Value {
    list(json!([
        { "id": "chat-home", "title": null, "lastActivityAt": 1_000, "lastAsked": "hi", "lastSaid": null, "home": true, "self": false, "closed": false },
        { "id": "chat-late", "title": "Weekly report", "lastActivityAt": 3_000, "lastAsked": "go", "lastSaid": "The weekly report is ready to read.", "home": false, "self": false, "closed": false },
        { "id": "chat-mid", "title": "Fix the login page", "lastActivityAt": 2_000, "lastAsked": "go", "lastSaid": "The login page works again in all browsers.", "home": false, "self": false, "closed": false }
    ]))
}

fn search(session: &Value, chats: &Value, wanted: &Wanted) -> (Search, String) {
    let mut notes = Vec::new();
    let ask = |args: &[&str]| match args {
        ["agent", "show", SESSION, "--json"] => Ok(session.clone()),
        ["bot", "chats", "--bot", "helper", "--json"] => Ok(chats.clone()),
        _ => panic!("unexpected command {args:?}"),
    };
    let found = find_with("helper", wanted, ask, |text| notes.push(text));
    (found, notes.join(", "))
}

fn matched(id: &str) -> Search {
    Search::Matched(id.to_string())
}

#[test]
fn the_agents_own_session_id_picks_the_chat_among_several() {
    let named = named("orca_session_id:chat-mid");
    let (found, notes) = search(&named, &three_chats(), &wanted("Weekly report", ""));
    assert_eq!((found, notes.as_str()), (matched("chat-mid"), "chat=bot-session"));
    let shown = json!({ "ok": true, "result": { "orcaSessionId": "chat-home", "kind": "chat", "places": [] } });
    assert_eq!(search(&shown, &three_chats(), &wanted("", "")).0, matched("chat-home"));
}

#[test]
fn a_session_id_that_names_two_chats_does_not_decide() {
    let two = named("orca_session_id:chat-mid or orca_session_id:chat-home");
    let (found, notes) = search(&two, &three_chats(), &wanted("Weekly report", ""));
    assert_eq!((found, notes.as_str()), (matched("chat-late"), "bot-session=failed(agent_provider_id), chat=bot-list"));
}

#[test]
fn one_chat_that_shows_the_title_or_the_last_reply_is_a_match() {
    let by_title = search(&unknown(), &three_chats(), &wanted("Fix the login page", ""));
    assert_eq!(by_title, (matched("chat-mid"), "bot-session=failed(agent_unknown), chat=bot-list".to_string()));
    let by_reply = search(&unknown(), &three_chats(), &wanted("Something else", "The login page works again in all browsers. Details follow."));
    assert_eq!(by_reply.0, matched("chat-mid"));
}

#[test]
fn when_none_of_several_fits_the_latest_one_is_only_a_guess() {
    let (found, notes) = search(&unknown(), &three_chats(), &wanted("Something else", "An answer nobody else gave today."));
    assert_eq!(found, Search::Guessed("chat-late".to_string()));
    assert_eq!(notes, "bot-session=failed(agent_unknown), bot-list=unmatched(3), chat=bot-latest");
    let one = list(json!([{ "id": "chat-home", "title": null, "lastActivityAt": 1_000 }]));
    assert_eq!(search(&unknown(), &one, &wanted("Something else", "")).0, Search::Guessed("chat-home".to_string()));
}

#[test]
fn a_bot_without_open_chats_has_nothing_to_open() {
    for chats in [json!([]), json!([{ "id": "chat-old", "title": "Weekly report", "lastActivityAt": 1_000, "closed": true }])] {
        let (found, notes) = search(&unknown(), &list(chats), &wanted("Weekly report", ""));
        assert_eq!((found, notes.as_str()), (Search::Missed, "bot-session=failed(agent_unknown), bot-list=empty"));
    }
}

#[test]
fn an_orca_that_gives_no_times_is_not_guessed_at() {
    let chats = list(json!([{ "id": "chat-a", "title": "One" }, { "id": "chat-b", "title": "Two" }]));
    let (found, notes) = search(&unknown(), &chats, &wanted("Three", ""));
    assert_eq!((found, notes.as_str()), (Search::Missed, "bot-session=failed(agent_unknown), bot-list=unmatched(2), bot-list=no-times"));
    assert_eq!(search(&unknown(), &chats, &wanted("Two", "")).0, matched("chat-b"));
}

#[test]
fn a_list_orca_refuses_is_logged_with_its_code() {
    let refused = refusal("invalid_argument", "No bot named helper");
    let (found, notes) = search(&unknown(), &refused, &wanted("Weekly report", ""));
    assert_eq!((found, notes.as_str()), (Search::NoList, "bot-session=failed(agent_unknown), bot-list=failed(invalid_argument)"));
}

#[test]
fn an_orca_that_does_not_answer_is_asked_only_once() {
    let mut notes = Vec::new();
    let asked = std::cell::Cell::new(0);
    let ask = |_: &[&str]| {
        asked.set(asked.get() + 1);
        Err("timeout".to_string())
    };
    assert_eq!(find_with("helper", &wanted("Weekly report", ""), ask, |text| notes.push(text)), Search::Missed);
    assert_eq!((asked.get(), notes), (1, vec!["bot-session=failed(timeout)".to_string()]));
}
