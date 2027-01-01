mod common;

use agents::Act;
use common::{CLAUDE, NOW, World, session};
use fuyu_contracts_agents::{
    Session, Status,
    agents::Key,
    jump::{Host, Line, Proc, Wire},
};
use serde_json::json;

const RECORD: &str = "C:/u/.claude/projects/p/a.jsonl";

fn key() -> Key {
    Key::new("claudeCode".into(), "a".into())
}

fn said(who: &str, text: &str) -> String {
    let content = match who {
        "user" => json!(text),
        _ => json!([{ "type": "text", "text": text }]),
    };
    json!({"type": who, "message": {"role": who, "content": content}}).to_string() + "\n"
}

fn running(status: Status, at: u64) -> Session {
    let host = Host::new().with_processes(vec![Proc::new().with_pid(9).with_name("claude".into())]);
    session("claudeCode", "a", status, at).with_host(host).with_record(RECORD.into())
}

fn world(status: Status, wire: Option<Wire>) -> World {
    let mut world = World::new();
    world.fs.put(RECORD, said("user", "修一下登录") + &said("assistant", "改好了"));
    world.put(CLAUDE, vec![running(status, NOW + 1)]);
    world.terminals.set_line(Line::new().with_wire(wire).with_alive(true).with_needs_extension(false));
    world.show(true);
    world
}

fn has(page: &str, words: &[&str]) {
    for word in words {
        assert!(page.contains(word), "no {word} in {page}");
    }
}

fn lacks(page: &str, words: &[&str]) {
    for word in words {
        assert!(!page.contains(word), "{word} in {page}");
    }
}

#[test]
fn the_list_leads_to_what_was_said_and_back() {
    let mut world = world(Status::Done, Some(Wire::Wezterm));
    has(&world.page(), &["task a", "Claude Code", "\"bold\":true"]);
    world.act(&Act::Open(key()));
    has(&world.page(), &["修一下登录", "改好了", "发给它一句话", "发送"]);
    lacks(&world.page(), &["打断"]);
    world.act(&Act::Close);
    let list = world.page();
    has(&list, &["task a"]);
    lacks(&list, &["改好了", "\"bold\":true"]);
}

#[test]
fn a_message_leaves_only_when_the_user_sends_it() {
    let mut world = world(Status::Done, Some(Wire::Wezterm));
    world.act(&Act::Open(key()));
    world.act_with(&Act::Draft, json!("再跑一次测试"));
    world.put(CLAUDE, vec![running(Status::Done, NOW + 2)]);
    assert!(world.terminals.typed().is_empty());
    world.act(&Act::Send);
    world.act(&Act::Send);
    let typed: Vec<String> = world.terminals.typed().into_iter().map(|words| words.text).collect();
    assert_eq!(typed, ["再跑一次测试"]);
    has(&world.page(), &["已发出"]);
    world.act_with(&Act::Send, json!("好"));
    assert_eq!(world.terminals.typed()[1].text, "好");
}

#[test]
fn a_working_session_can_be_interrupted() {
    let mut world = world(Status::Working, Some(Wire::Wezterm));
    world.act(&Act::Open(key()));
    has(&world.page(), &["打断"]);
    world.act(&Act::Stop);
    assert_eq!(world.terminals.escaped().len(), 1);
    has(&world.page(), &["已按 Esc"]);
}

#[test]
fn without_a_way_in_there_is_a_reason_and_no_button() {
    let mut world = world(Status::Working, None);
    world.act(&Act::Open(key()));
    let page = world.page();
    has(&page, &["这个终端发不进去"]);
    lacks(&page, &["发给它一句话", "\"发送\"", "\"打断\""]);
}

#[test]
fn an_open_session_follows_the_record_while_the_page_is_on_screen() {
    let mut world = world(Status::Working, Some(Wire::Wezterm));
    world.act(&Act::Open(key()));
    world.show(false);
    let record = said("user", "修一下登录") + &said("assistant", "改好了") + &said("assistant", "测试也过了");
    world.fs.put(RECORD, record);
    world.put(CLAUDE, vec![running(Status::Done, NOW + 5)]);
    lacks(&world.page(), &["测试也过了"]);
    world.show(true);
    let page = world.page();
    has(&page, &["测试也过了"]);
    lacks(&page, &["打断"]);
}

#[test]
fn a_long_record_is_shown_in_pieces_that_fit() {
    let mut world = world(Status::Done, Some(Wire::Wezterm));
    let record: String = (0..30).map(|n| said("assistant", &format!("第{n}段 {}", "长".repeat(4_000)))).collect();
    world.fs.put(RECORD, record);
    world.act(&Act::Open(key()));
    let newest = world.page();
    has(&newest, &["第29段", "更早的"]);
    lacks(&newest, &["第0段", "回到最新"]);
    world.act(&Act::Older(1 + 15 * (said("assistant", &format!("第10段 {}", "长".repeat(4_000))).len() as u64)));
    let older = world.page();
    has(&older, &["第14段", "回到最新"]);
    lacks(&older, &["第29段"]);
}

#[test]
fn an_answer_of_thousands_of_lines_is_shown_whole() {
    let mut world = world(Status::Done, Some(Wire::Wezterm));
    let lines: String = (0..3_000).map(|n| format!("第{n}行 已处理\n")).collect();
    world.fs.put(RECORD, said("user", "逐行列出来") + &said("assistant", &lines));
    world.act(&Act::Open(key()));
    let page = world.page();
    assert!((0..3_000).all(|n| page.contains(&format!("第{n}行 "))), "a line is missing");
    lacks(&page, &["太长"]);
    world.fs.put(RECORD, said("assistant", &"很长的一行\n".repeat(10_000)));
    world.put(CLAUDE, vec![running(Status::Done, NOW + 9)]);
    has(&world.page(), &["太长"]);
}
