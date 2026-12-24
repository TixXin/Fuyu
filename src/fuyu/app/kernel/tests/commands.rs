mod fake;

use app_kernel::{News, Why};
use fake::{World, lock, quiet};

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
