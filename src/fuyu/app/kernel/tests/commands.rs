mod fake;

use app_kernel::{News, Why};
use fake::{World, lock, quiet};
use serde_json::json;

fn listed(world: &World) -> Vec<(String, Option<String>, bool)> {
    let all = world.kernel.commands().into_iter();
    all.map(|one| {
        let name = format!("{} {}", one.plugin, one.command.id);
        (name, one.key, one.holds_key)
    })
    .collect()
}

fn command(id: &str, key: &str) -> String {
    format!("[[commands]]\nid = \"{id}\"\nkey = \"{key}\"\ntitle = {{ zh = \"甲\", en = \"A\" }}\n")
}

fn on(name: &str, key: &str, holds: bool) -> (String, Option<String>, bool) {
    (name.to_owned(), Some(key.to_owned()), holds)
}

#[tokio::test(start_paused = true)]
async fn the_first_plugin_holds_a_key_until_the_user_says_otherwise() {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    world
        .install("@b/first", "quiet", &command("open", "Alt+Q"))
        .await;
    world
        .install("@a/second", "quiet", &command("ask", "alt+q"))
        .await;
    let (first, second) = ("@b/first open", "@a/second ask");
    assert_eq!(
        listed(&world),
        [on(first, "Alt+Q", true), on(second, "alt+q", false)]
    );
    world.kernel.prefer_key("@a/second", "ask").unwrap();
    assert!(world.kernel.prefer_key("@a/second", "none").is_err());
    assert!(
        world
            .kernel
            .set_key("@b/first", "open", Some("Alt"))
            .is_err()
    );
    let world = world.again().await;
    assert_eq!(
        listed(&world),
        [on(first, "Alt+Q", false), on(second, "alt+q", true)]
    );
    lock(&world.news).clear();
    world.kernel.turn_off("@a/second", Why::User).await.unwrap();
    assert_eq!(listed(&world), [on(first, "Alt+Q", true)]);
    assert!(
        lock(&world.news)
            .iter()
            .any(|news| matches!(news, News::Commands))
    );
    world
        .kernel
        .set_key("@b/first", "open", Some("F9"))
        .unwrap();
    assert_eq!(listed(&world), [on(first, "F9", true)]);
    world.kernel.uninstall("@b/first", false).await.unwrap();
    world
        .install("@b/first", "quiet", &command("open", "Alt+Q"))
        .await;
    assert_eq!(listed(&world), [on(first, "Alt+Q", true)]);
}

const PAGES: &str = "points = [\n  { kind = \"island.page/v2\", id = \"main\", title = { zh = \"甲\", en = \"A\" } },\n  { kind = \"island.page/v2\", id = \"more\", title = { zh = \"乙\", en = \"B\" } },\n]\ncommands = [\n  { id = \"open\", title = { zh = \"开\", en = \"Open\" }, opens_island = true, view = \"more\" },\n  { id = \"quiet\", title = { zh = \"静\", en = \"Quiet\" } },\n]\n";

fn opened(world: &World) -> Vec<(String, bool)> {
    let news = std::mem::take(&mut *lock(&world.news));
    news.iter()
        .filter_map(|news| match news {
            News::Open {
                plugin,
                page,
                by_user,
            } => Some((format!("{plugin}/{page}"), *by_user)),
            _ => None,
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn a_command_that_opens_the_island_says_which_page_first() {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    world.install("@a/pages", "quiet", PAGES).await;
    let _ = world.kernel.command("@a/pages", "quiet", None).await;
    assert_eq!(opened(&world), []);
    let _ = world.kernel.command("@a/pages", "open", None).await;
    assert_eq!(opened(&world), [("@a/pages/more".to_owned(), true)]);

    world.kernel.open_page("@a/pages", "", false).unwrap();
    assert_eq!(opened(&world), [("@a/pages/main".to_owned(), false)]);
    assert!(world.kernel.open_page("@a/pages", "none", true).is_err());
    world.kernel.turn_off("@a/pages", Why::User).await.unwrap();
    assert!(world.kernel.open_page("@a/pages", "main", true).is_err());
    assert_eq!(opened(&world), []);
}

#[tokio::test(start_paused = true)]
async fn a_key_given_to_the_program_itself_wins_over_a_plugin_and_is_remembered() {
    let own = || {
        let title = json!({ "zh": "开", "en": "Open" });
        vec![serde_json::from_value(json!({ "id": "open", "title": title })).unwrap()]
    };
    let world = World::new();
    world.fakes.script("quiet", quiet);
    world
        .install("@a/plugin", "quiet", &command("ask", "Alt+Q"))
        .await;
    world.kernel.set_own_commands("me", own());
    let ask = |holds| on("@a/plugin ask", "Alt+Q", holds);
    assert_eq!(
        listed(&world),
        [("me open".to_owned(), None, false), ask(true)]
    );
    lock(&world.news).clear();
    world.kernel.set_key("me", "open", Some("alt+q")).unwrap();
    let told = |news: &News| matches!(news, News::Commands);
    assert!(lock(&world.news).iter().any(told));
    let world = world.again().await;
    world.kernel.set_own_commands("me", own());
    assert_eq!(listed(&world), [on("me open", "alt+q", true), ask(false)]);
}
