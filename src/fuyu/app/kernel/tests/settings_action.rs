mod fake;

use std::{fs, sync::atomic::Ordering::SeqCst};

use app_kernel::{News, Patience, PluginRecord, Status};
use fake::{World, lock, plain};
use fuyu_api::{Failure, Inbound, PluginRuntime::{self, Node, Rust}, Point};
use serde_json::json;

const ID: &str = "@sample/actions";
const ACTION: &str = r#"
points = [{kind = "island.page/v2", id = "detail", title = {zh = "详情", en = "Details"}}]
commands = [{id = "save", title = {zh = "保存", en = "Save"}, view = "detail", opens_island = true}]
settings_blocks = [{id = "submit", kind = "action", command = "save", title = {zh = "保存", en = "Save"}}]
"#;

async fn install(world: &World, runtime: PluginRuntime, name: &'static str) {
    world.fakes.script(name, move || plain(&[], move |message, out| {
        if let Inbound::Command { id, command, input } = message {
            assert_eq!(command, "save");
            assert!(input.is_none());
            out.done(*id, json!(name));
        }
        Ok(())
    }));
    let folder = world.package(ID, "1.0.0", name, &format!("runtime = \"{}\"\n{ACTION}", runtime.as_str()));
    if runtime == Node {
        fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up(ID).await;
}

#[tokio::test(start_paused = true)]
async fn only_the_new_confirmation_wakes_a_reinstalled_sleeping_plugin() {
    for (from, to) in [(Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust)] {
        let world = World::new();
        world.fakes.node.store(true, SeqCst);
        let kernel = &world.kernel;
        let read = || {
            let manifest = kernel.plugins().remove(0).manifest.unwrap();
            let Some(PluginRecord::Installed(state)) = kernel.plugin_states().remove(ID) else { panic!() };
            assert_eq!(state.matches_manifest(&manifest), Some(true));
            (state, manifest.settings_blocks[0].clone(), manifest.commands[0].clone())
        };
        install(&world, from, "first").await;
        let (old, block, command) = read();
        let deferred = kernel.settings_action_for(ID, &old, &block, &command);
        kernel.uninstall(ID, false).await.unwrap();
        install(&world, to, "second").await;
        world.until(|world| world.kernel.status(ID) == Some(Status::Idle)).await;
        let launches = world.fakes.launches.load(SeqCst);
        for request in [deferred, kernel.settings_action_for(ID, &old, &block, &command)] {
            assert!(request.await.unwrap_err().is(Failure::PEER_GONE));
        }
        assert_eq!(world.fakes.launches.load(SeqCst), launches);
        assert_eq!(world.heard(ID, "\"command\""), 0);
        assert!(!lock(&world.news).iter().any(|news| matches!(news, News::Open { .. } | News::OpenWindow { .. })));

        let (current, row, known) = read();
        let answer = kernel.settings_action_for(ID, &current, &row, &known).await.unwrap();
        assert_eq!(answer, br#""second""#);
        assert_eq!(world.fakes.launches.load(SeqCst), launches + 1);
        assert_eq!(world.heard(ID, "\"command\""), 1);
        let pages: Vec<_> = lock(&world.news).iter().filter_map(|news| match news {
            News::Open { plugin, page, by_user: true } if plugin.as_ref() == ID => Some(page.clone()),
            _ => None,
        }).collect();
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].as_str(), "detail");
        assert!(pages[0].is_bound() && pages[0].try_enter(kernel, ID, Point::IslandPage).is_some());
        kernel.close().await;
    }
}
