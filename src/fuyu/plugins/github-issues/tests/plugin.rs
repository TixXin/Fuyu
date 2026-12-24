use std::sync::Arc;

use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::{Node, Plugin, Point, Surface};
use fuyu_system_base::timer::{Due, FakeTimer, TimerV1};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_net::net::{Chunk, FakeNet, NetV1, Validators};
use github_issues::{ADD, BAR, Issues, LIST, NOTICE};
use serde_json::{Value, json};

const CARGO: &str = include_str!("../Cargo.toml");

struct World {
    net: Arc<FakeNet>,
    shell: Arc<FakeShellIntegration>,
}

impl World {
    fn new() -> Self {
        Self { net: Arc::default(), shell: Arc::default() }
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
            .serve::<TimerV1>(Arc::new(FakeTimer::default()))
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
    assert_eq!(saved, json!({"repos": ["Acme/Tool"], "sample": false}));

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
