mod common;

use common::{CLAUDE, CODEX, NOW, PHONE, World};
use fuyu_contracts_agents::approvals::{Approval, Closed, Decide, Grant, Reason, Verdict, code};
use fuyu_contracts_agents::harness::Answered;
use fuyu_system_relay::Shown;

const APPROVALS: &str = "agents.approvals/v1";

fn card(id: &str, at_ms: u64) -> Approval {
    Approval {
        id: id.into(),
        digest: format!("digest-{id}"),
        agent: "claudeCode".into(),
        session: "s".into(),
        tool: "Bash".into(),
        at_ms,
        deadline_ms: NOW + 600_000,
        can_decide: true,
        ..Approval::default()
    }
}

fn holding() -> World {
    let world = World::new();
    world.relay.set_taker("claudeCode", Some(CLAUDE));
    world.relay.set_taker("codex", Some(CODEX));
    world
}

fn hand(world: &mut World, plugin: &str, cards: &[Approval]) {
    world.call_from(&[plugin], "agents.harness/v1", "approvals", &cards).unwrap();
}

fn listed(world: &mut World) -> Vec<String> {
    let found = world.call_from(&[PHONE], APPROVALS, "list", &()).unwrap();
    let cards: Vec<Approval> = serde_json::from_value(found).unwrap();
    cards.into_iter().map(|card| card.id).collect()
}

fn deny(id: &str) -> Decide {
    Decide { id: id.into(), digest: format!("digest-{id}"), verdict: Verdict::Deny, ..Decide::default() }
}

fn refused(world: &mut World, caller: &str, decide: &Decide) -> String {
    world.call_from(&[caller], APPROVALS, "decide", decide).unwrap_err().code
}

fn news(world: &mut World) -> Vec<(String, String)> {
    let told = std::mem::take(&mut world.news);
    told.into_iter()
        .filter(|(signal, _)| signal != "wanted")
        .map(|(signal, body)| (signal, body["id"].as_str().unwrap_or_default().to_owned()))
        .collect()
}

fn answer(world: &mut World, plugin: &str, id: &str, failure: Option<&str>) {
    let answered = Answered { id: id.into(), failure: failure.map(str::to_owned) };
    world.call_from(&[plugin], "agents.harness/v1", "answered", &answered).unwrap();
}

#[test]
fn the_cards_of_every_agent_are_listed_and_told_as_they_come_and_go() {
    let mut world = holding();
    hand(&mut world, CLAUDE, &[card("a", NOW + 2)]);
    hand(&mut world, CODEX, &[Approval { agent: "codex".into(), deadline_ms: NOW, ..card("b", NOW + 1) }]);
    assert_eq!(listed(&mut world), ["b", "a"]);
    assert_eq!(news(&mut world), [("arrived".into(), "a".into()), ("arrived".into(), "b".into())]);
    hand(&mut world, CLAUDE, &[]);
    hand(&mut world, CODEX, &[]);
    let gone: Vec<Closed> = world.news.iter().map(|(_, body)| serde_json::from_value(body.clone()).unwrap()).collect();
    let reasons: Vec<Reason> = gone.iter().map(|closed| closed.reason).collect();
    assert_eq!(reasons, [Reason::AnsweredElsewhere, Reason::Timeout]);
    assert!(listed(&mut world).is_empty());
}

#[test]
fn an_answer_waits_for_the_plugin_that_holds_the_card() {
    let mut world = holding();
    hand(&mut world, CLAUDE, &[card("a", NOW)]);
    news(&mut world);
    let call = world.begin(PHONE, APPROVALS, "decide", &deny("a"));
    assert_eq!(news(&mut world), [("decide".into(), "a".into())]);
    assert_eq!(world.ended(call), None);
    assert_eq!(refused(&mut world, PHONE, &deny("a")), code::SETTLED);
    answer(&mut world, CODEX, "a", None);
    assert_eq!(world.ended(call), None);
    answer(&mut world, CLAUDE, "a", None);
    assert!(world.ended(call).is_some_and(|result| result.is_ok()));
    hand(&mut world, CLAUDE, &[]);
    let closed: Closed = serde_json::from_value(world.news.remove(0).1).unwrap();
    assert_eq!((closed.reason, closed.verdict), (Reason::Decided, Some(Verdict::Deny)));
}

#[test]
fn the_holder_learns_who_the_decision_started_with() {
    let mut world = holding();
    hand(&mut world, CLAUDE, &[card("a", NOW)]);
    world.news.clear();
    let forged = Decide { origin: "@someone/else".into(), phone: "My phone".into(), ..deny("a") };
    world.begin(PHONE, APPROVALS, "decide", &forged);
    let told = world.news.remove(0).1;
    assert_eq!((told["origin"].as_str(), told["phone"].as_str()), (Some(PHONE), Some("")));
}

#[test]
fn a_refusal_of_the_main_program_comes_back_and_the_card_keeps_waiting() {
    let mut world = holding();
    hand(&mut world, CLAUDE, &[card("a", NOW)]);
    world.relay.tap(Some("One"));
    let allow = Decide { verdict: Verdict::Allow, ..deny("a") };
    let call = world.begin(PHONE, APPROVALS, "decide", &allow);
    answer(&mut world, CLAUDE, "a", Some(code::NOT_USER));
    let ended = world.ended(call).expect("it returned");
    assert_eq!(ended.unwrap_err().code, code::NOT_USER);
    assert_eq!(listed(&mut world), ["a"]);
}

#[test]
fn only_the_phone_remote_may_answer_and_only_what_it_saw() {
    let mut world = holding();
    hand(&mut world, CLAUDE, &[card("a", NOW)]);
    news(&mut world);
    assert_eq!(refused(&mut world, "@someone/else", &deny("a")), code::UNSUPPORTED);
    assert_eq!(refused(&mut world, PHONE, &deny("gone")), code::UNKNOWN);
    let other = Decide { digest: "old".into(), ..deny("a") };
    assert_eq!(refused(&mut world, PHONE, &other), code::CHANGED);
    assert!(news(&mut world).is_empty());
    let grant = |world: &mut World, caller: &str| -> Grant {
        serde_json::from_value(world.call_from(&[caller], APPROVALS, "grant", &()).unwrap()).unwrap()
    };
    assert_eq!(grant(&mut world, PHONE), Grant::Allow);
    assert_eq!(grant(&mut world, "@someone/else"), Grant::None);
}

#[test]
fn a_card_counts_only_from_the_plugin_that_takes_the_hooks_of_its_agent() {
    let mut world = holding();
    hand(&mut world, "@someone/else", &[card("fake", NOW)]);
    hand(&mut world, "@someone/else", &[Approval { agent: "nobodys".into(), ..card("made-up", NOW) }]);
    assert!(listed(&mut world).is_empty());
    assert!(news(&mut world).is_empty());
}

#[test]
fn another_plugin_cannot_answer_by_going_through_the_phone_remote() {
    let mut world = holding();
    hand(&mut world, CLAUDE, &[card("a", 1)]);
    news(&mut world);
    let through = ["@someone/else", PHONE];
    let failed = world.call_from(&through, APPROVALS, "decide", &deny("a")).unwrap_err();
    assert_eq!(failed.code, code::UNSUPPORTED);
    assert!(news(&mut world).is_empty());
    assert_eq!(world.call_from(&through, APPROVALS, "grant", &()).unwrap(), "none");
    assert_eq!(world.call_from(&[PHONE], APPROVALS, "grant", &()).unwrap(), "allow");
}

#[test]
fn an_allow_goes_on_only_after_the_main_program_found_the_tap() {
    let mut world = holding();
    hand(&mut world, CLAUDE, &[card("a", NOW)]);
    news(&mut world);
    let allow = Decide { verdict: Verdict::Allow, ..deny("a") };
    assert_eq!(refused(&mut world, PHONE, &allow), code::NOT_USER);
    assert!(news(&mut world).is_empty());
    world.relay.tap(Some("One"));
    for verdict in [Verdict::Always, Verdict::Answers] {
        assert_eq!(refused(&mut world, PHONE, &Decide { verdict, ..deny("a") }), code::NOT_USER);
    }
    assert_eq!(refused(&mut world, PHONE, &Decide { digest: "old".into(), ..allow.clone() }), code::CHANGED);
    assert_eq!(world.relay.passed(), []);
    let call = world.begin(PHONE, APPROVALS, "decide", &allow);
    assert_eq!(world.relay.passed(), [Shown { id: "a".into(), digest: "digest-a".into() }]);
    assert_eq!(world.news.remove(0).1["phone"], "One");
    answer(&mut world, CLAUDE, "a", None);
    assert!(world.ended(call).is_some_and(|result| result.is_ok()));
}

#[test]
fn a_plugin_that_says_it_is_the_phone_remote_can_neither_allow_nor_refuse() {
    let mut world = holding();
    hand(&mut world, CLAUDE, &[card("a", NOW)]);
    news(&mut world);
    world.relay.tap(Some("One"));
    for verdict in [Verdict::Allow, Verdict::Deny] {
        let said = Decide { verdict, origin: PHONE.into(), phone: "One".into(), ..deny("a") };
        assert_eq!(refused(&mut world, "@someone/else", &said), code::UNSUPPORTED);
    }
    assert!(news(&mut world).is_empty());
    assert_eq!(world.relay.passed(), []);
}
