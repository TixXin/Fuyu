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
    for view in [ViewMode::Projects, ViewMode::Minimal, ViewMode::Focused] {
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

fn helper(id: &str, parent: &str, status: Status) -> Session {
    session("claudeCode", id, status.clone(), NOW).with_parent_id(parent.into()).with_ended(status == Status::Done)
}

fn row_ids(world: &mut World) -> Vec<String> {
    let tree = world.tree(Surface::page("main"));
    maps(&tree).iter().filter(|one| one.get("lead").is_some()).filter_map(|one| one["id"].as_str().map(str::to_owned)).collect()
}

#[test]
fn helpers_fold_into_the_session_they_work_for() {
    let mut world = World::new();
    let top = session("claudeCode", "top", Status::Working, NOW);
    let named = helper("a", "top", Status::Working).with_title("读手册".into()).with_detail("Read E:/work/a.md".into());
    let plain = helper("b", "top", Status::Working).with_title("workflow-subagent".into());
    let over = helper("c", "b", Status::Done).with_title("Explore".into()).with_detail("StructuredOutput".into());
    let asks = helper("d", "top", Status::Waiting).with_title("要权限的".into());
    world.put(CLAUDE, vec![top, named, plain, over, asks]);
    world.show(true);
    let page = world.page();
    assert_eq!(row_ids(&mut world), ["claudeCode/d", "claudeCode/top"], "{page}");
    for words in ["2 个子代理在跑", "读手册", "读文件 · a.md", "子代理", "1 等你", "1 进行中"] {
        assert!(page.contains(words), "{words}: {page}");
    }
    for words in ["workflow-subagent", "Explore", "使用工具", " 已完成"] {
        assert!(!page.contains(words), "{words}: {page}");
    }
}

#[test]
fn a_child_the_user_talks_to_keeps_its_own_row() {
    let mut world = World::new();
    let linked = helper("linked", "top", Status::Working).with_link("claude://claude.ai/x".into());
    let asked = helper("asked", "top", Status::Working).with_turn_ms(NOW);
    world.put(CLAUDE, vec![session("claudeCode", "top", Status::Working, NOW), linked, asked]);
    world.show(true);
    assert_eq!(row_ids(&mut world).len(), 3);
}

#[test]
fn a_helper_goes_away_with_its_archived_session() {
    let mut world = World::new();
    world.put(CLAUDE, vec![session("claudeCode", "top", Status::Done, NOW + 1), helper("a", "top", Status::Done), session("claudeCode", "b", Status::Working, NOW)]);
    world.show(true);
    page_act(&mut world, PageAct::ArchiveOne(key("top")));
    assert_eq!(row_ids(&mut world), ["claudeCode/b"]);
    assert!(world.page().contains("已归档「task top」"));
}

#[test]
fn everything_finished_is_archived_at_once_and_comes_back_with_one_undo() {
    let mut world = World::new();
    let made = |id: &str, status: Status| session("claudeCode", id, status, NOW + 1);
    let asks = made("asks", Status::Done).with_your_turn(true);
    let left = made("left", Status::Done).with_your_turn(true).with_updated_ms(NOW - 25 * 3_600_000);
    world.put(CLAUDE, vec![made("a", Status::Done), made("b", Status::Idle), made("kept", Status::Done), made("runs", Status::Working), asks, left]);
    world.show(true);
    world.act_on_row(&Act::Page(PageAct::MenuPin), "claudeCode/kept");
    assert!(world.page().contains("归档已完成的（2）"), "{}", world.page());
    page_act(&mut world, PageAct::ArchiveFinished);
    let page = world.page();
    assert_eq!(row_ids(&mut world), ["claudeCode/kept", "claudeCode/asks", "claudeCode/runs", "claudeCode/left"], "{page}");
    assert!(page.contains("已归档 2 个会话"), "{page}");
    page_act(&mut world, PageAct::Undo);
    assert_eq!(row_ids(&mut world).len(), 6);
}

#[test]
fn a_question_left_for_a_day_no_longer_stands_before_everything() {
    let mut world = World::new();
    let old = session("claudeCode", "old", Status::Done, NOW - 25 * 3_600_000).with_your_turn(true).with_last_reply("用 A 还是 B？".into());
    world.put(CLAUDE, vec![old, session("claudeCode", "runs", Status::Working, NOW)]);
    world.show(true);
    let page = world.page();
    assert_eq!(row_ids(&mut world), ["claudeCode/runs", "claudeCode/old"]);
    assert!(page.contains("用 A 还是 B？") && !page.contains("1 等你"), "{page}");
}

#[test]
fn a_silent_session_is_told_apart_from_one_at_work() {
    let mut world = World::new();
    world.put(CLAUDE, vec![session("claudeCode", "a", Status::Working, NOW).with_stale(true), session("claudeCode", "b", Status::Working, NOW)]);
    world.show(true);
    let page = world.page();
    assert!(page.contains("久未响应") && page.contains("1 进行中"), "{page}");
}

#[test]
fn the_list_starts_at_its_top_each_time_the_page_opens() {
    let mut world = world(&[("a", Status::Working)]);
    let id = |world: &mut World| {
        let tree = world.tree(Surface::page("main"));
        maps(&tree).iter().find(|one| one.get("rows").is_some()).and_then(|one| one["id"].as_str().map(str::to_owned)).expect("list")
    };
    let first = id(&mut world);
    world.show(true);
    assert_eq!(id(&mut world), first);
    world.show(false);
    world.show(true);
    assert_ne!(id(&mut world), first);
}

#[test]
fn a_command_is_told_by_what_it_does() {
    let mut world = World::new();
    let said = [
        ("Bash cd /Users/u/work/Fuyu; (cd src/app; wc -l a.rs)", "运行命令 · wc a.rs)"),
        ("Bash S=/tmp/x; git status --short | head", "运行命令 · git status"),
        ("Bash FOO=1 node a.mjs && echo", "运行命令 · node a.mjs"),
        ("Bash python3 - <<'E'; import re", "运行命令 · python3"),
        ("Bash grep -n \"a b\\|c\" -A3 src/app/start.rs", "运行命令 · grep start.rs"),
        ("Bash node scripts/mq/mq.mjs bring", "运行命令 · node mq.mjs bring"),
        ("Bash Look at the other views, then go back", "运行命令 · Look at the other views, then go back"),
        ("Bash 看提交记录", "运行命令 · 看提交记录"),
    ];
    let rows = said.iter().enumerate().map(|(at, (detail, _))| session("claudeCode", &format!("s{at}"), Status::Working, NOW).with_detail((*detail).into()));
    let only = session("claudeCode", "only", Status::Working, NOW).with_detail("Bash cd /Users/u/a/very/long…".into());
    world.put(CLAUDE, rows.chain([only]).collect());
    world.show(true);
    let page = world.page();
    for (_, words) in said {
        assert!(page.contains(&format!("{words}\"")), "{words}: {page}");
    }
    assert!(!page.contains("/Users/u"), "{page}");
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
fn the_finished_follow_each_other_by_time_whether_seen_or_not() {
    let mut world = world(&[("new", Status::Done), ("middle", Status::Done), ("old", Status::Done)]);
    world.act_on_row(&Act::Page(PageAct::MenuSeen), "claudeCode/new");
    assert_eq!(row_ids(&mut world), ["claudeCode/new", "claudeCode/middle", "claudeCode/old"]);
}

#[test]
fn finished_helpers_are_told_in_one_line_and_running_ones_each_on_theirs() {
    let mut world = World::new();
    let top = session("claudeCode", "top", Status::Working, NOW);
    let over = |id: &str, title: &str| helper(id, "top", Status::Done).with_title(title.into()).with_detail("Bash 查一下".into());
    world.put(CLAUDE, vec![top, over("a", "核对数据"), over("b", "核对文件"), over("c", "核对文件"), helper("d", "top", Status::Working).with_title("复核".into())]);
    world.show(true);
    let page = world.page();
    assert!(page.contains("3 个已做完  核对数据、核对文件\"") && page.contains("复核"), "{page}");
    assert!(!page.contains("查一下") && !page.contains("circle-off"), "{page}");
}

#[test]
fn the_finished_tell_their_pace_and_context_like_the_running_ones() {
    let mut world = World::new();
    let made = |id: &str, status: Status| session("claudeCode", id, status, NOW).with_speed(21).with_context_used(10).with_context_window(100);
    world.show(true);
    for status in [Status::Working, Status::Done] {
        world.put(CLAUDE, vec![made("asks", status.clone()).with_facts(vec!["Opus 5.6 · high".into()]).with_last_reply("都修好了".into())]);
        let page = world.page();
        assert!(page.contains("21 tok/s") && page.contains("10%") && page.contains("\"zap\"") && page.contains("Opus 5.6 · high"), "{page}");
        assert_eq!(page.contains("都修好了"), status == Status::Done, "{page}");
    }
    page_act(&mut world, PageAct::SetView(ViewMode::Minimal));
    assert!(!world.page().contains("tok/s"));
}

#[test]
fn one_project_needs_no_view_by_project_and_the_compact_view_has_no_cards() {
    let mut world = World::new();
    let made = |id: &str, folder: &str| session("claudeCode", id, Status::Working, NOW).with_folder(folder.into());
    world.put(CLAUDE, vec![made("a", "E:/work/app"), made("b", "E:/work/app")]);
    world.show(true);
    assert!(!world.page().contains("按项目"));
    page_act(&mut world, PageAct::SetView(ViewMode::Minimal));
    let tree = world.tree(Surface::page("main"));
    assert!(maps(&tree).iter().filter(|one| one.get("lead").is_some()).all(|one| one.get("card").is_none()), "{tree}");
    world.put(CLAUDE, vec![made("a", "E:/work/app"), made("b", "E:/work/other")]);
    assert!(world.page().contains("按项目"));
}

#[test]
fn conversations_called_the_same_are_told_apart_by_their_folder() {
    let mut world = World::new();
    let made = |id: &str, folder: &str, title: &str| session("claudeCode", id, Status::Working, NOW).with_folder(folder.into()).with_title(title.into());
    world.put(CLAUDE, vec![made("a", "E:/work/one", "修登录"), made("b", "E:/work/two", "修登录"), made("c", "E:/work/two", "改图标")]);
    world.show(true);
    let page = world.page();
    assert!(page.contains("one · 修登录") && page.contains("two · 修登录") && !page.contains("two · 改图标"), "{page}");
    world.put(CLAUDE, vec![made("a", "E:/work/one", "修登录"), made("b", "E:/work/one", "修登录")]);
    assert!(!world.page().contains("one · 修登录"));
}

#[test]
fn a_finished_child_comes_after_all_that_still_run() {
    let mut world = World::new();
    let made = |id: &str, status: Status, parent: &str, ago: u64| session("claudeCode", id, status, NOW + 100 - ago).with_parent_id(parent.into()).with_turn_ms(NOW);
    world.put(CLAUDE, vec![
        made("lead", Status::Working, "", 1),
        made("finished", Status::Done, "lead", 2),
        made("helps", Status::Working, "lead", 30),
        made("other", Status::Working, "", 20),
    ]);
    world.show(true);
    let page = world.page();
    assert!(order(&page, "task lead", "task helps") && order(&page, "task helps", "task other") && order(&page, "task other", "task finished"), "{page}");
}
