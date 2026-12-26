use super::*;

pub(super) fn with(args: Value) -> Args {
    Args(args.as_object().cloned().expect("arguments are an object"))
}

pub(super) fn caller() -> Caller {
    Caller { source: "mcp-claude-code".into(), name: "Claude Code".into() }
}

pub(super) fn invalid<T>(refused: Result<T, Refused>) -> String {
    match refused {
        Err(Refused::Invalid(why)) => why,
        Err(Refused::Failed(why)) => panic!("it got as far as asking: {why}"),
        Ok(_) => panic!("it was taken"),
    }
}

fn answer(message: Value) -> Value {
    match step(&message, &mut Caller::default()) {
        Step::Answer(answer) => answer,
        _ => panic!("no answer to {message}"),
    }
}

#[test]
fn the_tools_are_the_ones_the_old_version_had_in_the_same_order() {
    let sample = include_str!("../../tests/samples/mcp-tools.json");
    let old: Vec<Value> = serde_json::from_str(sample).unwrap();
    let ours: Vec<Value> = TOOLS.iter().map(|tool| (tool.schema)()).collect();
    assert_eq!(ours, old);
    assert!(TOOLS.iter().zip(&ours).all(|(tool, schema)| schema["name"] == tool.name && !plugins::is_from_a_plugin(tool.name)));
}

#[test]
fn the_first_message_sets_the_version_and_who_calls() {
    let mut caller = Caller::default();
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26", "clientInfo": { "name": "claude-code" } } });
    let Step::Answer(answer) = step(&message, &mut caller) else { panic!("no answer") };
    assert_eq!((&answer["result"]["protocolVersion"], &answer["result"]["serverInfo"]["name"]), (&json!("2025-03-26"), &json!("fuyu")));
    assert_eq!(caller.source, "mcp-claude-code");
    assert_eq!(self::answer(json!({ "id": 1, "method": "initialize" }))["result"]["protocolVersion"], PROTOCOL);
}

#[test]
fn what_is_no_question_gets_no_answer_and_what_is_wrong_says_why() {
    let nothing = |message: Value| matches!(step(&message, &mut Caller::default()), Step::Nothing);
    assert!(nothing(json!({ "method": "notifications/initialized" })) && nothing(json!({ "id": null, "method": "ping" })) && nothing(json!([1])));
    assert_eq!(answer(json!({ "id": 7, "method": "ping" })), json!({ "jsonrpc": "2.0", "id": 7, "result": {} }));
    let code = |message: Value| answer(message)["error"]["code"].as_i64();
    assert_eq!(code(json!({ "id": "a", "method": "resources/list" })), Some(NO_SUCH_METHOD));
    assert_eq!(code(json!({ "id": 2, "method": "tools/call", "params": { "name": "notify", "arguments": [] } })), Some(WRONG_PARAMS));
    assert_eq!(code(json!({ "id": 2, "method": "tools/call", "params": {} })), Some(WRONG_PARAMS));
    assert_eq!(code(json!({ "id": 3 })), Some(NOT_A_REQUEST));
}

#[test]
fn a_cancelled_call_is_named() {
    let named = |method: &str, params: Value| match step(&json!({ "method": method, "params": params }), &mut Caller::default()) {
        Step::Cancel(asked) => Some(asked),
        _ => None,
    };
    assert_eq!(named("notifications/cancelled", json!({ "requestId": 7, "reason": "user" })), Some(json!(7)));
    assert_eq!(named("notifications/cancelled", json!({})), None);
    assert_eq!(named("notifications/progress", json!({ "requestId": 7 })), None);
}

#[test]
fn a_call_that_failed_can_be_read_and_one_that_makes_no_sense_is_an_error() {
    let failed = answered(&json!(3), Err(Refused::Failed("switched off".into())));
    assert_eq!(failed["result"], json!({ "content": [{ "type": "text", "text": "switched off" }], "isError": true }));
    assert_eq!(answered(&json!(3), Err(args::invalid("bad")))["error"], json!({ "code": WRONG_PARAMS, "message": "bad" }));
    assert_eq!(answered(&json!(3), Ok("fine".into()))["result"], json!({ "content": [{ "type": "text", "text": "fine" }] }));
    let nowhere = LocalApi::new(Some("nowhere".into()));
    assert_eq!(invalid(call(&nowhere, "nope", &with(json!({})), &caller())), "Unknown tool: nope");
}
