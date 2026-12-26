mod support;

use ask::conversation::MAX_QUESTION;
use ask::{AskPlugin, INPUT};
use fuyu_contracts_ai::ai::{AiV1, Piece, Role, Status};
use fuyu_contracts_ai::ask::{AskV1, Open as AskOpen};
use fuyu_contracts_ai::codes;
use fuyu_contracts_island::Hold;
use fuyu_plugin::Plugin;
use fuyu_plugin::api::{Contract, Edit, Inbound, raw};
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::view::Node;
use fuyu_system_capture::pick::{Picked, ScreenPickV1, What};
use fuyu_system_input::clipboard::{Content, Data};
use fuyu_system_input::selection::Selection;
use serde_json::json;
use support::{World, latest_ask_call, page, render_at_width, send_piece, shows};

#[test]
fn texts_and_bilingual_empty_and_setup_states_work() {
    assert_texts(AskPlugin::TEXT);

    let world = World::new();
    world.ai.set_status(Status {
        engine: "deepseek".to_owned(),
        ready: false,
        missing: Some(codes::NO_MODEL.to_owned()),
        local: false,
        pictures: false,
    });
    let mut zh = world.open();
    assert!(shows(&mut zh, "还没配置模型"));
    assert!(!shows(&mut zh, "本地") && !shows(&mut zh, "云端"));
    zh.click(&page(), "去 AI 服务设置");
    assert_eq!(world.island.settings_asked(), ["@fuyu/ai-services"]);

    let mut en = world.fake().locale("en").start();
    en.show(&page());
    assert!(shows(&mut en, "No model yet"));
    en.click(&page(), "Open AI services");
    assert_eq!(world.island.settings_asked().len(), 2);

    world.ai.set_status(Status {
        engine: "custom".to_owned(),
        ready: true,
        missing: None,
        local: true,
        pictures: false,
    });
    zh.emit(AiV1::changed(), &());
    assert!(shows(&mut zh, "本地"));
    assert!(shows(&mut zh, "随口问一句"));

    world.ai.set_status(Status {
        engine: "deepseek".to_owned(),
        ready: false,
        missing: Some("not-ready".to_owned()),
        local: false,
        pictures: false,
    });
    zh.emit(AiV1::changed(), &());
    assert!(shows(&mut zh, "AI 服务当前不可用"));
}

#[test]
fn shortcut_folds_when_already_open_but_not_right_after_opening() {
    let world = World::new();
    let mut fake = world.open();
    fake.command("open");
    assert!(world.island.asked().is_empty());

    fake.pass(600);
    fake.command("open");
    assert_eq!(world.island.asked(), [None]);
}

#[test]
fn multi_turn_chat_saves_todo_and_note_copies_and_restarts_with_status_recheck() {
    let world = World::new();
    world.ai.set_status(Status {
        engine: "custom".to_owned(),
        ready: true,
        missing: None,
        local: true,
        pictures: false,
    });
    world.ai.answer(&["检索增强生成。\n\n", "- 先查资料\n- 再回答"]);
    world.ai.answer(&["Retrieval-Augmented Generation"]);

    let mut fake = world.open();
    assert!(shows(&mut fake, "本地"));
    fake.submit(&page(), INPUT, "什么是 RAG");
    assert!(
        fake.take_edits()
            .iter()
            .any(|(_, key, edit)| key == INPUT && *edit == Edit::Clear)
    );
    assert!(shows(&mut fake, "检索增强生成。"));

    fake.click(&page(), "存为待办");
    assert!(shows(&mut fake, "已存为待办"));
    let added = world.todos.added();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].title, "检索增强生成。");
    assert_eq!(
        added[0].note.as_deref(),
        Some("检索增强生成。\n\n- 先查资料\n- 再回答")
    );

    fake.click(&page(), "存为今日笔记");
    assert!(shows(&mut fake, "已存进今日笔记"));

    fake.click(&page(), "复制");
    assert!(shows(&mut fake, "已复制"));
    assert_eq!(
        world.clipboard.content(),
        Content::text("检索增强生成。\n\n- 先查资料\n- 再回答")
    );

    world.todos.set_off(true);
    fake.click(&page(), "存为待办");
    assert!(shows(&mut fake, "待办插件关着，存不了"));

    fake.submit(&page(), INPUT, "英文怎么说");
    assert_eq!(world.ai.asked().len(), 2);
    assert_eq!(world.ai.asked()[1].messages.len(), 3);
    assert_eq!(world.ai.asked()[1].messages[1].role, Role::Assistant);

    world.ai.set_status(Status {
        engine: "openai".to_owned(),
        ready: true,
        missing: None,
        local: false,
        pictures: false,
    });
    fake.click(&page(), "重新开始");
    assert!(fake.plugin().turns.is_empty());
    assert!(shows(&mut fake, "云端"));
}

#[test]
fn streaming_pieces_partial_failure_cancellation_and_queue_work() {
    let world = World::new();
    let mut fake = world.fake_without_ai().start();
    fake.show(&page());

    for call in fake.calls().to_vec() {
        if call.method == "status" {
            fake.reply(
                call.id,
                &Status {
                    engine: "deepseek".to_owned(),
                    ready: true,
                    missing: None,
                    local: false,
                    pictures: false,
                },
            );
        }
    }

    fake.submit(&page(), INPUT, "说到一半");
    assert!(shows(&mut fake, "正在想…"));
    assert_eq!(
        world.island.held().last(),
        Some(&Hold {
            page: "main".to_owned(),
            held: true,
        })
    );
    let first_call = latest_ask_call(&fake).expect("ask call");
    send_piece(
        &mut fake,
        first_call,
        &Piece::From {
            engine: "custom".to_owned(),
            local: true,
        },
    );
    send_piece(
        &mut fake,
        first_call,
        &Piece::Text {
            text: "这是前半段".to_owned(),
        },
    );
    assert!(shows(&mut fake, "本地"));
    assert!(shows(&mut fake, "这是前半段"));

    fake.submit(&page(), INPUT, "排队第一条");
    fake.submit(&page(), INPUT, "排队第二条");
    assert_eq!(fake.plugin().queue.len(), 2);
    assert!(shows(&mut fake, "排队中"));

    fake.fail(first_call, codes::ASK_CUT_OFF, "回答没有答完");
    assert!(shows(&mut fake, "这是前半段"));
    assert!(shows(&mut fake, "回答没有答完"));
    assert_eq!(fake.plugin().queue.len(), 2);
    assert_eq!(
        world.island.held().last(),
        Some(&Hold {
            page: "main".to_owned(),
            held: false,
        })
    );

    fake.click(&page(), "立即发送");
    let second_call = latest_ask_call(&fake).expect("second ask call");
    let body = &fake
        .calls()
        .iter()
        .find(|c| c.id == second_call)
        .unwrap()
        .body;
    assert_eq!(body["messages"].as_array().unwrap().len(), 1);
    assert_eq!(body["messages"][0]["text"], "排队第一条");
    assert!(shows(&mut fake, "这是前半段"));

    let remaining_q_id = fake.plugin().queue[0].id;
    fake.click(&page(), "编辑排队追问");
    fake.type_into(
        &page(),
        &format!("edit-queue-{remaining_q_id}"),
        "改好的第二条",
    );
    send_piece(
        &mut fake,
        second_call,
        &Piece::Text {
            text: "第一条答完".to_owned(),
        },
    );
    fake.reply(second_call, &());
    assert!(latest_ask_call(&fake).is_none());

    fake.click(&page(), "保存");
    let third_call = latest_ask_call(&fake).expect("held queue flushed after save");
    let third_body = &fake
        .calls()
        .iter()
        .find(|c| c.id == third_call)
        .unwrap()
        .body;
    assert_eq!(
        third_body["messages"].as_array().unwrap().last().unwrap()["text"],
        "改好的第二条"
    );

    let first_turn_id = fake.plugin().turns[0].id;
    fake.click(&page(), "编辑并重发");
    fake.submit(&page(), &format!("edit-turn-{first_turn_id}"), "重发第一问");
    let fourth_call = latest_ask_call(&fake).expect("edited call");
    assert_ne!(third_call, fourth_call);
    assert!(!fake.calls().iter().any(|c| c.id == third_call));
    assert_eq!(fake.plugin().turns.len(), 1);

    fake.hide(&page());
    assert!(latest_ask_call(&fake).is_none());
    assert!(fake.plugin().turns.is_empty() && fake.plugin().queue.is_empty());
}

#[test]
fn switching_between_two_queued_edits_saves_the_first_and_enforces_limits() {
    let world = World::new();
    let mut fake = world.fake_without_ai().start();
    fake.show(&page());

    let too_long = "长".repeat(MAX_QUESTION + 1);
    fake.type_into(&page(), INPUT, &too_long);
    fake.submit(&page(), INPUT, &too_long);
    assert!(latest_ask_call(&fake).is_none());
    assert_eq!(fake.plugin().draft.chars().count(), MAX_QUESTION + 1);
    assert!(shows(&mut fake, "最多 12000 字"));

    fake.submit(&page(), INPUT, "主问题");
    assert!(latest_ask_call(&fake).is_some());
    for idx in 1..=5 {
        fake.submit(&page(), INPUT, &format!("排队 {idx}"));
    }
    assert_eq!(fake.plugin().queue.len(), 5);
    fake.submit(&page(), INPUT, "第六条挤不进");
    assert_eq!(fake.plugin().queue.len(), 5);
    assert!(shows(&mut fake, "追问队列已满"));

    let q1_id = fake.plugin().queue[0].id;
    let q2_id = fake.plugin().queue[1].id;
    fake.click(&page(), "编辑排队追问");
    fake.type_into(&page(), &format!("edit-queue-{q1_id}"), "排队一已改");
    let second_edit = fuyu_plugin::api::UserAct {
        action: fuyu_plugin::view::Action::of(&ask::Act::StartQueuedEdit(q2_id)),
        ..Default::default()
    };
    fake.act(&page(), second_edit);
    assert_eq!(fake.plugin().queue[0].text, "排队一已改");
}

#[test]
fn selection_command_handles_short_and_long_passages_and_errors() {
    let world = World::new();
    world.ai.answer(&["总结好了"]);
    let mut fake = world.open();

    fake.command_with("selection", &Selection::Elevated);
    assert!(shows(&mut fake, "管理员身份"));
    fake.command_with("selection", &Selection::Unsaved);
    assert!(shows(&mut fake, "会弄丢剪贴板"));
    fake.command_with("selection", &Selection::Unpermitted);
    assert!(shows(&mut fake, "辅助功能"));
    fake.command_with("selection", &Selection::Nothing);
    assert!(shows(&mut fake, "没取到选中的文字"));

    fake.command_with("selection", &Selection::text("短选文"));
    assert_eq!(fake.plugin().draft, "短选文");
    assert!(fake.plugin().passage.is_empty());

    let long_selection = "选".repeat(15_000);
    fake.command_with("selection", &Selection::text(long_selection));
    assert!(fake.plugin().draft.is_empty());
    assert!(shows(&mut fake, "只带上前 12000 字"));
    fake.type_into(&page(), INPUT, "总结一下");
    assert!(shows(&mut fake, "只带上前 11994 字"));
    fake.submit(&page(), INPUT, "总结一下");
    assert!(fake.plugin().passage.is_empty());
    let sent = &world.ai.asked()[0].messages[0].text;
    assert!(sent.starts_with("总结一下\n\n选"));
    assert_eq!(sent.chars().count(), 12_000);

    fake.command_with("selection", &Selection::text("文".repeat(13_000)));
    fake.click(&page(), "不带这段选文");
    assert!(fake.plugin().passage.is_empty());
}

#[test]
fn large_clipboard_blob_reads_in_batches_and_private_or_secret_skips_autofill() {
    let world = World::new();
    let secret = Content::text("sk-1234567890abcdefghijklmnop");
    world.clipboard.copy(secret, false);
    let mut fake = world.fake().setting("pasteClipboardOnOpen", true).start();
    fake.show(&page());
    assert!(fake.plugin().draft.is_empty());

    world.clipboard.copy(Content::text("私密口令"), true);
    fake.hide(&page());
    fake.show(&page());
    assert!(fake.plugin().draft.is_empty());

    let big_bytes = "大".repeat(350_000).into_bytes();
    let blob_id = world.blobs.put("test-plugin", big_bytes);
    world.clipboard.copy(
        Content {
            text: Some(Data::Blob(blob_id)),
            ..Content::default()
        },
        false,
    );
    fake.click(&page(), "粘贴剪贴板");
    assert_eq!(fake.plugin().passage.chars().count(), 20_000);
    assert!(!world.timer.waits().is_empty());
}

#[test]
fn narrow_window_and_huge_multi_turn_views_stay_valid_and_within_budget() {
    let narrow_empty = render_at_width(None, "zh-CN", 280);
    let wide_empty = render_at_width(None, "en", 640);
    assert!(matches!(narrow_empty, Node::Stack(_)));
    assert!(matches!(wide_empty, Node::Stack(_)));

    let world = World::new();
    for _ in 0..25 {
        world.ai.answer(&[&"答".repeat(6_000)]);
    }
    let mut fake = world.open();
    for idx in 0..25 {
        fake.submit(&page(), INPUT, &format!("第 {idx} 问"));
    }
    assert_eq!(fake.plugin().turns.len(), 25);
    let tree = fake.render(&page());
    let encoded = serde_json::to_vec(&tree).expect("json");
    assert!(encoded.len() <= fuyu_plugin::view::BYTE_LIMIT);
    assert!(shows(&mut fake, "较早的 11 轮已收起"));
    assert!(shows(&mut fake, "复制可得全文"));

    let saved = Some(json!({ "consented": ["openai"], "custom_host": "", "imported": true }));
    let _ = render_at_width(saved, "zh-CN", 300);

    let narrow_chat = support::render_chat_at_width("zh-CN", 280);
    let wide_chat = support::render_chat_at_width("zh-CN", 640);
    let narrow_json = serde_json::to_string(&narrow_chat).expect("narrow json");
    let wide_json = serde_json::to_string(&wide_chat).expect("wide json");
    assert!(narrow_json.len() < wide_json.len());
    assert!(wide_json.contains("\"label\":\"存为待办\""));
    assert!(!narrow_json.contains("\"label\":\"存为待办\""));
    assert!(narrow_json.contains("\"name\":\"存为待办\""));
}

#[test]
fn a_long_newest_answer_is_shown_whole_and_every_answer_that_was_cut_can_be_copied() {
    let world = World::new();
    world.ai.answer(&[&"长".repeat(9_000)]);
    world.ai.answer(&[&"\"\n".repeat(20_000)]);
    let mut fake = world.open();
    fake.submit(&page(), INPUT, "第一问");
    assert!(!shows(&mut fake, "复制可得全文"));
    assert!(shows(&mut fake, &"长".repeat(9_000)));

    fake.submit(&page(), INPUT, "第二问");
    let tree = fake.render(&page());
    assert!(serde_json::to_vec(&tree).expect("json").len() <= fuyu_plugin::view::BYTE_LIMIT);
    let first = fake.plugin().turns[0].id;
    let copy = fuyu_plugin::api::UserAct {
        action: fuyu_plugin::view::Action::of(&ask::Act::Copy(first)),
        ..Default::default()
    };
    assert!(serde_json::to_string(&tree).expect("json").contains(&format!("{{\\\"Copy\\\":{first}}}")));
    fake.act(&page(), copy);
    assert_eq!(world.clipboard.content(), Content::text("长".repeat(9_000)));
}

#[test]
fn escape_leaves_an_edit_first_and_folds_the_island_otherwise() {
    let world = World::new();
    world.ai.answer(&["答一"]);
    let mut fake = world.open();
    fake.submit(&page(), INPUT, "问一");
    assert!(!fake.escape_page(&page()));

    fake.click(&page(), "编辑并重发");
    assert!(shows(&mut fake, "重发"));
    assert!(fake.escape_page(&page()));
    assert!(!shows(&mut fake, "重发"));
    assert!(!fake.escape_page(&page()));
    assert_eq!(world.ai.asked().len(), 1);
}

#[test]
fn a_chat_left_behind_for_a_pick_is_forgotten_when_the_pick_is_given_up() {
    let world = World::new();
    world.ai.answer(&["答一"]);
    let mut fake = world.open();
    fake.submit(&page(), INPUT, "问一");
    fake.click(&page(), "框选屏幕问 AI");
    fake.hide(&page());
    assert_eq!(fake.plugin().turns.len(), 1);
    fake.emit(ScreenPickV1::picked(), &Picked { session: 1, what: What::Cancelled });
    assert!(fake.plugin().turns.is_empty());
}

fn hand_over(fake: &mut Fake<AskPlugin>, text: &str) {
    let request = AskOpen { text: text.to_owned() };
    fake.send(Inbound::Call {
        id: 9_000,
        service: AskV1::NAME.to_owned(),
        method: "open".to_owned(),
        body: raw(&request).expect("request"),
        caller: vec!["@fuyu/text-actions".to_owned()],
    });
}

#[test]
fn another_plugin_hands_text_over_and_nothing_is_asked_by_itself() {
    let world = World::new();
    let mut fake = world.fake().start();
    assert_eq!(fake.serves(), ["ask/v1"]);
    hand_over(&mut fake, "别处的文字");
    assert_eq!(fake.plugin().draft, "别处的文字");
    assert_eq!(world.island.asked(), [Some("main".to_owned())]);
    assert!(world.ai.asked().is_empty());
    hand_over(&mut fake, &"长".repeat(30_000));
    assert_eq!(fake.plugin().passage.chars().count(), 20_000);
}
