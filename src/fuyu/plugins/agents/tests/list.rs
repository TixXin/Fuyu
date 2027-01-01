mod common;

use agents::Act;
use agents::page::PageAct;
use agents::page::arrange::ViewMode;
use common::{CLAUDE, NOW, World, maps, session};
use fuyu_contracts_agents::{Session, Status, agents::Key};
use fuyu_plugin::api::Surface;
use serde_json::json;

fn key(id: &str) -> Key {
    Key::new("claudeCode".into(), id.into())
}

fn world(sessions: &[(&str, Status)]) -> World {
    let mut world = World::new();
    let made: Vec<Session> = sessions
        .iter()
        .enumerate()
        .map(|(at, (id, status))| session("claudeCode", id, status.clone(), NOW + 100 - at as u64))
        .collect();
    world.put(CLAUDE, made);
    world.show(true);
    world
}

fn order(page: &str, first: &str, second: &str) -> bool {
    page.find(first).unwrap_or(usize::MAX) < page.find(second).expect("second")
}

fn page_act(world: &mut World, act: PageAct) {
    world.act(&Act::Page(act));
}

#[test]
fn what_waits_comes_first_and_a_pinned_one_before_it() {
    let mut world = world(&[("done", Status::Done), ("asks", Status::Waiting)]);
    assert!(order(&world.page(), "task asks", "task done"));
    world.act_on_row(&Act::Page(PageAct::MenuPin), "claudeCode/done");
    let page = world.page();
    assert!(order(&page, "task done", "task asks") && page.contains("置顶"), "{page}");
}

#[test]
fn hiding_the_finished_narrows_the_list() {
    let mut world = world(&[("asks", Status::Waiting), ("runs", Status::Working), ("done", Status::Done)]);
    world.act_on_row(&Act::Page(PageAct::MenuSeen), "claudeCode/done");
    world.act_with(&Act::Page(PageAct::ToggleHideFinished), json!(true));
    let page = world.page();
    assert!(page.contains("task runs") && !page.contains("task done"), "{page}");
}

#[test]
fn every_view_shows_the_sessions_and_is_remembered() {
    let mut world = world(&[("a", Status::Working), ("b", Status::Done)]);
    for view in [ViewMode::Split, ViewMode::Bento, ViewMode::Projects, ViewMode::Minimal, ViewMode::Focused] {
        page_act(&mut world, PageAct::SetView(view));
        let page = world.page();
        assert!(page.contains("task a") && page.contains("task b"), "{view:?} {page}");
        assert_eq!(world.plugin().page.view, view);
    }
    let tree = world.tree(Surface::page("main"));
    assert!(maps(&tree).iter().filter(|one| one.get("rows").is_some()).all(|one| one.get("groups").and_then(|groups| groups.as_array()).is_none_or(Vec::is_empty)), "{tree}");
}

#[test]
fn a_press_on_a_row_jumps_and_the_button_reads() {
    let mut world = world(&[("a", Status::Done)]);
    world.act(&Act::Jump(key("a")));
    assert_eq!(world.terminals.jumped().len(), 1);
    assert!(world.page().contains("排列与视图"));
    world.act_on_row(&Act::Page(PageAct::MenuRead), "claudeCode/a");
    let page = world.page();
    assert!(page.contains("返回") && !page.contains("排列与视图"), "{page}");
}

#[test]
fn archiving_can_be_taken_back_and_undone_ones_are_found_again() {
    let mut world = world(&[("a", Status::Done), ("b", Status::Done)]);
    page_act(&mut world, PageAct::ArchiveOne(key("a")));
    let page = world.page();
    assert!(page.contains("已归档「task a」") && page.contains("已归档 1"), "{page}");
    page_act(&mut world, PageAct::Undo);
    let page = world.page();
    assert!(page.contains("task a") && !page.contains("已归档 1"), "{page}");
    page_act(&mut world, PageAct::ArchiveOne(key("a")));
    world.act(&Act::Archived(true));
    let page = world.page();
    assert!(page.contains("task a") && !page.contains("task b"), "{page}");
    world.act(&Act::Restore(key("a")));
    world.act(&Act::Archived(false));
    assert!(world.page().contains("task a"));
}

#[test]
fn a_hidden_folder_stays_hidden_until_it_is_brought_back() {
    let mut world = world(&[("a", Status::Done), ("b", Status::Done)]);
    world.act_on_row(&Act::Page(PageAct::MenuHideFolder), "claudeCode/a");
    let page = world.page();
    assert!(page.contains("已隐藏「a」的会话") && !page.contains("task a"), "{page}");
    let listed: Vec<String> = world.sessions().into_iter().filter(|one| one.listed).map(|one| one.id).collect();
    assert_eq!(listed, ["b"]);
    page_act(&mut world, PageAct::ClearMutedFolders);
    assert!(world.page().contains("task a"));
}

#[test]
fn the_command_goes_round_what_waits_and_says_when_nothing_does() {
    let mut idle = world(&[("a", Status::Done)]);
    idle.command("next-waiting");
    assert!(idle.terminals.jumped().is_empty());
    let mut waiting = world(&[("late", Status::Waiting), ("early", Status::Failed), ("runs", Status::Working)]);
    for _ in 0..3 {
        waiting.command("next-waiting");
    }
    let went: Vec<String> = waiting.terminals.jumped().into_iter().map(|goto| goto.session).collect();
    assert_eq!(went.len(), 3);
    assert_eq!(went[0], went[2]);
    assert_ne!(went[0], went[1]);
}

#[test]
fn a_child_follows_its_parent_and_takes_no_place_of_its_own() {
    let mut world = World::new();
    let made = |id: &str, parent: &str, ago: u64| session("claudeCode", id, Status::Working, NOW + 100 - ago).with_parent_id(parent.into());
    world.put(CLAUDE, vec![made("orphan", "gone", 0), made("kid", "root", 1), made("other", "", 2), made("root", "", 3)]);
    world.show(true);
    assert_eq!(world.ids(), ["orphan", "other", "root", "kid"]);
    assert!(world.sessions().iter().all(|one| one.listed));
    assert!(order(&world.page(), "task root", "task kid"));
}

#[test]
fn a_reply_that_hands_the_turn_back_needs_the_user() {
    let mut world = World::new();
    let back = session("claudeCode", "a", Status::Done, NOW + 2).with_your_turn(true);
    world.put(CLAUDE, vec![back, session("claudeCode", "b", Status::Done, NOW + 1)]);
    world.show(true);
    let page = world.page();
    assert!(page.contains("等你回复") && page.contains("1 等你"), "{page}");
    world.command("next-waiting");
    assert_eq!(world.terminals.jumped().len(), 1);
}

#[test]
fn the_session_in_the_front_window_counts_as_seen() {
    let mut world = World::new();
    world.put(CLAUDE, vec![session("claudeCode", "a", Status::Waiting, NOW + 1)]);
    assert!(world.sessions()[0].unseen);
    world.terminals.set_front(vec!["a".into()]);
    world.emit("windows/v1 front", &json!({ "id": 7, "title": "claude" }));
    assert!(!world.sessions()[0].unseen);
}

#[test]
fn a_row_says_in_words_what_runs_and_the_answer_once_it_is_done() {
    let mut world = World::new();
    let runs = session("claudeCode", "runs", Status::Working, NOW).with_detail("Bash 看提交记录".into());
    let reads = session("claudeCode", "reads", Status::Working, NOW).with_detail("Read E:/work/app/lib.rs".into());
    let done = session("claudeCode", "done", Status::Done, NOW).with_detail("Bash ls".into()).with_last_reply("都修好了".into());
    world.put(CLAUDE, vec![runs, reads, done]);
    world.show(true);
    let page = world.page();
    assert!(page.contains("运行命令 · 看提交记录") && page.contains("读文件 · lib.rs"), "{page}");
    assert!(page.contains("都修好了") && !page.contains("Bash"), "{page}");
}

#[test]
fn no_row_shows_the_inner_name_of_a_tool() {
    let mut world = World::new();
    let said = [
        ("request_access", "使用工具"),
        ("ListAgents", "使用工具"),
        ("ToolSearch select:SendMessage", "使用工具"),
        ("list_apps Fuyu", "Fuyu"),
        ("SendMessage 编好了", "发消息 · 编好了"),
        ("Claude needs your permission to use AskUserQuestion", "提问"),
        ("做完了吗", "做完了吗"),
    ];
    let rows = said.iter().enumerate().map(|(at, (detail, _))| session("claudeCode", &format!("s{at}"), Status::Working, NOW).with_detail((*detail).into()));
    let over = session("claudeCode", "over", Status::Done, NOW).with_detail("Bash 看编译日志".into());
    let typed = session("claudeCode", "typed", Status::Working, NOW).with_detail("fix_it".into()).with_last_prompt("fix_it please".into());
    world.put(CLAUDE, rows.chain([over, typed]).collect());
    world.show(true);
    let page = world.page();
    for (_, words) in said {
        assert!(page.contains(words), "{words}: {page}");
    }
    for name in ["request_access", "ListAgents", "ToolSearch", "list_apps", "SendMessage", "AskUserQuestion", "Bash"] {
        assert!(!page.contains(name), "{name}: {page}");
    }
    assert!(page.contains("运行命令 · 看编译日志") && page.contains("fix_it"), "{page}");
}

#[test]
fn a_helper_without_a_name_of_its_own_is_called_what_it_is() {
    let mut world = World::new();
    let child = |id: &str, title: &str| session("claudeCode", id, Status::Working, NOW).with_title(title.into()).with_parent_id("top".into());
    let top = session("claudeCode", "top", Status::Working, NOW).with_title("fork".into());
    world.put(CLAUDE, vec![top, child("a", "workflow-subagent"), child("b", "code-reviewer")]);
    world.show(true);
    let page = world.page();
    assert!(page.contains("子代理") && page.contains("code-reviewer") && page.contains("fork"), "{page}");
    assert!(!page.contains("workflow-subagent"), "{page}");
}

#[test]
fn what_needs_the_user_and_what_runs_are_cards_and_the_finished_take_one_line() {
    let mut world = World::new();
    let made = |id: &str, status: Status| session("claudeCode", id, status, NOW).with_folder("E:/work/app".into()).with_unseen(false);
    let asks = made("asks", Status::Done).with_your_turn(true).with_last_reply("用 A 还是 B？".into());
    let runs = made("runs", Status::Working)
        .with_facts(vec!["Opus 5.6 · high".into()])
        .with_context_used(267_400)
        .with_context_window(1_000_000)
        .with_speed(21);
    let done = made("done", Status::Done).with_last_reply("都修好了".into());
    world.put(CLAUDE, vec![done, runs, asks]);
    world.show(true);
    world.act_on_row(&Act::Page(PageAct::MenuSeen), "claudeCode/done");
    let page = world.page();
    let tree = world.tree(Surface::page("main"));
    let row = |id: &str| {
        let id = format!("claudeCode/{id}");
        maps(&tree).into_iter().find(|one| one["id"] == id.as_str() && one.get("lead").is_some()).expect("row").clone()
    };
    assert!(order(&page, "task asks", "task runs") && order(&page, "task runs", "task done"), "{page}");
    let words = |id: &str| serde_json::to_string(&row(id)).unwrap();
    assert!(row("asks")["card"] == "warn" && words("asks").contains("等你回复"), "{page}");
    assert!(row("runs")["card"] == "accent" && row("done")["card"] == "dim" && words("done").contains("都修好了"), "{page}");
    assert!(page.contains("Opus 5.6 · high") && page.contains("27%") && page.contains("21 tok/s") && !page.contains("267K"), "{page}");
    assert!(page.contains("assets/agents/claudeCode.png") && !page.contains("\"app\""), "{page}");
    assert!(!page.contains("3 个会话") && page.contains("1 等你") && page.contains("1 已完成"), "{page}");
}

#[test]
fn a_child_that_still_runs_does_not_wait_below_its_finished_parent() {
    let mut world = World::new();
    let made = |id: &str, parent: &str, status: Status| session("claudeCode", id, status, NOW).with_parent_id(parent.into()).with_unseen(false);
    world.put(CLAUDE, vec![made("root", "", Status::Done), made("kid", "root", Status::Working), made("other", "", Status::Done), made("rest", "root", Status::Done)]);
    world.show(true);
    let page = world.page();
    assert!(order(&page, "task kid", "task root") && order(&page, "task root", "task rest"), "{page}");
}
