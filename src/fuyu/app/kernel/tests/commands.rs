mod fake;

use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use app_kernel::{KernelRef, News, Patience, Why};
use fake::{World, lock, plain, quiet};
use fuyu_api::{BoxFuture, Caller, Failure, Inbound, Surface, UserAct, service};
use serde_json::json;
use tokio::{
    sync::Notify,
    time::{advance, sleep, timeout},
};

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

const PAGES: &str = "points = [\n  { kind = \"island.page/v2\", id = \"main\", title = { zh = \"甲\", en = \"A\" } },\n  { kind = \"island.page/v2\", id = \"more\", title = { zh = \"乙\", en = \"B\" } },\n]\ncommands = [\n  { id = \"open\", title = { zh = \"开\", en = \"Open\" }, opens_island = true, view = \"more\" },\n  { id = \"quiet\", title = { zh = \"静\", en = \"Quiet\" }, accepts = [\"files\"] },\n]\n";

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

service! {
    trait Relay as RelayV1 = "relay/v1" {
        async fn run(String) -> ();
        async fn files(String) -> ();
        async fn page(u64) -> bool;
        async fn user(()) -> bool;
    }
}

struct Forward(KernelRef);

impl Relay for Forward {
    fn run(&self, caller: Caller, plugin: String) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            tokio::task::yield_now().await;
            self.0.upgrade().unwrap().command_from(&plugin, "quiet", caller).await
        })
    }

    fn files(&self, caller: Caller, plugin: String) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            let kernel = self.0.upgrade().unwrap();
            let package = |id: &str| {
                let found = kernel.receiver_packages().find(|p| &*p.id == id).unwrap();
                Arc::downgrade(&found)
            };
            let source = package(caller.plugin().unwrap());
            kernel.dispatch(
                (&plugin, package(&plugin)), "quiet", "files", json!({"files": ["example.txt"]}),
                (caller, Some(source)), || Ok(()),
            ).await
        })
    }

    fn page(&self, caller: Caller, wait: u64) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(async move {
            let kernel = self.0.upgrade().unwrap();
            if wait > 0 {
                sleep(Duration::from_millis(wait)).await;
            }
            kernel.open_page(caller.plugin().unwrap(), "main", caller.by_user)?;
            kernel.service::<RelayV1>().user(caller, ()).await
        })
    }

    fn user(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<bool, Failure>> {
        Box::pin(async move { Ok(caller.by_user) })
    }
}

fn relay(world: &World) {
    world.kernel.system("relay", |_| {}, |ctx| {
        ctx.provide::<RelayV1>(Arc::new(Forward(world.kernel.downgrade())));
        Ok(())
    }).unwrap();
}

#[tokio::test(start_paused = true)]
async fn forwarding_between_runtimes_keeps_the_first_press_through_two_commands() {
    let (a, b, c) = ("@a/start", "@b/second", "@c/third");
    for (node_first, method) in [(false, "run"), (true, "run"), (false, "files"), (true, "files")] {
        let world = World::new();
        relay(&world);
        world.fakes.node.store(true, Ordering::SeqCst);
        let replied = Arc::new(Notify::new());
        let signal = replied.clone();
        world.fakes.script("relay", move || {
            let signal = signal.clone();
            let mut during = None;
            plain(&[], move |message, out| {
                match message {
                    Inbound::Act { seq, .. } => {
                        during = Some(*seq);
                        signal.notify_one();
                    }
                    Inbound::Command { id, .. } => {
                        during = Some(*id);
                        out.done(*id, json!(null));
                    }
                    Inbound::Drive { name, .. } => {
                        match name.as_str() {
                            "page" => out.call("relay/v1", "page", json!(0), during),
                            "background" => out.call("relay/v1", "page", json!(0), None),
                            _ => out.call("relay/v1", method, json!(name), during),
                        };
                    }
                    Inbound::Done { .. } => signal.notify_one(),
                    _ => {}
                }
                Ok(())
            })
        });
        for (plugin, node) in [(a, node_first), (b, !node_first), (c, node_first)] {
            if node {
                let manifest = format!("runtime = \"node\"\n{PAGES}");
                let folder = world.package(plugin, "1.0.0", "relay", &manifest);
                std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
                world.kernel.install(folder, false, Patience::User).await.unwrap();
            } else {
                world.install(plugin, "relay", PAGES).await;
            }
            world.up(plugin).await;
        }
        let reply = || timeout(Duration::from_secs(1), replied.notified());
        let send = |plugin, name: &str| {
            world.kernel.drive(plugin, name.to_owned(), 0.0, true);
            reply()
        };
        world.kernel.press(a, Surface::page("main"), UserAct::default(), "here".into());
        reply().await.unwrap();
        advance(Duration::from_millis(9500)).await;
        send(a, b).await.unwrap();
        advance(Duration::from_millis(200)).await;
        send(b, c).await.unwrap();
        advance(Duration::from_millis(300)).await;
        send(c, "page").await.unwrap();
        send(b, "background").await.unwrap();
        advance(Duration::from_millis(300)).await;
        send(b, "page").await.unwrap();
        send(c, "page").await.unwrap();
        assert_eq!(opened(&world), [
            (format!("{c}/main"), true),
            (format!("{b}/main"), false),
            (format!("{b}/main"), false),
            (format!("{c}/main"), false),
        ]);
        world.kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn overlapping_requests_recheck_their_own_press_before_opening_and_calling_another_service() {
    let world = World::new();
    relay(&world);
    world.fakes.script("quiet", quiet);
    world.install("@a/pages", "quiet", PAGES).await;
    world.install("@b/pages", "quiet", PAGES).await;
    let api = world.kernel.service::<RelayV1>();
    let press = |id: &str| Caller::of(&Arc::from(id)).with_by_user(true);
    let (first, (second, other)) = tokio::join!(
        api.page(press("@a/pages"), 10300),
        async {
            sleep(Duration::from_millis(9500)).await;
            tokio::join!(api.page(press("@a/pages"), 1000), api.page(press("@b/pages"), 1200))
        },
    );
    assert!(!first.unwrap());
    assert!(second.unwrap());
    assert!(other.unwrap());
    assert_eq!(opened(&world), [
        ("@a/pages/main".to_owned(), false),
        ("@a/pages/main".to_owned(), true),
        ("@b/pages/main".to_owned(), true),
    ]);
    world.kernel.close().await;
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

#[tokio::test(start_paused = true)]
async fn links_and_files_go_to_the_first_installed_enabled_plugin_and_skip_packages() {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    let first = r#"
[[commands]]
id = "import"
title = { zh = "导", en = "Import" }
opens_links = ["action/import/"]
opens_files = [".fuyuaction", ".fuyu-action.json", ".fuyu", ".fuyuplug"]
"#;
    let second = r#"
[[commands]]
id = "also"
title = { zh = "也导", en = "Also" }
opens_links = ["ACTION/IMPORT", "other/go"]
opens_files = [".fuyuaction", ".note"]
"#;
    world.install("@b/first", "quiet", first).await;
    world.install("@a/second", "quiet", second).await;

    let hit = |plugin: &str, id: &str| Some((std::sync::Arc::from(plugin), id.to_owned()));
    assert_eq!(world.kernel.command_for_link("fuyu://action/import?d=abc"), hit("@b/first", "import"));
    assert_eq!(world.kernel.command_for_link("FUYU://ACTION/IMPORT/?from=web&d=abc#section"), hit("@b/first", "import"));
    assert_eq!(world.kernel.command_for_link("fuyu://action/import#hash?ignored=1"), hit("@b/first", "import"));
    assert_eq!(world.kernel.command_for_link("fuyu://other/go"), hit("@a/second", "also"));
    assert_eq!(world.kernel.command_for_link("fuyu://action/import/extra?d=abc"), None);
    assert_eq!(world.kernel.command_for_link("fuyu://action"), None);
    assert_eq!(world.kernel.command_for_link("https://action/import?d=abc"), None);
    assert_eq!(world.kernel.command_for_link("fuyu://"), None);

    assert_eq!(world.kernel.commands_for_file("demo.fuyuaction"), [
        (std::sync::Arc::from("@b/first"), "import".to_owned()),
        (std::sync::Arc::from("@a/second"), "also".to_owned()),
    ]);
    assert_eq!(world.kernel.command_for_file("C:/dir/DEMO.FUYU-ACTION.JSON"), hit("@b/first", "import"));
    assert_eq!(world.kernel.command_for_file("memo.NOTE"), hit("@a/second", "also"));
    assert_eq!(world.kernel.command_for_file("plugin.fuyu"), None);
    assert_eq!(world.kernel.command_for_file("plugin.FUYUPLUG"), None);
    assert_eq!(world.kernel.command_for_file(".fuyuaction"), None);
    assert_eq!(world.kernel.command_for_file("plain.json"), None);

    world.kernel.turn_off("@b/first", Why::User).await.unwrap();
    assert_eq!(world.kernel.command_for_link("fuyu://action/import?d=abc"), hit("@a/second", "also"));
    assert_eq!(world.kernel.command_for_file("demo.fuyuaction"), hit("@a/second", "also"));
    assert_eq!(world.kernel.command_for_file("demo.fuyu-action.json"), None);

    world.kernel.turn_off("@a/second", Why::User).await.unwrap();
    assert_eq!(world.kernel.command_for_link("fuyu://action/import?d=abc"), None);
    assert_eq!(world.kernel.command_for_file("demo.fuyuaction"), None);
}

#[tokio::test(start_paused = true)]
async fn bad_opens_links_or_opens_files_cannot_be_installed() {
    let world = World::new();
    let dir = world.home.path().join("bad-pkg");
    std::fs::create_dir_all(&dir).unwrap();
    let bad = "id = \"@a/bad\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\nicon = \"i.svg\"\ntitle = { zh = \"坏\", en = \"Bad\" }\nsummary = { zh = \"坏\", en = \"Bad\" }\ncommands = [{ id = \"go\", title = { zh = \"走\", en = \"Go\" }, opens_links = [\"a?b=1\"], opens_files = [\"nodot\"] }]\n";
    std::fs::write(dir.join("plugin.toml"), bad).unwrap();
    std::fs::write(dir.join("plugin.wasm"), "x").unwrap();
    let err = world.kernel.install(dir, false, app_kernel::Patience::User).await.unwrap_err();
    assert!(err.contains("opens_links") && err.contains("opens_files"), "{err}");
}

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn a_command_takes_win_v_only_while_its_setting_is_on() {
    let world = World::new();
    world.fakes.script("clips", quiet);
    let more = "commands = [{ id = \"open\", title = { zh = \"开\", en = \"Open\" }, win_v_setting = \"winV\" }]\nsettings = [{ key = \"winV\", kind = \"toggle\", title = { zh = \"接管\", en = \"Take\" }, default = false }]";
    world.install("@a/clips", "clips", more).await;
    let taken = |world: &World| world.kernel.commands()[0].on_win_v;
    assert!(!taken(&world));
    lock(&world.news).clear();
    world.kernel.set("@a/clips", "winV", Some(true.into())).unwrap();
    assert!(taken(&world));
    assert!(lock(&world.news).iter().any(|news| matches!(news, News::Commands)));
    world.kernel.set("@a/clips", "winV", None).unwrap();
    assert!(!taken(&world));
}
