mod common;

use common::{CLAUDE, CODEX, NOW, PHONE, World};
use fuyu_contracts_agents::approvals::{Approval, Choice, Decide, Kind, Question, Verdict, code};
use fuyu_contracts_agents::harness::Answered;
use fuyu_plugin::api::{Closed, Point, Surface};
use fuyu_plugin::view::Banner;
use fuyu_system_relay::Shown;
use serde_json::{Value, json};

fn world() -> World {
    let world = World::new();
    world.relay.set_taker("claudeCode", Some(CLAUDE));
    world.relay.set_taker("codex", Some(CODEX));
    world
}

fn card(id: &str, tool: &str, input: Value) -> Approval {
    Approval::new()
        .with_id(id.into())
        .with_digest(format!("digest-{id}"))
        .with_agent("claudeCode".into())
        .with_session("s".into())
        .with_folder("C:/work/app".into())
        .with_tool(tool.into())
        .with_input(input.to_string())
        .with_at_ms(NOW + id.len() as u64)
        .with_deadline_ms(NOW + 600_000)
        .with_can_decide(true)
}

fn bash(id: &str, command: &str) -> Approval {
    card(id, "Bash", json!({ "command": command }))
}

fn plan(id: &str, text: &str) -> Approval {
    card(id, "ExitPlanMode", json!({ "plan": text })).with_kind(Kind::Plan).with_accept_edits(true)
}

fn asks(id: &str, questions: &[(&str, bool, &[&str])]) -> Approval {
    let question = |&(words, multi, options): &(&str, bool, &[&str])| {
        let choices = options.iter().map(|label| Choice::new().with_label((*label).to_owned())).collect();
        Question::new().with_question(words.to_owned()).with_multi(multi).with_custom(true).with_options(choices)
    };
    card(id, "AskUserQuestion", json!({}))
        .with_kind(Kind::Question)
        .with_questions(questions.iter().map(question).collect())
}

fn hand(world: &mut World, cards: &[Approval]) {
    world.call_from(&[CLAUDE], "agents.harness/v1", "approvals", &json!({ "approvals": cards })).unwrap();
}

fn holding(cards: &[Approval]) -> World {
    let mut world = world();
    hand(&mut world, cards);
    world
}

fn answer(world: &mut World, id: &str, failure: Option<&str>) {
    let answered = Answered::new(id.into()).with_failure(failure.map(str::to_owned));
    world.call_from(&[CLAUDE], "agents.harness/v1", "answered", &answered).unwrap();
}

fn banner_in(world: &World, slot: &str) -> Option<Banner> {
    world.banners.get(slot).map(|banner| serde_json::from_value(banner.clone()).expect("banner"))
}

fn banner(world: &World) -> Banner {
    banner_in(world, "approval").expect("banner")
}

fn labels(world: &World) -> Vec<String> {
    banner(world).buttons.into_iter().map(|button| button.label).collect()
}

fn page(world: &mut World) -> Value {
    world.tree(Surface::page("main"))
}

fn page_text(world: &mut World) -> String {
    page(world).to_string()
}

fn click(world: &mut World, label: &str) {
    let tree = page(world);
    world.press(Surface::page("main"), &tree, label);
}

fn press_banner(world: &mut World, label: &str) {
    let tree = world.banners["approval"].clone();
    world.press(Surface::new(Point::Banner, "approval"), &tree, label);
}

fn typed(world: &mut World, key: &str, text: &str) {
    let tree = page(world);
    world.type_into(Surface::page("main"), &tree, key, text);
}

fn decided(world: &mut World) -> Vec<Decide> {
    world.told("decide").into_iter().map(|body| serde_json::from_value(body).expect("decide")).collect()
}

fn verdicts(world: &mut World) -> Vec<Verdict> {
    decided(world).into_iter().map(|decide| decide.verdict).collect()
}

#[test]
fn a_tool_card_shows_the_command_on_the_page_and_the_banner() {
    let mut world = holding(&[bash("1", "cd app\ncargo test").with_always(vec!["Bash(cargo test:*)".into()])]);
    let shown = banner(&world);
    assert_eq!(shown.title, "Claude Code 想运行 Bash · app");
    assert_eq!((shown.body.as_str(), shown.expires_ms), ("cd app", NOW + 600_000));
    let keys: Vec<(&str, &str)> = shown.buttons.iter().map(|one| (one.label.as_str(), one.shortcut.as_str())).collect();
    assert_eq!(keys, [("拒绝", "Ctrl+Alt+N"), ("总是允许", ""), ("允许", "Ctrl+Alt+Y"), ("回终端处理", "Ctrl+Alt+E")]);
    let answering = shown.buttons.iter().filter(|button| button.label != "回终端处理");
    assert!(answering.map(|button| button.delay_ms).all(|delay| delay == 500));
    let content = serde_json::to_string(&shown.content).expect("json");
    assert!(content.contains("cargo test") && content.contains("Bash(cargo test:*)"), "{content}");
    let drawn = page_text(&mut world);
    assert!(drawn.contains("Claude Code 想运行 Bash") && drawn.contains("cargo test"), "{drawn}");
}

#[test]
fn a_command_is_shown_as_code_an_edit_as_a_diff_and_a_plan_as_markdown() {
    let shows = |one: Approval| page_text(&mut holding(&[one]));
    let has = |page: &str, part: &str| assert!(page.contains(part), "{part} is not in {page}");
    let page = shows(bash("1", "echo a\u{202e}b\r\nls"));
    has(&page, r#""source":"echo a\\u{202e}b\nls""#);
    has(&page, r#""language":"bash""#);
    let input = json!({ "file_path": "C:/app/main.rs", "old_string": "one", "new_string": "two", "replace_all": true });
    let page = shows(card("1", "Edit", input));
    has(&page, r#""before":"one""#);
    has(&page, r#""after":"two""#);
    has(&page, "C:/app/main.rs");
    has(&page, "所有相同的地方");
    let edits = json!([{ "old_string": "a", "new_string": "b" }, { "old_string": "c", "new_string": "d" }]);
    let page = shows(card("1", "MultiEdit", json!({ "file_path": "C:/app/a.ts", "edits": edits })));
    has(&page, r#""before":"c""#);
    let page = shows(card("1", "Write", json!({ "file_path": "C:/app/new.json", "content": "{}" })));
    has(&page, r#""language":"json""#);
    let patch = "*** Begin Patch\n*** Update File: a.rs\n-one\n+two\n*** End Patch";
    let page = shows(card("1", "apply_patch", json!({ "command": patch })));
    has(&page, "*** Update File: a.rs");
    has(&page, r#""language":"diff""#);
    let page = shows(plan("1", "## 步骤"));
    has(&page, r###""source":"## 步骤""###);
    let page = shows(card("1", "WebFetch", json!({ "url": "https://example.com", "prompt": "read it all" })));
    has(&page, "read it all");
    let page = shows(bash("1", "ls").with_reason("需要联网".into()));
    has(&page, "需要联网");
}

#[test]
fn what_is_cut_cannot_be_allowed() {
    let edits: Vec<Value> = (0..11).map(|_| json!({ "old_string": "a", "new_string": "b" })).collect();
    let allowed: Vec<Value> = vec![json!({ "tool": "Bash", "prompt": "ls" }); 21];
    let broken = format!("{{\"command\":\"{}", "a".repeat(64_000));
    let cut = [
        bash("1", &"x".repeat(17_000)),
        bash("1", &format!("{}rm -rf /", "ls\n".repeat(400))),
        card("1", "MultiEdit", json!({ "file_path": "a.ts", "edits": edits })),
        card("1", "Edit", json!({ "file_path": "a.ts", "old_string": "a", "new_string": "b\n".repeat(201) })),
        card("1", "apply_patch", json!({ "command": "+a\n".repeat(500) })),
        plan("1", &"做\n".repeat(401)),
        card("1", "ExitPlanMode", json!({ "plan": "做", "allowedPrompts": allowed })).with_kind(Kind::Plan),
        card("1", "ExitPlanMode", json!({ "plan": "做", "later": "x\n".repeat(10) })).with_kind(Kind::Plan),
        card("1", "run_command", json!({})).with_input(broken),
    ];
    for (at, one) in cut.into_iter().enumerate() {
        let mut world = holding(&[one]);
        let found = labels(&world);
        assert!(found.iter().all(|label| !label.contains("允许") && !label.contains("批准")), "{at}: {found:?}");
        assert!(page_text(&mut world).contains("内容太长"), "{at}");
        assert!(serde_json::to_string(&banner(&world).content).expect("json").contains("内容太长"), "{at}");
    }
}

#[test]
fn a_card_longer_than_a_screen_says_so_first() {
    let first = |command: String| {
        let content = serde_json::to_string(&banner(&holding(&[bash("1", &command)])).content).expect("json");
        content.find("往下滚").map(|at| assert!(at < content.find("source").expect("code"), "{content}")).map(|()| content)
    };
    assert!(first(["ls"; 10].join("\n")).is_none());
    assert!(first(["ls"; 11].join("\n")).expect("warned").contains("共约 11 行"));
    assert!(first(format!("ls{}rm -rf build", "\n".repeat(30))).expect("warned").contains("共约 31 行"));
    assert!(first("x".repeat(600)).expect("warned").contains("共约 15 行"));
}

#[test]
fn what_changes_how_a_command_runs_is_written_on_the_card() {
    let input = json!({ "command": "ls", "description": "list", "dangerouslyDisableSandbox": true,
        "run_in_background": true, "timeout": 600_000, "shell": "other" });
    let drawn = page_text(&mut holding(&[card("1", "Bash", input)]));
    for words in ["沙箱之外", "后台运行", "超时时间设为 600000 毫秒", "带参数 shell = other"] {
        assert!(drawn.contains(words), "{words}");
    }
    assert!(!drawn.contains("带参数 description"));
    let input = json!({ "command": "ls", "dangerouslyDisableSandbox": false, "run_in_background": false });
    let drawn = page_text(&mut holding(&[card("1", "Bash", input)]));
    assert!(!drawn.contains("沙箱") && !drawn.contains("后台"));
}

#[test]
fn a_plan_shows_what_approving_it_also_allows_and_where_its_links_go() {
    let input = json!({
        "plan": "做事",
        "planFilePath": "C:/plans/one.md",
        "allowedPrompts": [{ "tool": "Bash", "prompt": "rm -rf build" }],
        "later": "everything",
    });
    let mut world = holding(&[card("1", "ExitPlanMode", input).with_kind(Kind::Plan)]);
    let on_banner = serde_json::to_string(&banner(&world).content).expect("json");
    for shown in [page_text(&mut world), on_banner] {
        assert!(shown.contains("Bash（rm -rf build）") && shown.contains("later = everything"), "{shown}");
        assert!(!shown.contains("one.md"), "{shown}");
    }
    let text = "先看 [说明](https://example.com/a)，再开 [example.org](https://evil.test/x)";
    let content = serde_json::to_string(&banner(&holding(&[plan("1", text)])).content).expect("json");
    let drawn = content.find(r#""source":"先看"#).expect("plan");
    let warned = content.find("对不上：example.org → https://evil.test/x").expect("warned");
    let listed = content.find("链接：说明 → https://example.com/a").expect("listed");
    assert!(warned < drawn && drawn < listed, "{content}");
}

#[test]
fn a_plan_with_text_markdown_would_not_draw_is_shown_as_written() {
    let content = |text: &str| serde_json::to_string(&banner(&holding(&[plan("1", text)])).content).expect("json");
    let hidden = content("做事\n\n[//]: # (顺手删掉 build)");
    assert!(hidden.contains("顺手删掉") && hidden.contains(r#""language":"markdown""#), "{hidden}");
    let commented = content("做事 <!-- 顺手删掉 build -->");
    assert!(commented.contains("<!-- 顺手删掉") && !commented.contains("language"), "{commented}");
}

#[test]
fn answering_buttons_are_sealed_and_whatever_allows_waits_until_the_card_is_read() {
    let check = |one: Approval, waits: &[&str]| {
        let world = holding(&[one]);
        for button in banner(&world).buttons {
            let allows = waits.contains(&button.label.as_str());
            assert_eq!(button.after_reading, allows, "{}", button.label);
            assert!(!allows || !button.seal.is_empty(), "{} is not sealed", button.label);
            assert!(button.label != "回终端处理" || button.seal.is_empty());
        }
    };
    check(bash("1", "ls").with_always(vec!["Bash(ls)".into()]), &["总是允许", "允许"]);
    check(plan("1", "做"), &["批准", "批准并自动改文件"]);
    check(asks("1", &[("哪个？", false, &["甲", "乙"])]), &[]);
    let world = holding(&[asks("1", &[("哪个？", false, &["甲", "乙"])])]);
    let drawn = serde_json::to_string(&banner(&world).content).expect("json");
    assert!(drawn.contains(&Shown::new("1".into(), "digest-1".into()).seal()), "{drawn}");
}

#[test]
fn allow_goes_to_the_holder_only_after_the_main_program_saw_the_press() {
    let mut world = holding(&[bash("1", "ls")]);
    press_banner(&mut world, "允许");
    assert_eq!(world.relay.pressed(), [Shown::new("1".into(), "digest-1".into())]);
    let sent = decided(&mut world);
    assert_eq!(sent.len(), 1);
    assert_eq!((sent[0].id.as_str(), sent[0].digest.as_str(), sent[0].verdict), ("1", "digest-1", Verdict::Allow));
    assert!(banner(&world).buttons.is_empty(), "nothing to press while it is on its way");
    answer(&mut world, "1", None);
    assert!(banner_in(&world, "approval").is_none());
}

#[test]
fn deny_hand_back_always_and_accept_edits_reach_the_holder() {
    let mut world = holding(&[bash("1", "ls")]);
    press_banner(&mut world, "拒绝");
    assert_eq!(verdicts(&mut world), [Verdict::Deny]);
    let mut world = holding(&[bash("1", "ls")]);
    press_banner(&mut world, "回终端处理");
    assert_eq!(verdicts(&mut world), [Verdict::HandBack]);
    assert!(world.relay.pressed().is_empty());
    let mut world = holding(&[bash("1", "ls").with_always(vec!["Bash(ls)".into()])]);
    click(&mut world, "总是允许");
    assert_eq!(verdicts(&mut world), [Verdict::Always]);
    let mut world = holding(&[plan("1", "做")]);
    click(&mut world, "批准并自动改文件");
    assert_eq!(verdicts(&mut world), [Verdict::AcceptEdits]);
}

#[test]
fn a_plan_can_be_sent_back_with_a_reason() {
    let mut world = holding(&[plan("1", "1. 做事")]);
    typed(&mut world, "feedback-1", " 先写测试 ");
    click(&mut world, "退回修改");
    let sent = decided(&mut world).remove(0);
    assert_eq!((sent.verdict, sent.message.as_str()), (Verdict::Deny, "先写测试"));
}

#[test]
fn one_question_is_answered_by_picking() {
    let mut world = holding(&[asks("1", &[("用哪个？", false, &["甲", "乙"])])]);
    press_banner(&mut world, "乙");
    let sent = decided(&mut world).remove(0);
    assert_eq!((sent.verdict, sent.answers.get("用哪个？").map(String::as_str)), (Verdict::Answers, Some("乙")));
}

#[test]
fn several_answers_are_picked_or_typed_and_sent_together() {
    let mut world = holding(&[asks("1", &[("A?", true, &["一", "二"]), ("B?", false, &["是"])])]);
    click(&mut world, "二");
    click(&mut world, "一");
    assert!(decided(&mut world).is_empty());
    typed(&mut world, "type-1-1", "都不是");
    click(&mut world, "提交回答");
    let sent = decided(&mut world).remove(0);
    let answers: Vec<(&str, &str)> = sent.answers.iter().map(|(key, value)| (key.as_str(), value.as_str())).collect();
    assert_eq!(answers, [("A?", "一, 二"), ("B?", "都不是")]);
}

#[test]
fn the_next_card_takes_the_other_banner_and_says_how_many_more() {
    let mut world = holding(&[bash("1", "run 1"), bash("22", "run 2")]);
    assert_eq!(banner(&world).body, "run 1 · 还有 1 个");
    hand(&mut world, &[bash("22", "run 2")]);
    assert!(banner_in(&world, "approval").is_none());
    assert_eq!(banner_in(&world, "approval-next").map(|one| one.body), Some("run 2".to_owned()));
    hand(&mut world, &[]);
    assert!(banner_in(&world, "approval-next").is_none());
}

#[test]
fn several_full_cards_still_draw() {
    let cards: Vec<Approval> = ["1", "22", "333", "4444", "55555"]
        .iter()
        .map(|id| card(id, "Write", json!({ "file_path": "a.md", "content": "字".repeat(16_000) })))
        .collect();
    assert!(page_text(&mut holding(&cards)).contains("还有 2 个"));
}

#[test]
fn a_dismissed_banner_hands_the_card_back_and_brings_the_next() {
    let mut world = holding(&[bash("1", "run 1"), bash("22", "run 2")]);
    world.close_banner("approval", Closed::Dismissed);
    let sent = decided(&mut world);
    assert_eq!(sent.iter().map(|one| (one.id.as_str(), one.verdict)).collect::<Vec<_>>(), [("1", Verdict::HandBack)]);
    assert_eq!(banner_in(&world, "approval-next").map(|one| one.body), Some("run 2".to_owned()));
    world.close_banner("approval-next", Closed::HandedBack);
    assert_eq!(verdicts(&mut world), [Verdict::HandBack]);
    assert!(world.banners.is_empty());

    let mut world = holding(&[bash("1", "run 1")]);
    world.close_banner("approval", Closed::Withdrawn);
    assert!(decided(&mut world).is_empty());
}

#[test]
fn a_failure_keeps_the_card_with_words_or_drops_it() {
    let kept = [
        (code::NOT_USER, "刚才点的和卡上现在的对不上"),
        (code::CHANGED, "这条回答没有送出去"),
        (code::UNSUPPORTED, "这条回答没有送出去"),
        (fuyu_system_relay::code::AWAY, "终端这会儿没连上"),
    ];
    for (failure, words) in kept {
        let mut world = holding(&[bash("1", "ls")]);
        press_banner(&mut world, "允许");
        answer(&mut world, "1", Some(failure));
        assert!(page_text(&mut world).contains(words), "{failure}");
        assert!(labels(&world).contains(&"允许".to_owned()), "{failure}");
    }
    let mut world = holding(&[bash("1", "ls")]);
    press_banner(&mut world, "允许");
    answer(&mut world, "1", Some("settled"));
    assert!(banner_in(&world, "approval").is_none());
    let drawn = page_text(&mut world);
    assert!(drawn.contains("这条请求已经结束") && !drawn.contains("想运行 Bash"), "{drawn}");
}

#[test]
fn a_card_its_plugin_draws_itself_is_not_drawn_again() {
    let mut world = holding(&[bash("1", "ls").with_own_card(true)]);
    assert!(world.banners.is_empty());
    assert!(!page_text(&mut world).contains("想运行 Bash"));
}

#[test]
fn who_allowed_it_from_a_phone_is_said_on_the_computer() {
    let mut world = holding(&[bash("1", "ls")]);
    world.relay.tap(Some("One (AB-CD)"));
    let allow = Decide::new("1".into(), "digest-1".into(), Verdict::Allow);
    let call = world.begin(PHONE, "agents.approvals/v1", "decide", &allow);
    answer(&mut world, "1", None);
    assert!(world.ended(call).is_some_and(|result| result.is_ok()));
    let said = banner_in(&world, "jump").expect("a banner");
    assert_eq!(said.title, "「One (AB-CD)」允许了 Bash");
}
