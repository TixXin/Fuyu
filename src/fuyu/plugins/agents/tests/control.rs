mod common;

use agents::Act;
use common::{CLAUDE, CODEX, NOW, Set, World, session};
use fuyu_contracts_agents::{
    Session, Status,
    agents::Key,
    control::{Can, Mark, No, Outcome, Say, Via},
    jump::{Host, Line, Proc, Wire},
    transcript::{Ask, Missing, Page},
};
use fuyu_system_machine::process::Output;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::json;

const OUTSIDE: &[&str] = &["@someone/else"];

fn key(agent: &str, id: &str) -> Key {
    Key { agent: agent.into(), id: id.into() }
}

fn call<T: DeserializeOwned>(world: &mut World, service: &str, method: &str, request: &impl Serialize) -> T {
    serde_json::from_value(world.call_from(OUTSIDE, service, method, request).unwrap()).unwrap()
}

fn can(world: &mut World, agent: &str, id: &str) -> Can {
    call(world, "agents.control/v1", "can", &key(agent, id))
}

fn send(world: &mut World, agent: &str, id: &str, text: &str) -> Outcome {
    let say = Say { agent: agent.into(), id: id.into(), text: text.into() };
    call(world, "agents.control/v1", "send", &say)
}

fn interrupt(world: &mut World, agent: &str, id: &str) -> Outcome {
    call(world, "agents.control/v1", "interrupt", &key(agent, id))
}

fn running(id: &str, status: Status) -> Session {
    let host = Host { processes: vec![Proc { pid: 9, name: "claude".into(), ..Proc::default() }], ..Host::default() };
    Session { host, ..session("claudeCode", id, status, NOW) }
}

fn closed(agent: &str, id: &str) -> Session {
    Session { ended: true, ..session(agent, id, Status::Done, NOW) }
}

fn refused(no: No) -> Outcome {
    Outcome { via: None, no: Some(no) }
}

fn through(world: &World, wire: Option<Wire>, alive: bool) {
    world.terminals.set_line(Line { wire, alive, needs_extension: false });
}

#[test]
fn words_and_escape_go_through_the_terminal_of_a_running_session() {
    let mut world = World::new();
    world.put(CLAUDE, vec![running("a", Status::Working)]);
    through(&world, Some(Wire::Wezterm), true);
    assert_eq!(can(&mut world, "claudeCode", "a"), Can { send: Some(Via::Wezterm), ..Can::default() });
    assert_eq!(send(&mut world, "claudeCode", "a", "两行\r\n好\r\n").via, Some(Via::Wezterm));
    assert_eq!(world.terminals.typed()[0].text, "两行\n好");
    assert_eq!(interrupt(&mut world, "claudeCode", "a").via, Some(Via::Wezterm));
    assert_eq!(world.terminals.escaped().len(), 1);
    assert!(world.process.runs().is_empty());
}

#[test]
fn a_running_session_without_a_way_in_takes_nothing_and_is_not_resumed_beside_it() {
    let mut world = World::new();
    world.process.set_output("claude", Output::default());
    world.put(CLAUDE, vec![running("a", Status::Done)]);
    through(&world, None, true);
    let told = can(&mut world, "claudeCode", "a");
    assert_eq!((told.send, told.no_send, told.no_interrupt), (None, Some(No::NoChannel), Some(No::Idle)));
    assert_eq!(send(&mut world, "claudeCode", "a", "好"), refused(No::NoChannel));
    assert!(world.terminals.typed().is_empty() && world.process.runs().is_empty());
}

#[test]
fn nothing_is_sent_while_it_asks_from_elsewhere_or_with_words_that_would_act() {
    let mut world = World::new();
    let far = Session { remote: true, ..running("far", Status::Done) };
    world.put(CLAUDE, vec![running("asks", Status::Waiting), far, running("a", Status::Done)]);
    through(&world, Some(Wire::Tmux), true);
    assert_eq!(send(&mut world, "claudeCode", "asks", "1"), refused(No::Busy));
    assert_eq!(send(&mut world, "claudeCode", "far", "好"), refused(No::Remote));
    assert_eq!(send(&mut world, "claudeCode", "gone", "好"), refused(No::Unknown));
    assert_eq!(send(&mut world, "claudeCode", "a", " \n"), refused(No::BadText));
    assert_eq!(send(&mut world, "claudeCode", "a", "\u{1b}[A"), refused(No::BadText));
    assert_eq!(send(&mut world, "claudeCode", "a", &"a".repeat(40_000)), refused(No::TooLong));
    assert_eq!(interrupt(&mut world, "claudeCode", "far"), refused(No::Remote));
    assert!(world.terminals.typed().is_empty() && world.terminals.escaped().is_empty());
}

#[test]
fn a_closed_session_goes_on_in_a_kept_command_line_with_the_words_on_stdin() {
    let mut world = World::new();
    world.process.set_output("claude", Output::default());
    world.process.set_output("codex", Output::default());
    world.put(CLAUDE, vec![closed("claudeCode", "a"), closed("claudeCode", "-x")]);
    world.put(CODEX, vec![closed("codex", "b")]);
    assert_eq!(can(&mut world, "claudeCode", "a").send, Some(Via::CommandLine));
    assert_eq!(send(&mut world, "claudeCode", "a", "--help").via, Some(Via::CommandLine));
    assert_eq!(send(&mut world, "codex", "b", "继续").via, Some(Via::CommandLine));
    assert_eq!(send(&mut world, "claudeCode", "-x", "好"), refused(No::NoChannel));
    let runs: Vec<_> = world
        .process
        .keeps()
        .into_iter()
        .map(|run| (run.program, run.args.join(" "), run.cwd.unwrap_or_default(), run.input.unwrap_or_default()))
        .collect();
    assert_eq!(
        runs,
        [
            ("claude".into(), "--resume a -p".into(), "E:\\work\\a".into(), "--help".into()),
            ("codex".into(), "exec resume -- b -".into(), "E:\\work\\b".into(), "继续".into()),
        ]
    );
    let going = can(&mut world, "claudeCode", "a");
    assert_eq!((going.no_send, going.no_interrupt), (Some(No::Working), None));
    assert_eq!(send(&mut world, "claudeCode", "a", "again"), refused(No::Working));
    world.process.end_kept("resume claudeCode/a", Some(0));
    ends(&mut world, Some(0));
    assert_eq!(can(&mut world, "claudeCode", "a").send, Some(Via::CommandLine));
    assert_eq!(send(&mut world, "claudeCode", "a", "again").via, Some(Via::CommandLine));
    assert_eq!(interrupt(&mut world, "claudeCode", "a").via, Some(Via::CommandLine));
    assert_eq!(interrupt(&mut world, "claudeCode", "a"), refused(No::Idle));
}

#[test]
fn a_resume_still_running_after_a_restart_is_found_and_let_go_when_it_ends() {
    let mut before = World::new();
    before.process.set_output("claude", Output::default());
    before.put(CLAUDE, vec![closed("claudeCode", "a")]);
    assert_eq!(send(&mut before, "claudeCode", "a", "好").via, Some(Via::CommandLine));
    let set = Set { process: before.process.clone(), state: before.state.clone(), ..Set::default() };
    let mut after = World::start(set);
    after.process.end_kept("resume claudeCode/a", Some(0));
    ends(&mut after, Some(0));
    assert!(after.called.iter().any(|call| call == "process/v1 let_go"), "{:?}", after.called);
}

fn ends(world: &mut World, code: Option<i32>) {
    world.emit("process/v1 said", &json!({ "seq": 1, "line": "", "error": false, "ended": { "code": code } }));
}

#[test]
fn a_resume_that_fails_says_so_and_keeps_the_words() {
    let mut world = World::new();
    world.process.set_output("claude", Output::default());
    world.put(CLAUDE, vec![closed("claudeCode", "a")]);
    let key = Key { agent: "claudeCode".into(), id: "a".into() };
    world.show(true);
    world.act(&Act::Open(key));
    world.act_with(&Act::Send, json!("接着改登录页"));
    world.process.end_kept("resume claudeCode/a", Some(1));
    ends(&mut world, Some(1));
    let page = world.page();
    assert!(page.contains("刚才那句没发成") && page.contains("接着改登录页"), "{page}");

    world.act(&Act::Send);
    assert_eq!(world.process.keeps().len(), 2);
    world.act(&Act::Stop);
    assert!(world.process.let_go_of().iter().any(|id| id == "resume claudeCode/a"));
    ends(&mut world, Some(1));
    assert!(!world.page().contains("刚才那句没发成"), "{}", world.page());
}

#[test]
fn without_the_command_line_program_sending_fails() {
    let mut world = World::new();
    world.put(CLAUDE, vec![closed("claudeCode", "a")]);
    assert_eq!(send(&mut world, "claudeCode", "a", "好"), refused(No::Failed));
}

#[test]
fn archiving_and_pinning_show_in_the_list_and_stay_after_a_restart() {
    let mut world = World::new();
    let old = session("claudeCode", "old", Status::Done, NOW - 100 * 3_600_000);
    world.put(CLAUDE, vec![old, session("claudeCode", "new", Status::Done, NOW)]);
    let listed = |world: &mut World| -> Vec<(String, bool, bool, bool)> {
        world.sessions().into_iter().map(|one| (one.id, one.listed, one.archived, one.pinned)).collect()
    };
    let mark = |id: &str, on| Mark { agent: "claudeCode".into(), id: id.into(), on };
    let () = call(&mut world, "agents.control/v1", "archive", &mark("new", true));
    let () = call(&mut world, "agents.control/v1", "pin", &mark("old", true));
    let now = [("new".to_owned(), false, true, false), ("old".to_owned(), true, false, true)];
    assert_eq!(listed(&mut world), now);
    let mut again = World::start(Set { state: world.state.clone(), ..Set::default() });
    again.put(CLAUDE, vec![session("claudeCode", "new", Status::Done, NOW)]);
    again.put(
        "@fuyu/agent-claude",
        vec![
            session("claudeCode", "old", Status::Done, NOW - 100 * 3_600_000),
            session("claudeCode", "new", Status::Done, NOW),
        ],
    );
    assert_eq!(listed(&mut again), now);
    let () = call(&mut again, "agents.control/v1", "archive", &mark("new", false));
    let () = call(&mut again, "agents.control/v1", "pin", &mark("old", false));
    assert_eq!(listed(&mut again), [("new".into(), true, false, false), ("old".into(), false, false, false)]);
}

#[test]
fn the_transcript_is_read_from_the_record_the_session_names() {
    let mut world = World::new();
    let line = json!({"type": "user", "message": {"role": "user", "content": "修一下"}}).to_string() + "\n";
    world.fs.put("C:/u/.claude/projects/p/a.jsonl", line);
    let with = |id: &str, record: &str| Session { record: record.into(), ..closed("claudeCode", id) };
    world.put(
        CLAUDE,
        vec![with("a", "C:/u/.claude/projects/p/a.jsonl"), with("none", ""), with("odd", "C:/u/secrets.txt")],
    );
    let mut page = |id: &str| -> Page {
        call(&mut world, "agents.transcript/v1", "page", &Ask { agent: "claudeCode".into(), id: id.into(), before: 0 })
    };
    let read: Vec<String> = page("a").entries.into_iter().map(|one| one.text).collect();
    assert_eq!(read, ["修一下"]);
    assert_eq!(page("none").missing, Some(Missing::Unreadable));
    assert_eq!(page("odd").missing, Some(Missing::Unreadable));
    assert_eq!(page("gone").missing, Some(Missing::Unknown));
}
