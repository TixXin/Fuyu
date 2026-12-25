mod world;

use fuyu_contracts_ai::ai::{Piece, Status};
use fuyu_contracts_ai::ask::Open as AskOpen;
use fuyu_contracts_ai::codes;
use fuyu_contracts_island::Hold;
use fuyu_contracts_plugins::commands::{CommandsV1, Plugin as InstalledPlugin};
use fuyu_contracts_search::search::Open as SearchOpen;
use fuyu_plugin::api::{Edit, Frame, Inbound, raw};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{BYTE_LIMIT, Columns, Node, check};
use fuyu_plugin::{Failure, Plugin};
use fuyu_system_input::clipboard::Content;
use fuyu_system_input::selection::Selection;
use text_actions::actions::{MAX_QUESTION_CHARS, MAX_SENT_TEXT, MAX_STORED_TEXT, MAX_TRANSLATE_TEXT};
use text_actions::page::{ACTIONS_LIST, QUESTION_INPUT};
use text_actions::{CaptureIssue, PAGE, RunState, TextActions};
use world::{World, bound, page, shows};

#[test]
fn texts_match_and_initial_empty_state_renders_in_zh_and_en() {
    assert_texts(TextActions::TEXT);

    let world = World::ready_ai();
    let mut zh = world.fake().start();
    assert!(shows(&mut zh, "还没有选中的文字"));
    assert!(shows(&mut zh, "Alt+Shift+S"));

    let mut en = world.fake().locale("en").start();
    assert!(shows(&mut en, "No selected text yet"));
    assert!(shows(&mut en, "then press Alt+Shift+S or Ctrl+Alt+D"));

    let mut mac = world.fake().system("macos").start();
    assert!(shows(&mut mac, "再按 ⌥⇧S 或 ⌃⌥D"));
}

#[test]
fn the_empty_page_names_the_keys_the_user_set() {
    let world = World::ready_ai();
    let mut fake = world.fake().start();
    fake.show(&page());
    for (open, explain, said) in [
        (Some("Ctrl+Alt+Q"), Some("F6"), "再按 Ctrl+Alt+Q 或 F6"),
        (None, Some("F6"), "选中一段文字，再按 F6"),
        (Some("Ctrl+Alt+Q"), None, "选中一段文字，再按 Ctrl+Alt+Q"),
        (None, None, "快捷键都清空了"),
    ] {
        world.commands.set_commands(bound(open, explain));
        fake.emit(CommandsV1::changed(), &());
        assert!(shows(&mut fake, said), "{said}");
    }
}

#[test]
fn capture_outcomes_show_distinct_states_and_busy_keeps_current_selection() {
    let world = World::ready_ai();
    let mut fake = world.fake().start();

    fake.command_with("open", &Selection::Nothing);
    assert_eq!(fake.plugin().issue, CaptureIssue::Nothing);
    assert!(shows(&mut fake, "没取到选中的文字"));

    fake.command_with("open", &Selection::Elevated);
    assert_eq!(fake.plugin().issue, CaptureIssue::Elevated);
    assert!(shows(&mut fake, "读不到选中的文字"));
    assert!(shows(&mut fake, "管理员身份"));

    fake.command_with("open", &Selection::Unsaved);
    assert_eq!(fake.plugin().issue, CaptureIssue::Unsaved);
    assert!(shows(&mut fake, "没有取选中的文字"));
    assert!(shows(&mut fake, "剪贴板"));

    fake.command_with("open", &Selection::text("   \n\t "));
    assert_eq!(fake.plugin().issue, CaptureIssue::Nothing);

    fake.command_with("open", &Selection::text("keep this text"));
    assert_eq!(fake.plugin().selection, "keep this text");

    fake.command_with("open", &Selection::Busy);
    assert_eq!(fake.plugin().selection, "keep this text");
}

#[test]
fn action_bar_tracks_ai_readiness_and_plugin_availability() {
    let world = World::default();
    let mut fake = world.fake().start();
    fake.command_with("open", &Selection::text("RAG is retrieval-augmented generation"));

    let ids: Vec<String> = fake.rows(&page(), ACTIONS_LIST, 0, 20).into_iter().map(|row| row.id).collect();
    assert_eq!(ids, ["translate", "todo", "search"]);
    assert!(shows(&mut fake, "去 AI 服务设置"));
    fake.click(&page(), "去 AI 服务设置");
    assert_eq!(world.island.settings_asked(), ["@fuyu/ai-services"]);

    world.ai.set_status(Status { engine: "deepseek".into(), ready: true, local: false, ..Status::default() });
    fake.emit(fuyu_contracts_ai::ai::AiV1::changed(), &());
    let ids: Vec<String> = fake.rows(&page(), ACTIONS_LIST, 0, 20).into_iter().map(|row| row.id).collect();
    assert_eq!(ids, ["translate", "explain", "summarize", "rewrite", "todo", "search"]);
    assert!(!shows(&mut fake, "去 AI 服务设置"));

    world.commands.set_plugins(vec![
        InstalledPlugin { id: "@fuyu/text-actions".into(), title: "划词动作".into(), on: true },
        InstalledPlugin { id: "@fuyu/todos".into(), title: "待办".into(), on: false },
        InstalledPlugin { id: "@fuyu/search".into(), title: "搜索".into(), on: true },
    ]);
    fake.emit(fuyu_contracts_plugins::commands::CommandsV1::changed(), &());
    let ids: Vec<String> = fake.rows(&page(), ACTIONS_LIST, 0, 20).into_iter().map(|row| row.id).collect();
    assert_eq!(ids, ["translate", "explain", "summarize", "rewrite", "search"]);
}

#[test]
fn translate_action_returns_plain_text_without_source_badge_and_rejects_too_long() {
    let world = World::ready_ai();
    world.translator.answer(&["检索增强生成"]);
    let mut fake = world.fake().start();
    fake.command_with("open", &Selection::text("Retrieval-augmented generation"));
    fake.tap(&page(), "translate");

    assert_eq!(world.translator.translated().len(), 1);
    assert_eq!(world.translator.translated()[0].text, "Retrieval-augmented generation");
    assert!(shows(&mut fake, "检索增强生成"));
    assert!(!shows(&mut fake, "本地"));
    assert!(!shows(&mut fake, "云端"));

    let tree = fake.render(&page());
    let json = serde_json::to_string(&tree).expect("json");
    assert!(!json.contains("\"markdown\""), "translation should render as plain text");

    fake.command_with("open", &Selection::text("长".repeat(MAX_TRANSLATE_TEXT + 5)));
    fake.tap(&page(), "translate");
    assert!(shows(&mut fake, "单次最多翻译 5000 个字符"));
    assert_eq!(world.translator.translated().len(), 1);
}

#[test]
fn ai_actions_stream_markdown_with_source_badge_and_cut_notice() {
    let world = World::ready_ai();
    world.ai.answer(&["**RAG** ", "是检索增强生成。"]);
    world.ai.answer(&["- 第一点\n", "- 第二点"]);
    world.ai.answer(&["更清楚的表达"]);
    let mut fake = world.fake().start();
    fake.command_with("open", &Selection::text("RAG"));

    fake.tap(&page(), "explain");
    assert!(shows(&mut fake, "**RAG** 是检索增强生成。"));
    assert!(shows(&mut fake, "云端"));
    let asked = world.ai.asked();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].system.as_deref().unwrap_or_default().contains("解释"));

    fake.tap(&page(), "summarize");
    assert!(shows(&mut fake, "- 第一点\n- 第二点"));

    let long = "长".repeat(MAX_SENT_TEXT + 25);
    fake.command_with("open", &Selection::text(long));
    fake.tap(&page(), "rewrite");
    assert!(shows(&mut fake, "更清楚的表达"));
    assert!(shows(&mut fake, "只处理了前 12000 字"));
    assert_eq!(world.ai.asked().last().expect("ask").messages[0].text.chars().count(), MAX_SENT_TEXT);
}

#[test]
fn explain_command_runs_explain_immediately_and_default_action_setting_works() {
    let world = World::ready_ai();
    world.ai.answer(&["直接解释的结果"]);
    let mut fake = world.fake().start();
    fake.command_with("explain", &Selection::text("ownership"));
    assert!(shows(&mut fake, "直接解释的结果"));
    assert_eq!(world.ai.asked().len(), 1);

    world.translator.answer(&["所有权"]);
    let mut auto = world.fake().setting("defaultAction", "translate").start();
    auto.command_with("open", &Selection::text("ownership"));
    assert!(shows(&mut auto, "所有权"));
    assert_eq!(world.translator.translated().len(), 1);
}

#[test]
fn custom_question_submits_clears_input_and_preserves_overlong_draft() {
    let world = World::ready_ai();
    world.ai.answer(&["用于保证内存安全。"]);
    let mut fake = world.fake().start();
    fake.command_with("open", &Selection::text("Rust borrow checker"));

    let too_long = "问".repeat(MAX_QUESTION_CHARS + 1);
    fake.submit(&page(), QUESTION_INPUT, &too_long);
    assert_eq!(fake.plugin().question_draft, too_long);
    assert!(shows(&mut fake, "问题最多 500 字"));
    assert!(world.ai.asked().is_empty());

    fake.submit(&page(), QUESTION_INPUT, "它是干什么用的？");
    assert!(fake.plugin().question_draft.is_empty());
    assert!(fake.take_edits().iter().any(|(_, key, edit)| key == QUESTION_INPUT && *edit == Edit::Clear));
    assert!(shows(&mut fake, "用于保证内存安全。"));
    assert_eq!(world.ai.asked().len(), 1);
    assert!(world.ai.asked()[0].messages[0].text.contains("它是干什么用的？"));
}

#[test]
fn partial_stream_failure_keeps_arrived_text_and_allows_retry() {
    let world = World::ready_ai();
    world.ai.fail(&["前半段内容"], Failure::new(codes::ASK_CUT_OFF, "cut off"));
    world.ai.answer(&["完整回答"]);
    let mut fake = world.fake().start();
    fake.command_with("open", &Selection::text("test"));
    fake.tap(&page(), "explain");

    assert!(shows(&mut fake, "前半段内容"));
    assert!(shows(&mut fake, "回答未完成就中断了"));
    assert_eq!(fake.plugin().result.as_ref().expect("result").state, RunState::Failed);

    fake.click(&page(), "重试");
    assert!(shows(&mut fake, "完整回答"));
    assert_eq!(fake.plugin().result.as_ref().expect("result").state, RunState::Done);
}

#[test]
fn not_configured_error_offers_settings_button() {
    let world = World::default();
    let mut fake = world.fake().start();
    fake.command_with("explain", &Selection::text("hello"));

    assert!(shows(&mut fake, "还没配置模型"));
    fake.click(&page(), "去 AI 服务设置");
    assert_eq!(world.island.settings_asked(), ["@fuyu/ai-services"]);
}

#[test]
fn in_flight_request_holds_island_streams_pieces_and_cancels_when_unwanted() {
    let world = World::default();
    let mut fake = world.fake_without_ai().start();

    let status_call = fake.calls().iter().find(|call| call.service == "ai/v1" && call.method == "status").expect("status").id;
    fake.reply(status_call, &Status { engine: "local".into(), ready: true, local: true, ..Status::default() });

    fake.command_with("open", &Selection::text("streaming test"));
    if let Some(id) = fake.calls().iter().find(|call| call.service == "ai/v1" && call.method == "status").map(|call| call.id) {
        fake.reply(id, &Status { engine: "local".into(), ready: true, local: true, ..Status::default() });
    }

    fake.tap(&page(), "explain");
    let ask_id = fake.calls().iter().find(|call| call.service == "ai/v1" && call.method == "ask").expect("ask").id;
    assert_eq!(world.island.held().last(), Some(&Hold { page: PAGE.into(), held: true }));
    assert!(shows(&mut fake, "正在处理…"));
    assert!(shows(&mut fake, "停止"));

    fake.send(Inbound::Part { id: ask_id, body: raw(&Piece::From { engine: "local".into(), local: true }).expect("raw") });
    fake.send(Inbound::Part { id: ask_id, body: raw(&Piece::Text { text: "第一段".into() }).expect("raw") });
    assert!(shows(&mut fake, "第一段"));
    assert!(shows(&mut fake, "本地"));

    fake.click(&page(), "停止");
    assert!(fake.calls().iter().all(|call| call.id != ask_id));
    assert_eq!(world.island.held().last(), Some(&Hold { page: PAGE.into(), held: false }));
    assert!(shows(&mut fake, "第一段"));
    assert_eq!(fake.plugin().result.as_ref().expect("result").state, RunState::Done);

    fake.tap(&page(), "summarize");
    let ask_id2 = fake.calls().iter().find(|call| call.service == "ai/v1" && call.method == "ask").expect("ask2").id;
    fake.hide(&page());
    assert!(fake.calls().iter().all(|call| call.id != ask_id2));
    assert_eq!(world.island.held().last(), Some(&Hold { page: PAGE.into(), held: false }));
    assert!(fake.plugin().result.is_none());

    fake.tap(&page(), "rewrite");
    let ask_id3 = fake.calls().iter().find(|call| call.service == "ai/v1" && call.method == "ask").expect("ask3").id;
    fake.send(Inbound::Part { id: ask_id3, body: raw(&Piece::Text { text: "草稿".into() }).expect("raw") });
    fake.hide(&page());
    assert!(fake.calls().iter().all(|call| call.id != ask_id3));
    assert!(shows(&mut fake, "草稿"));
    assert!(shows(&mut fake, "回答未完成就中断了"));
}

#[test]
fn copy_writes_clipboard_and_resets_copied_button_for_new_answer() {
    let world = World::ready_ai();
    world.ai.answer(&["第一个回答"]);
    world.ai.answer(&["第二个回答"]);
    let mut fake = world.fake().start();
    fake.command_with("open", &Selection::text("topic"));

    fake.tap(&page(), "explain");
    fake.click(&page(), "复制");
    assert_eq!(world.clipboard.content(), Content::text("第一个回答"));
    assert!(shows(&mut fake, "已复制"));

    let note_id = format!("note-{}", fake.plugin().note.as_ref().expect("note").id);
    fake.expire(&page(), &note_id);
    assert!(fake.plugin().note.is_none());

    fake.tap(&page(), "summarize");
    assert!(shows(&mut fake, "第二个回答"));
    fake.click(&page(), "复制");
    assert_eq!(world.clipboard.content(), Content::text("第二个回答"));

    fake.click(&page(), "清除");
    assert!(fake.plugin().result.is_none());
}

#[test]
fn todo_and_search_actions_call_services_and_handle_unavailable_todos() {
    let world = World::ready_ai();
    world.ai.answer(&["先前的结果"]);
    let mut fake = world.fake().start();
    fake.command_with("open", &Selection::text("明天交周报\n附上数据"));
    fake.tap(&page(), "explain");
    assert!(fake.plugin().result.is_some());

    fake.tap(&page(), "todo");
    assert!(fake.plugin().result.is_none());
    assert!(shows(&mut fake, "已存为待办"));
    let added = world.todos.added();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].title, "明天交周报");
    assert_eq!(added[0].note.as_deref(), Some("明天交周报\n附上数据"));

    world.todos.set_fail(Some(Failure::new(Failure::NOT_READY, "off")));
    fake.tap(&page(), "todo");
    assert!(shows(&mut fake, "待办插件关着，存不了"));

    fake.tap(&page(), "search");
    assert_eq!(world.search.opened(), [SearchOpen { text: "明天交周报 附上数据".into() }]);
}

#[test]
fn neither_the_selected_text_nor_the_answer_is_written_to_the_saved_state() {
    let world = World::ready_ai();
    world.ai.answer(&["private-answer"]);
    let mut fake = world.fake().start();
    fake.command_with("open", &Selection::text("private-selection"));
    fake.submit(&page(), QUESTION_INPUT, "private-question");
    assert!(shows(&mut fake, "private-answer"));

    let saved = fake.stop();
    let written = saved.to_string();
    for secret in ["private-selection", "private-question", "private-answer"] {
        assert!(!written.contains(secret), "{written}");
    }

    let mut restored = world.fake().state(saved).start();
    assert!(restored.plugin().selection.is_empty());
    assert!(restored.plugin().result.is_none());
    assert!(shows(&mut restored, "还没有选中的文字"));
}

#[test]
fn a_rest_keeps_the_words_the_answer_and_the_question_being_typed() {
    let world = World::ready_ai();
    world.ai.answer(&["private-answer"]);
    let mut fake = world.fake().start();
    assert_eq!(fake.in_memory(), None);
    fake.command_with("open", &Selection::text("private-selection"));
    fake.submit(&page(), QUESTION_INPUT, "private-question");
    fake.type_into(&page(), QUESTION_INPUT, "half a question");
    let saved = fake.stop();
    let kept = fake.in_memory().cloned().unwrap();

    let mut rested = world.fake().state(saved.clone()).memory(kept).start();
    assert_eq!(rested.plugin().selection, "private-selection");
    assert_eq!(rested.plugin().question_draft, "half a question");
    assert!(shows(&mut rested, "private-answer"));
    rested.audit(&page());
    rested.command_with("open", &Selection::Nothing);
    assert_eq!(rested.in_memory(), None);

    let older = world.fake().state(saved).memory(serde_json::json!(["not", "this"])).start();
    assert!(older.plugin().selection.is_empty());
}

#[test]
fn an_answer_still_coming_in_is_not_handed_over_piece_by_piece() {
    let world = World::default();
    let mut fake = world.fake_without_ai().start();
    ready(&mut fake);
    fake.command_with("open", &Selection::text("borrow checker"));
    ready(&mut fake);
    let before = fake.in_memory().cloned();
    fake.tap(&page(), "explain");
    assert_eq!(fake.plugin().result.as_ref().unwrap().state, RunState::Running);
    assert_eq!(fake.in_memory().cloned(), before);
}

#[test]
fn a_busy_capture_leaves_the_running_request_and_the_finished_answer() {
    let world = World::default();
    let mut fake = world.fake_without_ai().start();
    ready(&mut fake);
    fake.command_with("open", &Selection::text("first selection"));
    ready(&mut fake);
    fake.tap(&page(), "explain");
    let ask = asking(&fake);

    fake.command_with("open", &Selection::Busy);
    assert_eq!(asking(&fake), ask);
    assert_eq!(world.island.held().last(), Some(&held(true)));
    fake.send(Inbound::Part { id: ask, body: raw(&Piece::Text { text: "still coming".into() }).expect("raw") });
    assert!(shows(&mut fake, "still coming"));

    fake.reply(ask, &());
    fake.command_with("open", &Selection::Busy);
    assert_eq!(fake.plugin().selection, "first selection");
    assert_eq!(fake.plugin().result.as_ref().expect("result").state, RunState::Done);
    assert!(shows(&mut fake, "still coming"));
}

#[test]
fn the_island_is_let_go_when_an_answer_ends_on_its_own() {
    let world = World::ready_ai();
    world.ai.answer(&["answer"]);
    world.translator.answer(&["译文"]);
    world.ai.fail(&[], Failure::new(codes::ASK_CUT_OFF, "cut off"));
    let mut fake = world.fake().start();
    fake.command_with("open", &Selection::text("release"));

    fake.tap(&page(), "explain");
    assert_eq!(world.island.held(), [held(true), held(false)]);
    fake.tap(&page(), "translate");
    assert_eq!(world.island.held(), [held(true), held(false), held(true), held(false)]);
    fake.tap(&page(), "summarize");
    assert_eq!(world.island.held().len(), 6);
    assert_eq!(world.island.held().last(), Some(&held(false)));
}

#[test]
fn retrying_a_question_asks_the_same_question_again() {
    let world = World::ready_ai();
    world.ai.fail(&[], Failure::new(codes::ASK_CUT_OFF, "cut off"));
    world.ai.answer(&["second try"]);
    let mut fake = world.fake().start();
    fake.command_with("open", &Selection::text("lifetimes"));
    fake.submit(&page(), QUESTION_INPUT, "why do they exist");
    assert_eq!(fake.plugin().result.as_ref().expect("result").state, RunState::Failed);

    fake.click(&page(), "重试");
    let asked = world.ai.asked();
    assert_eq!(asked.len(), 2);
    assert!(asked[1].messages[0].text.contains("why do they exist"));
    assert_eq!(asked[1].messages[0].text, asked[0].messages[0].text);
    assert!(shows(&mut fake, "second try"));
}

#[test]
fn every_state_of_the_page_passes_the_shared_checks() {
    for locale in LOCALES {
        let world = World::default();
        let mut bare = world.fake().locale(locale).start();
        bare.audit(&page());
        for capture in [Selection::Nothing, Selection::Elevated, Selection::Unsaved, Selection::Unpermitted, Selection::text("needs a model")] {
            bare.command_with("open", &capture);
            bare.audit(&page());
        }
        bare.command_with("explain", &Selection::text("needs a model"));
        bare.audit(&page());

        let world = World::ready_ai();
        world.ai.answer(&["Short explanation"]);
        let mut fake = world.fake().locale(locale).start();
        fake.command_with("open", &Selection::text("borrow checker"));
        fake.audit(&page());
        fake.tap(&page(), "explain");
        fake.audit(&page());
        fake.tap(&page(), "todo");
        fake.audit(&page());

        let world = World::default();
        let mut running = world.fake_without_ai().locale(locale).start();
        ready(&mut running);
        running.command_with("open", &Selection::text("borrow checker"));
        ready(&mut running);
        running.tap(&page(), "explain");
        running.audit(&page());
    }
}

#[test]
fn english_locale_and_narrow_window_layout_stay_valid() {
    let world = World::ready_ai();
    world.ai.answer(&["Short explanation"]);
    let mut fake = world.fake().locale("en").start();

    fake.command_with("open", &Selection::Elevated);
    assert!(shows(&mut fake, "Cannot read selection"));
    fake.command_with("open", &Selection::Unsaved);
    assert!(shows(&mut fake, "Selection not read"));

    fake.command_with("open", &Selection::text("borrow checker"));
    fake.tap(&page(), "explain");
    assert!(shows(&mut fake, "Short explanation"));
    assert!(shows(&mut fake, "Cloud"));

    let narrow_frame = Frame { width: 280, height: 360, dark: true };
    let tree = fake.render(&page());
    check(&tree).expect("valid tree");
    let json = serde_json::to_string(&tree).expect("json");
    assert!(json.len() < BYTE_LIMIT);

    let Node::Stack(root) = tree else { panic!("expected root stack") };
    let has_tile_grid = root.children.iter().any(|child| {
        matches!(child, Node::List(list) if list.digits == Some(0) && list.cells.is_some_and(|cells| matches!(cells.columns, Columns::Least(_))))
    });
    assert!(has_tile_grid);
    let has_narrow_question = root.children.iter().any(|child| matches!(child, Node::Stack(stack) if stack.narrow > narrow_frame.width));
    assert!(has_narrow_question);
}

#[test]
fn large_selection_stays_bounded_and_within_view_byte_limit() {
    let world = World::ready_ai();
    let mut fake = world.fake().start();
    let huge = format!("{}🇨🇳", "a".repeat(99_998));
    fake.command_with("open", &Selection::text(huge));
    assert_eq!(fake.plugin().selection.chars().count(), MAX_STORED_TEXT);
    assert!(fake.plugin().selection_cut);
    let tree = fake.render(&page());
    check(&tree).expect("valid tree");
    let json = serde_json::to_vec(&tree).expect("json");
    assert!(json.len() < BYTE_LIMIT);
}

fn ready(fake: &mut Fake<TextActions>) {
    let asked: Vec<u64> = fake.calls().iter().filter(|call| call.service == "ai/v1" && call.method == "status").map(|call| call.id).collect();
    for id in asked {
        fake.reply(id, &Status { engine: "local".into(), ready: true, local: true, ..Status::default() });
    }
}

fn asking(fake: &Fake<TextActions>) -> u64 {
    fake.calls().iter().find(|call| call.service == "ai/v1" && call.method == "ask").expect("ask").id
}

fn held(held: bool) -> Hold {
    Hold { page: PAGE.into(), held }
}

#[test]
fn a_mac_that_does_not_let_the_selection_be_read_leads_to_the_place_to_allow_it() {
    for (locale, place, open, sorry) in [
        ("zh", "系统设置 → 隐私与安全性 → 辅助功能", "打开系统设置", "打不开系统设置"),
        ("en", "System Settings → Privacy & Security → Accessibility", "Open System Settings", "System Settings did not open"),
    ] {
        let world = World::ready_ai();
        let mut fake = world.fake().system("macos").locale(locale).start();
        fake.command_with("open", &Selection::text("old words"));
        fake.command_with("open", &Selection::Unpermitted);
        assert_eq!(fake.plugin().issue, CaptureIssue::Unpermitted);
        assert!(shows(&mut fake, place) && !shows(&mut fake, "old words"));
        fake.audit(&page());

        fake.click(&page(), open);
        let asked = fake.calls().iter().find(|call| call.service == "shell-integration/v1").cloned().expect("a call");
        let place = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
        assert_eq!((asked.method.as_str(), asked.body), ("open", serde_json::json!({ "target": place })));
        fake.fail(asked.id, Failure::NOT_FOUND, "off");
        assert!(shows(&mut fake, sorry));
        fake.audit(&page());
    }
}

#[test]
fn settings_that_stay_shut_are_found_where_this_system_keeps_fuyu() {
    for (system, there, elsewhere) in [("windows", "从托盘打开", "菜单栏"), ("macos", "从菜单栏图标打开", "托盘")] {
        let world = World::default();
        let mut fake = world.fake_without_island().system(system).start();
        fake.command_with("explain", &Selection::text("hello"));
        fake.click(&page(), "去 AI 服务设置");
        let opening = fake.calls().iter().find(|call| call.method == "settings").map(|call| call.id).expect("a call");
        fake.fail(opening, Failure::NOT_FOUND, "off");
        assert!(shows(&mut fake, there) && !shows(&mut fake, elsewhere));
    }
}

#[test]
fn the_selected_text_goes_to_quick_ask_only_while_that_plugin_is_on() {
    let world = World::default();
    let mut fake = world.fake().start();
    fake.command_with("open", &Selection::text("what is RAG"));
    let ids = |fake: &mut Fake<TextActions>| fake.rows(&page(), ACTIONS_LIST, 0, 20).into_iter().map(|row| row.id).collect::<Vec<_>>();
    assert_eq!(ids(&mut fake), ["translate", "todo", "search"]);

    world.commands.set_plugins(vec![InstalledPlugin { id: "@fuyu/ask".into(), title: "快问".into(), on: true }]);
    fake.emit(CommandsV1::changed(), &());
    assert_eq!(ids(&mut fake), ["translate", "ask"]);
    fake.tap(&page(), "ask");
    assert_eq!(world.ask.opened(), [AskOpen { text: "what is RAG".into() }]);
}
