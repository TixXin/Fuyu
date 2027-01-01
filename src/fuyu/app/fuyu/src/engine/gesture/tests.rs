use app_kernel::{News, Patience};
use fuyu_api::{Inbound, PluginRuntime};
use serde_json::json;

use super::*;
use crate::offer::fake::{World, lock, plain};

const ID: &str = "@sample/gesture";
const DECLARATIONS: &str = r#"
points = [
    { kind = "plugin-window/v1", id = "doc", window = "popup", title = { zh = "文档", en = "Document" } },
    { kind = "island.page/v2", id = "main", title = { zh = "主页", en = "Home" } },
]
commands = [
    { id = "show:doc", title = { zh = "打开", en = "Open" }, view = "doc" },
    { id = "show:page", title = { zh = "主页", en = "Home" }, opens_island = true },
    { id = "show", title = { zh = "显示", en = "Show" } },
]
"#;

#[tokio::test]
async fn only_a_window_emits_a_press_and_only_a_delivered_page_command_requests_a_page() {
    for runtime in [PluginRuntime::Rust, PluginRuntime::Node] {
        let world = World::new();
        world.fakes.node.store(true, Ordering::SeqCst);
        world.fakes.script("commands", || plain(&[], |message, out| {
            if let Inbound::Command { id, input, .. } = message {
                assert!(input.is_none());
                out.done(*id, json!(true));
            }
            Ok(())
        }));
        let more = format!("runtime = \"{}\"\n{DECLARATIONS}", runtime.as_str());
        let folder = world.package(ID, "1.0.0", "commands", &more);
        if runtime == PluginRuntime::Node {
            std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        }
        world.kernel.install(folder, false, Patience::User).await.unwrap();
        world.up(ID).await;
        let (events, mut inbox) = futures::channel::mpsc::unbounded();
        let press = |command: &str| dispatch(&world.kernel, &events, ID, command);
        press("show:removed").await;
        press("show:doc").await;
        let Ok(Event::GesturePopup { plugin, target }) = inbox.try_recv() else { panic!() };
        assert_eq!((plugin.as_str(), target.as_str()), (ID, "doc"));
        assert!(target.is_bound() && !target.action_expired());
        assert!(inbox.try_recv().is_err());
        assert!(!lock(&world.news).iter().any(|n| matches!(n, News::OpenWindow { .. } | News::Open { .. })));
        press("show:page").await;
        press("show").await;
        assert!(inbox.try_recv().is_err());
        let received = lock(&world.fakes.heard).iter().filter_map(|(_, text)| {
            let Inbound::Command { command, .. } = serde_json::from_str(text).ok()? else { return None };
            Some(command)
        }).collect::<Vec<_>>();
        assert_eq!(received, ["show:page", "show"]);
        {
            let news = lock(&world.news);
            let mut opened = news.iter().filter(|n| matches!(n, News::OpenWindow { .. } | News::Open { .. }));
            assert!(matches!(opened.next(), Some(News::Open { page, by_user: true, .. }) if page == "main" && page.is_bound()));
            assert!(opened.next().is_none());
        }
        world.kernel.close().await;
    }
}

#[tokio::test]
async fn a_reinstall_before_the_first_poll_cannot_inherit_a_popup_or_revive_a_missing_command() {
    let world = World::new();
    let (events, mut inbox) = futures::channel::mpsc::unbounded();
    let press = |command: &str| dispatch(&world.kernel, &events, ID, command);
    world.fakes.script("first", crate::offer::fake::quiet);
    world.install(ID, "first", DECLARATIONS).await;
    world.up(ID).await;
    let previous = press("show:doc");
    let missing = press("show:later");
    world.fakes.script("second", || plain(&[], |message, out| {
        if let Inbound::Command { id, .. } = message { out.done(*id, json!(true)); }
        Ok(())
    }));
    world.install(ID, "second", &DECLARATIONS.replace("show:page", "show:later")).await;
    world.up(ID).await;
    previous.await;
    missing.await;
    assert!(inbox.try_recv().is_err());
    assert_eq!(world.heard(ID, "show:later"), 0);
    assert!(!lock(&world.news).iter().any(|n| matches!(n, News::OpenWindow { .. } | News::Open { .. })));
    press("show:later").await;
    assert_eq!(world.heard(ID, "show:later"), 1);
    world.kernel.close().await;
}
