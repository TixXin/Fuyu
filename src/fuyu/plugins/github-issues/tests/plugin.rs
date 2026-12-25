use std::collections::BTreeSet;
use std::sync::Arc;

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::api::Edit;
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{BadgeKind, Button, SendWhen};
use fuyu_plugin::{Closed, Node, Plugin, Point, Row, Surface, parse_texts};
use fuyu_system_base::timer::{Due, FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_net::net::{Chunk, FakeNet, NetV1, Validators};
use github_issues::{ADD, BAR, FILTER, Issues, LIST, NOTICE};
use serde_json::{Value, json};

const CARGO: &str = include_str!("../Cargo.toml");

struct World {
    net: Arc<FakeNet>,
    shell: Arc<FakeShellIntegration>,
    timer: Arc<FakeTimer>,
    island: Arc<FakeIsland>,
}

impl World {
    fn new() -> Self {
        Self { net: Arc::default(), shell: Arc::default(), timer: Arc::default(), island: Arc::default() }
    }

    fn says(&self, status: u16, body: Value) {
        self.says_with(status, "", &[], body);
    }

    fn says_with(&self, status: u16, url: &str, headers: &[(&str, &str)], body: Value) {
        let url = if url.is_empty() { "https://api.github.com/x".to_owned() } else { url.to_owned() };
        let headers = headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        let validators = Validators { etag: Some("v1".into()), last_modified: None };
        self.net.answer(vec![
            Chunk::Head { status, url, headers, not_modified: status == 304, validators },
            Chunk::Text { text: body.to_string() },
            Chunk::End { bytes: 0 },
        ]);
    }

    fn fake(&self) -> Fake<Issues> {
        Fake::<Issues>::new()
            .manifest(CARGO)
            .at(1_800_000_000_000)
            .serve::<NetV1>(self.net.clone())
            .serve::<ShellIntegrationV1>(self.shell.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<IslandV1>(self.island.clone())
    }

    fn urls(&self) -> Vec<String> {
        self.net.asked().into_iter().map(|request| request.url).collect()
    }
}

fn issue(number: u64, title: &str) -> Value {
    json!({"number": number, "title": title, "html_url": format!("https://github.com/a/b/issues/{number}"),
        "updated_at": "2026-12-01T00:00:00Z", "comments": 2, "user": {"login": "lin"}})
}

fn pulls(count: u64) -> Value {
    Value::Array((0..count).map(|n| json!({"number": 1000 + n, "title": "pr", "pull_request": {}})).collect())
}

fn page() -> Surface {
    Surface::page("main")
}

fn lines(fake: &mut Fake<Issues>) -> Vec<String> {
    fake.row_texts(&page(), LIST, 0, 60)
}

#[test]
fn the_sample_repository_is_fetched_listed_and_opened() {
    assert_texts(Issues::TEXT);
    let world = World::new();
    world.says(200, json!([issue(7, "岛不展开"), issue(3, "图标糊")]));
    let mut fake = world.fake().start();
    assert!(world.urls()[0].starts_with("https://api.github.com/repos/TixXin/fuyu/issues?state=open&sort=updated"));
    let request = &world.net.asked()[0];
    assert!(request.headers.iter().any(|(name, value)| name == "User-Agent" && value == "Fuyu-GitHub-Issues"));
    assert_eq!(request.total_timeout_ms, 15_000);
    let shown = lines(&mut fake);
    assert!(shown.contains(&"岛不展开".to_owned()) && shown.contains(&"#3".to_owned()), "{shown:?}");
    assert!(fake.texts(&page()).contains(&"2 条未关闭".to_owned()));
    fake.tap(&page(), "TixXin/fuyu#7");
    assert_eq!(world.shell.opened(), ["https://github.com/a/b/issues/7"]);
    assert!(fake.trail(BAR).is_none());
}

fn heads(fake: &mut Fake<Issues>) -> Vec<(String, Option<String>)> {
    let Node::Stack(column) = fake.render(&page()) else { panic!("the page is a column") };
    let groups = column.children.into_iter().find_map(|node| if let Node::List(list) = node { Some(list.groups) } else { None });
    groups.expect("a list").into_iter().map(|group| (group.title, group.badge)).collect()
}

#[test]
fn a_group_head_is_the_repository_with_the_count_beside_it() {
    let head = |badge: &str| [("TixXin/fuyu".to_owned(), Some(badge.to_owned()))];
    let world = World::new();
    world.says(200, json!([issue(7, "a"), issue(3, "b")]));
    let mut fake = world.fake().start();
    assert_eq!(heads(&mut fake), head("2"));

    world.says(200, Value::Array((1..=50).map(|n| issue(n, "many")).collect()));
    fake.command("refresh");
    assert_eq!(heads(&mut fake), head("50+"));

    world.says(404, json!({"message": "Not Found"}));
    fake.command("refresh");
    assert_eq!(heads(&mut fake), head(""));
}

#[test]
fn a_failed_refresh_keeps_the_list_and_only_newer_numbers_are_announced() {
    let world = World::new();
    world.says(200, json!([issue(7, "a")]));
    let mut fake = world.fake().setting("notifyNew", true).setting("showInBar", true).start();
    assert!(fake.banner(NOTICE).is_none());
    assert_eq!(fake.trail(BAR).unwrap().text, "1");

    world.says(500, json!({"message": "boom"}));
    fake.command("refresh");
    let shown = lines(&mut fake);
    assert!(shown.contains(&"加载失败：boom".to_owned()) && shown.contains(&"a".to_owned()), "{shown:?}");

    world.says(200, json!([issue(7, "a, edited"), issue(9, "fresh")]));
    let due = Due { id: "refresh".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
    fake.emit(TimerV1::due(), &due);
    assert_eq!(fake.banner(NOTICE).unwrap().body, "#9 fresh");
    assert_eq!(world.net.asked()[2].unless.etag.as_deref(), Some("v1"));

    world.says(304, json!(null));
    fake.command("refresh");
    assert!(lines(&mut fake).contains(&"fresh".to_owned()));
}

#[test]
fn a_missing_repository_loses_its_list_and_a_spent_budget_stops_asking() {
    let world = World::new();
    world.says(200, json!([issue(1, "a")]));
    let mut fake = world.fake().start();
    world.says(404, json!({"message": "Not Found"}));
    fake.command("refresh");
    let shown = lines(&mut fake);
    assert!(shown.contains(&"找不到这个仓库，或它是私有仓库".to_owned()) && !shown.contains(&"a".to_owned()), "{shown:?}");

    world.says_with(403, "", &[("X-RateLimit-Remaining", "0"), ("X-RateLimit-Reset", "1800000600")], json!({}));
    fake.command("refresh");
    assert!(world.net.asked()[2].unless.etag.is_none());
    fake.command("refresh");
    assert_eq!(world.urls().len(), 3);
    assert!(lines(&mut fake).iter().any(|line| line.contains("额度用完")));
    fake.pass(601_000);
    world.says(200, json!([issue(2, "b")]));
    fake.command("refresh");
    assert!(lines(&mut fake).contains(&"b".to_owned()));
}

#[test]
fn adding_a_repository_replaces_the_sample_and_uses_github_spelling() {
    let world = World::new();
    world.says(200, json!([]));
    let mut fake = world.fake().start();
    assert!(lines(&mut fake).contains(&"没有未关闭的 issue".to_owned()));

    fake.submit(&page(), ADD, "not a repo");
    assert!(fake.texts(&page()).iter().any(|line| line.starts_with("格式是")));
    world.says(200, json!({"full_name": "Acme/Tool"}));
    world.says(200, json!([issue(4, "x")]));
    fake.submit(&page(), ADD, "github.com/acme/tool");
    assert_eq!(world.urls()[1], "https://api.github.com/repos/acme/tool");
    assert!(world.urls()[2].contains("/repos/Acme/Tool/issues?"));
    let saved: Value = fake.saved().unwrap().clone();
    assert_eq!(saved, json!({"repos": ["Acme/Tool"], "sample": false, "imported": false}));

    let settings = Surface::new(Point::Settings, "repos");
    fake.submit(&settings, ADD, "acme/TOOL");
    assert!(fake.texts(&settings).contains(&"这个仓库已经在列表里了。".to_owned()));
    fake.click(&settings, "删除 Acme/Tool");
    assert!(fake.texts(&page()).contains(&"还没有关注的仓库。".to_owned()));
}

#[test]
fn a_renamed_repository_follows_the_new_name() {
    let world = World::new();
    let moved = json!([{"number": 1, "title": "a", "repository_url": "https://api.github.com/repos/TixXin/island"}]);
    world.says_with(200, "https://api.github.com/repositories/1/issues", &[], moved);
    let mut fake = world.fake().start();
    assert_eq!(fake.saved().unwrap()["repos"], json!(["TixXin/island"]));
    assert!(lines(&mut fake).contains(&"a".to_owned()));
}

#[test]
fn a_page_full_of_pull_requests_is_looked_past_and_then_refetched_without_the_tag() {
    let world = World::new();
    world.says(200, pulls(50));
    world.says(200, json!([issue(5, "behind the pulls")]));
    let mut fake = world.fake().start();
    assert!(world.urls()[1].ends_with("&page=2"));
    assert!(lines(&mut fake).contains(&"behind the pulls".to_owned()));
    world.says(200, json!([]));
    fake.command("refresh");
    assert!(world.net.asked()[2].unless.etag.is_none());
}

#[test]
fn changing_the_sort_refetches_from_scratch_and_long_groups_fold() {
    let world = World::new();
    world.says(200, Value::Array((1..=12).map(|n| issue(n, &format!("n{n}"))).collect()));
    let mut fake = world.fake().start();
    assert_eq!(fake.rows(&page(), LIST, 0, 60).len(), 11);
    fake.tap(&page(), "TixXin/fuyu!more");
    assert_eq!(fake.rows(&page(), LIST, 0, 60).len(), 13);

    world.says(200, json!([issue(30, "newer but just re-sorted")]));
    fake.change_settings([("sort".to_owned(), json!("created")), ("notifyNew".to_owned(), json!(true))].into());
    assert!(world.urls()[1].contains("sort=created"));
    assert!(world.net.asked()[1].unless.etag.is_none());
    assert!(fake.banner(NOTICE).is_none());
}

#[test]
fn offline_shows_the_reason_and_the_page_still_works() {
    let world = World::new();
    let mut fake = world.fake().locale("en").start();
    assert!(lines(&mut fake).contains(&"Couldn't load: offline".to_owned()));
    fake.command("refresh");
    assert_eq!(world.urls().len(), 2);
}

fn settings_page() -> Surface {
    Surface::new(Point::Settings, "repos")
}

fn pr(number: u64, title: &str) -> Value {
    json!({"number": number, "title": title, "html_url": format!("https://github.com/a/b/pull/{number}"),
        "updated_at": "2026-12-01T00:00:00Z", "comments": 1, "user": {"login": "lin"}, "pull_request": {}})
}

fn has_cjk(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(ch, '\u{3000}'..='\u{303F}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{FF00}'..='\u{FFEF}')
    })
}

fn collect_button(button: &Button, out: &mut Vec<String>) {
    if !button.label.is_empty() {
        out.push(button.label.clone());
    }
    if !button.name.is_empty() {
        out.push(button.name.clone());
    }
}

fn collect_row(row: &Row, out: &mut Vec<String>) {
    let title: String = row.title.iter().map(|span| span.text.as_str()).collect();
    if !title.is_empty() {
        out.push(title);
    }
    if let Some(lead) = &row.lead {
        collect_node(lead, out);
    }
    for node in &row.meta {
        collect_node(node, out);
    }
    if let Some(extra) = &row.extra {
        collect_node(extra, out);
    }
    for node in &row.trail {
        collect_node(node, out);
    }
    for button in &row.buttons {
        collect_button(button, out);
    }
    for node in &row.children {
        collect_node(node, out);
    }
}

fn collect_node(node: &Node, out: &mut Vec<String>) {
    match node {
        Node::Stack(stack) => {
            if !stack.title.is_empty() {
                out.push(stack.title.clone());
            }
            if !stack.name.is_empty() {
                out.push(stack.name.clone());
            }
            for child in &stack.children {
                collect_node(child, out);
            }
        }
        Node::Text(text) => {
            let plain = text.plain();
            if !plain.is_empty() {
                out.push(plain);
            }
        }
        Node::Button(button) => collect_button(button, out),
        Node::Badge(badge) => {
            if let BadgeKind::Text(words) = &badge.kind {
                out.push(words.clone());
            }
        }
        Node::Input(input) => {
            if !input.name.is_empty() {
                out.push(input.name.clone());
            }
            if !input.placeholder.is_empty() {
                out.push(input.placeholder.clone());
            }
            if !input.value.is_empty() {
                out.push(input.value.clone());
            }
        }
        Node::Empty(empty) => {
            if !empty.title.is_empty() {
                out.push(empty.title.clone());
            }
            if !empty.hint.is_empty() {
                out.push(empty.hint.clone());
            }
            if let Some(action) = &empty.action {
                collect_button(action, out);
            }
        }
        Node::List(list) => {
            if !list.name.is_empty() {
                out.push(list.name.clone());
            }
            for group in &list.groups {
                out.push(group.title.clone());
                if let Some(badge) = &group.badge
                    && !badge.is_empty()
                {
                    out.push(badge.clone());
                }
            }
            for row in &list.rows {
                collect_row(row, out);
            }
            if let Some(empty) = &list.empty {
                collect_node(empty, out);
            }
        }
        _ => {}
    }
}

fn assert_english(strings: &[String], keys: &BTreeSet<String>, label: &str) {
    assert!(!strings.is_empty(), "{label}: no strings collected");
    for words in strings {
        assert!(!has_cjk(words), "{label}: unexpected CJK in {words:?}");
        assert!(!keys.contains(words), "{label}: raw i18n key leaked: {words:?}");
        for placeholder in ["{n}", "{repo}", "{why}"] {
            assert!(!words.contains(placeholder), "{label}: unexpanded placeholder in {words:?}");
        }
    }
}

fn check_accessible(node: &Node, icon_buttons: &mut usize) {
    match node {
        Node::Stack(stack) => {
            for child in &stack.children {
                check_accessible(child, icon_buttons);
            }
        }
        Node::Button(button) => {
            if button.label.is_empty() {
                assert!(!button.name.is_empty(), "icon-only button missing accessible name: {button:?}");
                *icon_buttons += 1;
            }
        }
        Node::Input(input) => {
            assert!(!input.name.is_empty(), "input {} missing accessible name", input.key);
        }
        Node::Empty(empty) => {
            if let Some(action) = &empty.action
                && action.label.is_empty()
            {
                assert!(!action.name.is_empty(), "empty action icon button missing accessible name");
                *icon_buttons += 1;
            }
        }
        Node::List(list) => {
            assert!(!list.name.is_empty(), "list {} missing accessible name", list.id);
            for row in &list.rows {
                check_accessible_row(row, icon_buttons);
            }
            if let Some(empty) = &list.empty {
                check_accessible(empty, icon_buttons);
            }
        }
        _ => {}
    }
}

fn check_accessible_row(row: &Row, icon_buttons: &mut usize) {
    if !row.on.is_empty() {
        assert!(row.title.iter().any(|span| !span.text.is_empty()), "clickable row {} missing title", row.id);
    }
    for node in &row.trail {
        check_accessible(node, icon_buttons);
    }
    for button in &row.buttons {
        if button.label.is_empty() {
            assert!(!button.name.is_empty(), "row icon button missing accessible name");
            *icon_buttons += 1;
        }
    }
}

#[test]
fn empty_and_sample_states_show_setup_prompt_and_open_settings() {
    let world = World::new();
    world.says(200, json!([issue(1, "示例问题")]));
    let mut fake = world.fake().start();

    let texts = fake.texts(&page());
    assert!(texts.iter().any(|words| words.contains("示例仓库")), "{texts:?}");
    fake.click(&page(), "更换仓库");
    fake.click(&page(), "管理仓库与设置");
    assert_eq!(world.island.settings_asked(), ["", ""]);

    fake.click(&settings_page(), "删除 TixXin/fuyu");
    let tree = fake.render(&page());
    let Node::Stack(column) = &tree else { panic!("expected column") };
    let empty = column.children.iter().find_map(|node| if let Node::Empty(empty) = node { Some(empty) } else { None });
    let empty = empty.expect("empty state node when no repos");
    assert_eq!(empty.title, "还没有关注的仓库。");
    assert_eq!(empty.hint, "添加要关注的仓库");
    assert_eq!(empty.action.as_ref().map(|button| button.label.as_str()), Some("去设置里添加"));

    fake.click(&page(), "去设置里添加");
    assert_eq!(world.island.settings_asked(), ["", "", ""]);

    world.says(200, json!([issue(2, "恢复")]));
    fake.click(&page(), "载入示例");
    assert!(lines(&mut fake).contains(&"恢复".to_owned()));
}

#[test]
fn timer_registers_updates_cancels_and_refreshes_on_due() {
    let world = World::new();
    world.says(200, json!([issue(1, "a")]));
    let mut fake = world.fake().start();
    assert_eq!(world.timer.set_ids(), ["refresh"]);
    assert_eq!(world.timer.set_for("refresh"), Some(15 * 60_000));

    fake.change_settings([("refreshMinutes".to_owned(), json!(30))].into());
    assert_eq!(world.timer.set_for("refresh"), Some(30 * 60_000));

    let ignored = Due { id: "other".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
    fake.emit(TimerV1::due(), &ignored);
    assert_eq!(world.urls().len(), 1);

    world.says(200, json!([issue(2, "after sleep")]));
    let after_sleep = Due { id: "refresh".into(), seq: 2, due_ms: 1_800_000_900_000, fired_ms: 1_800_005_000_000, missed: false };
    assert_eq!(fake.emit(TimerV1::due(), &after_sleep), 1);
    assert_eq!(world.urls().len(), 2);
    assert!(lines(&mut fake).contains(&"after sleep".to_owned()));

    fake.click(&settings_page(), "删除 TixXin/fuyu");
    assert!(world.timer.set_ids().is_empty());

    world.says(200, json!([issue(3, "back")]));
    fake.click(&page(), "载入示例");
    assert_eq!(world.timer.set_ids(), ["refresh"]);
    assert_eq!(world.timer.set_for("refresh"), Some(30 * 60_000));
}

#[test]
fn clearing_repos_disabling_options_and_restarting_withdraw_timer_banner_and_bar() {
    let world = World::new();
    world.says(200, json!([issue(1, "a")]));
    let mut fake = world.fake().setting("notifyNew", true).setting("showInBar", true).start();
    assert_eq!(world.timer.set_ids(), ["refresh"]);
    assert_eq!(fake.trail(BAR).unwrap().text, "1");
    assert!(fake.banner(NOTICE).is_none());

    world.says(200, json!([issue(1, "a"), issue(2, "fresh")]));
    fake.command("refresh");
    assert_eq!(fake.trail(BAR).unwrap().text, "2");
    assert_eq!(fake.banner(NOTICE).unwrap().body, "#2 fresh");

    fake.change_settings([("showInBar".to_owned(), json!(false))].into());
    assert!(fake.trail(BAR).is_none());
    fake.change_settings([("notifyNew".to_owned(), json!(false))].into());
    assert!(fake.banner(NOTICE).is_none());

    fake.change_settings([("showInBar".to_owned(), json!(true)), ("notifyNew".to_owned(), json!(true))].into());
    world.says(200, json!([issue(3, "third")]));
    fake.command("refresh");
    assert_eq!(fake.trail(BAR).unwrap().text, "1");
    assert_eq!(fake.banner(NOTICE).unwrap().body, "#3 third");

    fake.click(&settings_page(), "删除 TixXin/fuyu");
    assert!(world.timer.set_ids().is_empty());
    assert!(fake.trail(BAR).is_none());
    assert!(fake.banner(NOTICE).is_none());

    let saved = fake.stop();
    let restarted_world = World::new();
    let restarted = restarted_world.fake().state(saved).setting("showInBar", true).setting("notifyNew", true).start();
    assert!(restarted_world.timer.set_ids().is_empty());
    assert!(restarted.trail(BAR).is_none());
    assert!(restarted.banner(NOTICE).is_none());

    let dismiss_world = World::new();
    dismiss_world.says(200, json!([issue(1, "a")]));
    let mut dismissing = dismiss_world.fake().setting("notifyNew", true).start();
    dismiss_world.says(200, json!([issue(2, "b")]));
    dismissing.command("refresh");
    assert!(dismissing.banner(NOTICE).is_some());
    dismissing.close_banner(NOTICE, Closed::Dismissed);
    dismissing.change_settings([("notifyNew".to_owned(), json!(false))].into());
    assert!(dismissing.banner(NOTICE).is_none());
}

#[test]
fn tapping_an_issue_or_pull_request_opens_it_via_shell_integration() {
    let world = World::new();
    let non_http = json!({"number": 13, "title": "local", "html_url": "file:///C:/Windows/win.ini"});
    world.says(200, json!([issue(7, "bug"), pr(12, "fix"), non_http]));
    let mut fake = world.fake().setting("includePulls", true).start();

    fake.tap(&page(), "TixXin/fuyu#7");
    fake.tap(&page(), "TixXin/fuyu#12");
    fake.tap(&page(), "TixXin/fuyu#13");
    assert_eq!(world.shell.opened(), ["https://github.com/a/b/issues/7", "https://github.com/a/b/pull/12"]);
}

#[test]
fn english_locale_has_no_chinese_or_raw_keys_across_states() {
    assert_texts(Issues::TEXT);
    let keys: BTreeSet<String> = parse_texts(Issues::TEXT.en).expect("en texts").into_keys().collect();
    let check_surface = |fake: &mut Fake<Issues>, surface: &Surface, list_id: Option<&str>, label: &str| {
        let mut collected = Vec::new();
        let tree = fake.render(surface);
        collect_node(&tree, &mut collected);
        if let Some(id) = list_id {
            for row in fake.rows(surface, id, 0, 60) {
                collect_row(&row, &mut collected);
            }
        }
        assert_english(&collected, &keys, label);
    };

    let world = World::new();
    let mut items: Vec<Value> = (1..=11).map(|n| issue(n, &format!("issue {n}"))).collect();
    items.push(pr(12, "pull 12"));
    world.says(200, Value::Array(items));
    let mut fake = world
        .fake()
        .locale("en")
        .setting("includePulls", true)
        .setting("showAuthor", true)
        .setting("showInBar", true)
        .setting("notifyNew", true)
        .start();
    check_surface(&mut fake, &page(), Some(LIST), "en sample loaded");
    let trail = fake.trail(BAR).expect("bar");
    assert_english(&[trail.name, trail.text], &keys, "en bar");

    fake.tap(&page(), "TixXin/fuyu!more");
    check_surface(&mut fake, &page(), Some(LIST), "en expanded");

    fake.type_into(&page(), FILTER, "zzz-no-match");
    check_surface(&mut fake, &page(), Some(LIST), "en unmatched filter");
    fake.type_into(&page(), FILTER, "");

    world.says(200, json!([issue(20, "brand new")]));
    fake.command("refresh");
    let banner = fake.banner(NOTICE).expect("banner");
    assert_english(&[banner.title, banner.body], &keys, "en banner");

    world.says(404, json!({"message": "Not Found"}));
    fake.command("refresh");
    check_surface(&mut fake, &page(), Some(LIST), "en 404");

    world.says_with(403, "", &[("X-RateLimit-Remaining", "0"), ("X-RateLimit-Reset", "1800000600")], json!({}));
    fake.command("refresh");
    check_surface(&mut fake, &page(), Some(LIST), "en rate limit");

    fake.pass(601_000);
    world.says(200, json!([]));
    fake.command("refresh");
    check_surface(&mut fake, &page(), Some(LIST), "en no open issues");

    fake.submit(&page(), ADD, "bad input");
    check_surface(&mut fake, &page(), Some(LIST), "en format error");

    check_surface(&mut fake, &settings_page(), Some("repos"), "en settings with repo");
    fake.click(&settings_page(), "Remove TixXin/fuyu");
    check_surface(&mut fake, &page(), None, "en empty main page");
    check_surface(&mut fake, &settings_page(), None, "en empty settings page");
}

#[test]
fn icon_only_buttons_have_accessible_names_and_keyboard_flow_works() {
    for locale in ["zh-CN", "en"] {
        let world = World::new();
        world.says(200, Value::Array((1..=12).map(|n| issue(n, &format!("issue-{n}"))).collect()));
        let mut fake = world.fake().locale(locale).start();

        let tree = fake.render(&page());
        let rows = fake.rows(&page(), LIST, 0, 60);
        let mut main_icons = 0;
        check_accessible(&tree, &mut main_icons);
        rows.iter().for_each(|row| check_accessible_row(row, &mut main_icons));
        assert!(main_icons >= 2, "{locale}: expected refresh and settings icon buttons, found {main_icons}");

        let Node::Stack(column) = &tree else { panic!("expected column") };
        let filter = column.children.iter().find_map(|node| match node {
            Node::Stack(row) => row.children.iter().find_map(|child| match child {
                Node::Input(input) if input.key == FILTER => Some(input),
                _ => None,
            }),
            _ => None,
        });
        assert_eq!(filter.expect("filter input").send, SendWhen::Every);
        let list = column.children.iter().find_map(|node| if let Node::List(list) = node { Some(list) } else { None });
        assert_eq!(list.expect("issues list").keys_from.as_deref(), Some(FILTER));

        let settings_tree = fake.render(&settings_page());
        let mut settings_icons = 0;
        check_accessible(&settings_tree, &mut settings_icons);
        assert!(settings_icons >= 1, "{locale}: expected remove icon button, found {settings_icons}");
    }

    let world = World::new();
    let mut fake = world.fake().start();
    world.says(200, json!({"full_name": "Acme/Tool"}));
    world.says(200, Value::Array((1..=12).map(|n| issue(n, &format!("task-{n}"))).collect()));
    fake.type_into(&page(), ADD, "acme/tool");
    fake.click(&page(), "添加");
    assert_eq!(fake.take_edits(), [(page(), ADD.to_owned(), Edit::Clear)]);

    fake.type_into(&page(), FILTER, "task-11");
    fake.tap(&page(), "Acme/Tool#11");
    assert_eq!(world.shell.opened(), ["https://github.com/a/b/issues/11"]);

    world.says(200, json!([issue(20, "after command")]));
    fake.command("refresh");
    fake.type_into(&page(), FILTER, "");
    assert!(lines(&mut fake).contains(&"after command".to_owned()));
}

#[test]
fn every_surface_passes_the_shared_screen_checks() {
    for locale in LOCALES {
        let world = World::new();
        world.says(200, Value::Array((1..=12).map(|n| issue(n, &format!("issue-{n}"))).collect()));
        let mut fake = world.fake().locale(locale).setting("notifyNew", true).setting("showInBar", true).start();
        fake.audit(&page());
        fake.audit(&settings_page());
        fake.audit(&Surface::new(Point::Collapsed, BAR));

        world.says(200, json!([issue(13, "fresh")]));
        fake.emit(TimerV1::due(), &Due { id: "refresh".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false });
        fake.audit(&Surface::new(Point::Banner, NOTICE));

        let mut empty = World::new().fake().locale(locale).start();
        empty.audit(&page());
    }
}

#[test]
fn the_old_repositories_and_changed_settings_come_over_once() {
    let world = World::new();
    world.says(200, json!([]));
    let fs = Arc::new(FakeFs::default());
    fs.put(
        "C:/old/plugins-v3/data/@fuyu/github-issues/config.json",
        json!({
            "repos": ["rust-lang/rust", "Rust-Lang/Rust", "not a repo"],
            "perRepo": 20,
            "sort": "updated",
            "labels": " bug ,bug, help wanted",
            "showComments": false,
            "showAuthor": false,
            "refreshMinutes": 45,
        })
        .to_string(),
    );
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home("C:/old");
    let _fake = world.fake().serve::<FsV1>(fs).serve::<LegacyV1>(legacy.clone()).start();
    assert!(
        world.urls().iter().any(|url| url.contains("/repos/rust-lang/rust/")),
        "{:?}",
        world.urls()
    );
    assert_eq!(
        legacy.carried(),
        [
            ("labels".to_owned(), json!("bug, help wanted")),
            ("perRepo".to_owned(), json!(20)),
            ("refreshMinutes".to_owned(), json!(60)),
            ("showComments".to_owned(), json!(false)),
        ]
        .into()
    );
}
