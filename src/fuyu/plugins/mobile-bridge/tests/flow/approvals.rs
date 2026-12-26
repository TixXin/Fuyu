use fuyu_contracts_agents::approvals::{Approval, Choice, Closed, Grant, Kind, Question, Reason, Verdict};
use fuyu_contracts_agents::control::{Outcome, Via};
use mobile_bridge::services::ApprovalsV1;
use mobile_bridge::wire::b64;
use serde_json::{Value, json};

use crate::world::phone::Phone;
use crate::world::{NOW, World, page};

fn wants(id: &str) -> Approval {
    Approval {
        id: id.into(),
        digest: format!("digest of {id}"),
        agent: "claude".into(),
        session: "s1".into(),
        folder: "C:/work".into(),
        tool: "Bash".into(),
        input: r#"{"command":"pnpm test"}"#.into(),
        at_ms: NOW,
        can_decide: true,
        always: vec!["Bash(pnpm test:*)".into()],
        ..Approval::default()
    }
}

fn asks(id: &str) -> Approval {
    let option = |label: &str| Choice { label: label.into(), ..Choice::default() };
    let question = Question { question: "Which one?".into(), options: vec![option("A"), option("B")], ..Question::default() };
    Approval { kind: Kind::Question, questions: vec![question], always: Vec::new(), ..wants(id) }
}

const FIRST: u64 = 700_000_000_001;

struct Desk {
    world: World,
    phone: Phone,
    link: u64,
}

fn desk(grant: Grant, waiting: Vec<Approval>) -> Desk {
    let mut world = World::new();
    let mut phone = Phone::new("phone-0001", "A");
    let link = world.paired(&mut phone);
    world.net.net().grant = grant;
    world.net.net().waiting = waiting;
    Desk { world, phone, link }
}

impl Desk {
    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.world.ask(self.link, &mut self.phone, method, params)
    }

    fn listed(&mut self) -> Vec<Value> {
        self.ask("approvals.list", json!({}))["r"]["approvals"].as_array().unwrap().clone()
    }

    fn decide(&mut self, params: Value) -> Result<Value, String> {
        let answer = self.ask("approvals.decide", params);
        if answer["ok"] == true { Ok(answer["r"].clone()) } else { Err(answer["e"]["code"].as_str().unwrap().to_owned()) }
    }

    fn decided(&self) -> usize {
        self.world.net.net().decided.len()
    }
}

#[test]
fn a_request_reads_as_phones_know_it() {
    let mut desk = desk(Grant::Always, vec![wants("a"), asks("q")]);
    let listed = desk.listed();
    let scope = listed[0]["sessionAllow"]["id"].clone();
    assert_eq!(
        listed[0],
        json!({
            "id": FIRST, "kind": "permission", "agent": "claude", "sessionId": "s1", "cwd": "C:/work", "toolName": "Bash",
            "toolInput": { "command": "pnpm test" }, "receivedAt": NOW, "canDecide": true,
            "sessionAllow": {
                "id": scope, "kind": "tool", "rule": "Bash(pnpm test:*)",
                "summary": { "zh-CN": "Bash(pnpm test:*)", "en": "Bash(pnpm test:*)" },
            },
        })
    );
    assert_eq!((listed[1]["kind"].as_str(), listed[1]["id"].as_u64()), (Some("question"), Some(FIRST + 1)));
    assert_eq!(listed[1]["questions"][0]["options"], json!([{ "label": "A" }, { "label": "B" }]));
    assert_eq!(desk.listed(), listed);
}

#[test]
fn each_grant_reaches_only_so_far() {
    for (grant, codes) in [
        (Grant::None, ["PERMISSION_DENIED", "PERMISSION_DENIED", "PERMISSION_DENIED", "PERMISSION_DENIED"]),
        (Grant::Deny, ["", "NOT_PERMITTED", "NOT_PERMITTED", "NOT_PERMITTED"]),
        (Grant::Allow, ["", "", "NOT_PERMITTED", "NOT_PERMITTED"]),
        (Grant::Always, ["", "", "", ""]),
    ] {
        let mut desk = desk(Grant::Always, vec![wants("a"), asks("q")]);
        let listed = desk.listed();
        let (tool, question, scope) = (&listed[0]["id"], &listed[1]["id"], &listed[0]["sessionAllow"]["id"]);
        desk.world.net.net().grant = grant;
        let tries = [
            json!({ "id": tool, "decision": "deny", "message": "no" }),
            json!({ "id": tool, "decision": "allow" }),
            json!({ "id": question, "decision": "answer", "answers": { "Which one?": "A" } }),
            json!({ "id": tool, "decision": "allowSession", "sessionAllowId": scope }),
        ];
        for (params, code) in tries.into_iter().zip(codes) {
            assert_eq!(desk.decide(params).err().unwrap_or_default(), code, "{grant:?}");
        }
        assert_eq!(desk.decided(), codes.iter().filter(|code| code.is_empty()).count());
        let listed = desk.listed();
        assert_eq!(listed[0].get("sessionAllow").is_some(), grant == Grant::Always);
        assert_eq!((&listed[0]["canDecide"], &listed[1]["canDecide"]), (&json!(true), &json!(grant == Grant::Always)));
    }
}

#[test]
fn a_decision_goes_on_with_what_it_was_made_about() {
    let mut desk = desk(Grant::Allow, vec![wants("a")]);
    let id = desk.listed()[0]["id"].clone();
    let done = desk.decide(json!({ "id": id, "decision": "deny", "message": "not\u{7} now" })).unwrap();
    assert_eq!(done, json!({ "accepted": true, "id": id, "decision": "deny" }));
    let decided = desk.world.net.net().decided.remove(0);
    assert_eq!((decided.id.as_str(), decided.digest.as_str(), decided.verdict), ("a", "digest of a", Verdict::Deny));
    assert_eq!(decided.message, "not now");
}

#[test]
fn a_request_that_changed_or_went_is_not_decided() {
    let mut desk = desk(Grant::Always, vec![wants("a")]);
    let id = desk.listed()[0]["id"].clone();
    desk.world.net.net().waiting[0].digest = "another".into();
    assert_eq!(desk.decide(json!({ "id": id, "decision": "allow" })).unwrap_err(), "NOT_FOUND");
    let now = desk.listed()[0]["id"].clone();
    assert_ne!(now, id);
    desk.world.net.net().waiting.clear();
    assert_eq!(desk.decide(json!({ "id": now, "decision": "allow" })).unwrap_err(), "NOT_FOUND");
    assert_eq!(desk.decide(json!({ "id": 5, "decision": "allow" })).unwrap_err(), "NOT_FOUND");
    assert_eq!(desk.decided(), 0);
}

#[test]
fn an_answer_has_to_fit_its_request() {
    let far = Approval { can_decide: false, ..wants("far") };
    let long = Approval { input: format!("\"{}\"", "x".repeat(60_001)), ..wants("long") };
    let odd = Approval { questions: Vec::new(), ..asks("odd") };
    let mut desk = desk(Grant::Always, vec![wants("a"), asks("q"), far, long, odd]);
    let listed = desk.listed();
    let id = |at: usize| listed[at]["id"].clone();
    assert_eq!(listed.iter().map(|one| one["canDecide"] == true).collect::<Vec<_>>(), [true, true, false, false, false]);
    for (params, code) in [
        (json!({ "id": id(0), "decision": "answer", "answers": { "Which one?": "A" } }), "UNSUPPORTED_KIND"),
        (json!({ "id": id(1), "decision": "allow" }), "UNSUPPORTED_KIND"),
        (json!({ "id": id(2), "decision": "allow" }), "UNSUPPORTED_KIND"),
        (json!({ "id": id(3), "decision": "allow" }), "UNSUPPORTED_KIND"),
        (json!({ "id": id(4), "decision": "answer", "answers": { "Which one?": "A" } }), "UNSUPPORTED_KIND"),
        (json!({ "id": id(0), "decision": "allowSession", "sessionAllowId": "another" }), "SCOPE_MISMATCH"),
        (json!({ "id": id(0), "decision": "allowSession" }), "BAD_PARAMS"),
        (json!({ "id": id(0), "decision": "allow", "sessionAllowId": "x" }), "BAD_PARAMS"),
        (json!({ "id": id(0), "decision": "allow", "answers": {} }), "BAD_PARAMS"),
        (json!({ "id": id(1), "decision": "answer", "answers": {} }), "BAD_PARAMS"),
        (json!({ "id": id(1), "decision": "answer", "answers": { "Which one?": "A" }, "message": "x" }), "BAD_PARAMS"),
        (json!({ "id": id(0), "decision": "deny", "message": "x".repeat(501) }), "BAD_PARAMS"),
        (json!({ "id": id(0), "decision": "yes" }), "BAD_PARAMS"),
        (json!({ "decision": "allow" }), "BAD_PARAMS"),
    ] {
        assert_eq!(desk.decide(params.clone()).unwrap_err(), code, "{params}");
    }
    assert_eq!(desk.decided(), 0);
}

#[test]
fn what_the_computer_answers_is_told_in_the_words_phones_know() {
    let mut desk = desk(Grant::Always, vec![wants("a")]);
    let id = desk.listed()[0]["id"].clone();
    for (said, code) in [
        ("settled", "ALREADY_DECIDED"),
        ("unknown", "NOT_FOUND"),
        ("changed", "NOT_FOUND"),
        ("not-user", "PERMISSION_DENIED"),
        ("rate-limited", "RATE_LIMITED"),
        ("unsupported", "UNSUPPORTED_KIND"),
        ("too-long", "UNSUPPORTED_KIND"),
        ("not-shipped", "UNSUPPORTED_KIND"),
        ("not-noted", "FAILED"),
        ("gone", "FAILED"),
    ] {
        desk.world.net.net().decision = Some(said);
        assert_eq!(desk.decide(json!({ "id": id, "decision": "allow" })).unwrap_err(), code);
    }
}

#[test]
fn leaving_waiting_and_opening_again_decide_nothing() {
    let mut desk = desk(Grant::Always, vec![wants("a")]);
    let id = desk.listed()[0]["id"].clone();
    desk.world.fake.pass(24 * 60 * 60 * 1000);
    desk.world.drops(desk.link);
    desk.world.reopen(&[]);
    assert_eq!(desk.decided(), 0);
    let (_, frame) = desk.phone.request("approvals.decide", json!({ "id": id, "decision": "allow" }));
    desk.world.message(desk.link, &frame);
    assert_eq!(desk.decided(), 0);
}

#[test]
fn a_decision_sent_again_is_made_once() {
    let mut desk = desk(Grant::Always, vec![wants("a")]);
    let id = desk.listed()[0]["id"].clone();
    let (_, frame) = desk.phone.request("approvals.decide", json!({ "id": id, "decision": "allow" }));
    desk.world.message(desk.link, &frame);
    desk.world.message(desk.link, &frame);
    assert_eq!(desk.decided(), 1);
}

#[test]
fn requests_that_come_and_go_are_told_at_once() {
    let mut desk = desk(Grant::Allow, Vec::new());
    desk.world.heard(&mut desk.phone);
    desk.world.fake.emit(ApprovalsV1::arrived(), &wants("a"));
    let told = desk.world.heard(&mut desk.phone);
    assert_eq!(told.iter().map(|one| one["n"].as_str().unwrap()).collect::<Vec<_>>(), ["approvals.arrived", "agents.changed"]);
    let number = told[0]["d"]["approval"]["id"].clone();
    assert!(told[0]["d"]["approval"].get("sessionAllow").is_none());
    let closed = Closed { id: "a".into(), reason: Reason::AnsweredElsewhere, verdict: None };
    desk.world.fake.emit(ApprovalsV1::closed(), &closed);
    let told = desk.world.heard(&mut desk.phone);
    assert_eq!(told[0]["n"], "approvals.closed");
    assert_eq!(told[0]["d"], json!({ "id": number, "reason": "answeredElsewhere", "at": NOW }));
}

#[test]
fn requests_go_by_the_numbers_the_main_program_gives() {
    let mut desk = desk(Grant::Allow, vec![wants("a"), wants("b")]);
    let first: Vec<u64> = desk.listed().iter().map(|one| one["id"].as_u64().unwrap()).collect();
    desk.world.reopen(&[]);
    let again: Vec<u64> = desk.listed().iter().map(|one| one["id"].as_u64().unwrap()).collect();
    assert_eq!(first, again);
    desk.world.net.net().waiting = vec![wants("c")];
    assert!(desk.listed()[0]["id"].as_u64().unwrap() > first[1]);
    assert!(first.iter().all(|number| *number < 1_000_000_000_000));
    desk.world.relay.gives_no_numbers();
    desk.world.net.net().waiting = vec![wants("c"), wants("d")];
    assert!(desk.listed().is_empty());
    desk.world.heard(&mut desk.phone);
    desk.world.fake.emit(ApprovalsV1::arrived(), &wants("e"));
    assert!(desk.world.heard(&mut desk.phone).is_empty());
}

#[test]
fn only_a_sent_message_counts_as_sent() {
    let mut desk = desk(Grant::Allow, Vec::new());
    let say = json!({ "provider": "claude", "sessionId": "s1", "text": "go on", "clientId": "c-1" });
    assert_eq!(desk.ask("control.sendPrompt", say.clone())["r"]["accepted"], false);
    desk.world.control.answer(Outcome { via: Some(Via::CommandLine), no: None });
    let sent = desk.ask("control.sendPrompt", say.clone());
    assert_eq!(sent["r"], json!({ "accepted": true, "tierUsed": "L1", "mode": "cli" }));
    assert_eq!(desk.ask("control.sendPrompt", say.clone())["r"], sent["r"]);
    assert_eq!(desk.world.control.said().len(), 2);
    desk.world.reopen(&[]);
    assert_eq!(desk.ask("control.sendPrompt", say.clone())["r"], sent["r"]);
    assert_eq!(desk.world.control.said().len(), 2);
    desk.world.fake.pass(24 * 60 * 60 * 1000 + 1);
    desk.ask("control.sendPrompt", say);
    let mut plain = json!({ "provider": "claude", "sessionId": "s1", "text": "again" });
    desk.ask("control.sendPrompt", plain.clone());
    desk.ask("control.sendPrompt", plain.clone());
    assert_eq!(desk.world.control.said().len(), 5);
    plain["text"] = json!("  ");
    assert_eq!(desk.ask("control.sendPrompt", plain.clone())["e"]["code"], "BAD_PARAMS");
    plain["text"] = json!("x".repeat(32_769));
    assert_eq!(desk.ask("control.sendPrompt", plain.clone())["e"]["code"], "BAD_PARAMS");
    plain["text"] = json!("ok");
    plain["permissionMode"] = json!("acceptEdits");
    assert_eq!(desk.ask("control.sendPrompt", plain)["e"]["code"], "UNSUPPORTED");
    assert_eq!(desk.world.control.said().len(), 5);
}

#[test]
fn the_main_program_is_told_which_phones_are_paired_and_when_one_is_gone() {
    let mut desk = desk(Grant::Allow, Vec::new());
    let told = desk.world.relay.phones_told();
    assert_eq!(told.len(), 1);
    assert_eq!((told[0].name.as_str(), b64(&told[0].public.0)), ("A", desk.phone.public()));
    desk.world.reopen(&[]);
    assert_eq!(desk.world.relay.phones_told(), told);
    desk.world.fake.click(&page(), "吊销");
    desk.world.fake.click(&page(), "确定吊销");
    assert_eq!(desk.world.relay.phones_told(), []);
}
