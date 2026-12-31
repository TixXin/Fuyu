mod common;

use agents::Act;
use agents::page::PageAct;
use agents::page::arrange::{GroupBy, ViewMode};
use common::{CLAUDE, NOW, World, session};
use fuyu_contracts_agents::{Session, Status, agents::Key};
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
fn tabs_search_and_hiding_the_finished_narrow_the_list() {
    let mut world = world(&[("asks", Status::Waiting), ("runs", Status::Working), ("done", Status::Done)]);
    world.act_with(&Act::Page(PageAct::Filter), json!("run"));
    let page = world.page();
    assert!(page.contains("task runs") && !page.contains("task asks"), "{page}");
    page_act(&mut world, PageAct::ShowAllFilter);
    world.act_with(&Act::Page(PageAct::Search), json!("asks"));
    let page = world.page();
    assert!(page.contains("task asks") && !page.contains("task runs"), "{page}");
    world.act_with(&Act::Page(PageAct::Search), json!(""));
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
    page_act(&mut world, PageAct::SetGroup(GroupBy::Status));
    assert!(world.page().contains("运行中"));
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
    assert!(world.page().contains("轮到你"));
    world.act_with(&Act::Page(PageAct::Filter), json!("need"));
    let page = world.page();
    assert!(page.contains("task a") && !page.contains("task b"), "{page}");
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
