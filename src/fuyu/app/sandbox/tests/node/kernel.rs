#[path = "local.rs"]
mod local;

use std::{fs, path::PathBuf};

use app_kernel::{Status, Why};
use fuyu_api::{Frame, Surface, UserAct, view};
use serde_json::{Value, json};

use super::World;

const ID: &str = "@demo/counter";

#[test]
fn sdk_and_kernel_accept_the_same_pages() {
    let cases = include_str!("../../../../sdk/node/test/pages.json");
    let pages: Vec<(bool, Value)> = serde_json::from_str(cases).unwrap();
    for (valid, page) in pages {
        let tree: view::Node = serde_json::from_value(page.clone()).unwrap();
        assert_eq!(view::check(&tree).is_ok(), valid, "{page}");
    }
}

fn counter() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/node/counter")
}

async fn draw(world: &World, count: u32) -> UserAct {
    let bytes = world.kernel.render(ID, Surface::page("main"), Frame::default()).await.unwrap();
    let tree: view::Node = serde_json::from_slice(&bytes).unwrap();
    view::check(&tree).unwrap();
    let view::Node::Button(button) = tree else { panic!("expected a button") };
    assert_eq!(button.label, format!("已点 {count} 次"));
    assert_eq!(button.on.read::<String>().as_deref(), Some("add"));
    UserAct::new(button.on)
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_node_never_falls_back_to_path_or_wasm() {
    let world = World::new().await;
    world.sandbox.set_node_provider(|| Some("node".into()));
    world.kernel.develop(counter()).await.unwrap();
    assert_eq!(world.kernel.status(ID), Some(Status::Broken { why: Status::NODE_UNAVAILABLE.into() }));
    assert!(world.sandbox.node_usage().is_empty());
    world.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn real_clicks_save_and_restore_through_the_kernel_and_stop_reaps_node() {
    let Some(node) = local::node() else { return };
    let world = World::new().await;
    world.sandbox.set_node_provider(move || Some(node.clone()));
    assert!(world.sandbox.node_usage().is_empty());
    assert_eq!(&*world.kernel.develop(counter()).await.unwrap(), ID);
    world.up(ID).await;
    assert!(world.kernel.launched().is_copy_of(ID, &counter()));
    let page = Surface::page("main");
    world.kernel.visible(ID, page.clone(), true);
    for count in 0..2 {
        let act = draw(&world, count).await;
        world.kernel.act(ID, page.clone(), act);
    }
    draw(&world, 2).await;
    world.kernel.visible(ID, page, false);
    world.kernel.turn_off(ID, Why::User).await.unwrap();
    assert!(world.sandbox.node_usage().is_empty());
    assert_eq!(world.sandbox.left_behind(), 0);
    world.kernel.turn_on(ID).await.unwrap();
    world.up(ID).await;
    draw(&world, 2).await;
    world.kernel.close().await;
    let state = world.home.path().join("plugins/kept").join(ID).join("state.json");
    assert_eq!(serde_json::from_slice::<Value>(&fs::read(state).unwrap()).unwrap(),
        json!({"count": 2, "stopped": true}));
    assert!(world.sandbox.node_usage().is_empty());
    world.sandbox.close();
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_node_hot_reload_keeps_the_previous_state_and_page() {
    let Some(node) = local::node() else { return };
    let world = World::new().await;
    world.sandbox.set_node_provider(move || Some(node.clone()));
    let dir = world.home.path().join("开发 目录");
    fs::create_dir(&dir).unwrap();
    for file in ["plugin.toml", "plugin.mjs", "icon.svg"] {
        fs::copy(counter().join(file), dir.join(file)).unwrap();
    }
    world.kernel.develop(dir.clone()).await.unwrap();
    world.up(ID).await;
    world.kernel.act(ID, Surface::page("main"), draw(&world, 0).await);
    draw(&world, 1).await;
    let bad = r#"
export default batch => batch.flatMap(({ start, render }) => {
  if (start) return [{done: {id: start.id, body: {serves: []}}}]
  if (render) return [{done: {id: render.id, body: {missing: {}}}}]
  return []
})
"#;
    fs::write(dir.join("plugin.mjs"), bad).unwrap();
    let error = world.kernel.develop(dir.clone()).await.unwrap_err();
    assert!(error.contains("could not be drawn"), "{error}");
    world.until("old copy resumed", |world| world.starts(ID) >= 2).await;
    draw(&world, 1).await;
    let crowded = r#"
export default batch => batch.flatMap(({ start, render }) => {
  if (start) return [{done: {id: start.id, body: {serves: []}}}]
  if (!render) return []
  return [...Array(1025).fill({state: {body: {count: 99}}}),
    {done: {id: render.id, body: {button: {label: "ok", on: "null"}}}}]
})
"#;
    fs::write(dir.join("plugin.mjs"), crowded).unwrap();
    let error = world.kernel.develop(dir).await.unwrap_err();
    assert!(error.contains("Too many pending messages"), "{error}");
    world.up(ID).await;
    draw(&world, 1).await;
    world.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn host_death_restarts_node_plugins_without_restarting_wasm() {
    let Some(node) = local::node() else { return };
    let world = World::new().await;
    world.sandbox.set_node_provider(move || Some(node.clone()));
    world.install("@a/wasm", "1.0.0", "", true).await.unwrap();
    world.up("@a/wasm").await;
    assert!(world.sandbox.node_usage().is_empty());
    world.kernel.develop(counter()).await.unwrap();
    world.up(ID).await;
    let bad = world.home.path().join("kill");
    fs::create_dir(&bad).unwrap();
    let manifest = include_str!("counter/plugin.toml").replace(ID, "@demo/kill");
    fs::write(bad.join("plugin.toml"), manifest).unwrap();
    let code = r#"
export default batch => batch.flatMap(({ start, act, stop }) => {
  if (start) return [{done: {id: start.id, body: {serves: []}}}]
  if (act) process.kill(process.pid, "SIGKILL")
  if (stop) return [{done: {id: stop.id, body: null}}]
  return []
})
"#;
    fs::write(bad.join("plugin.mjs"), code).unwrap();
    world.kernel.develop(bad).await.unwrap();
    world.up("@demo/kill").await;
    assert_eq!(world.sandbox.node_usage().len(), 1);
    let act = draw(&world, 0).await;
    world.kernel.act(ID, Surface::page("main"), act);
    let act = draw(&world, 1).await;
    world.kernel.act("@demo/kill", Surface::page("main"), act);
    world.until("both reloaded", |w| w.starts(ID) == 2 && w.starts("@demo/kill") == 2).await;
    draw(&world, 1).await;
    assert_eq!(world.starts("@a/wasm"), 1);
    assert_eq!(world.kernel.status("@a/wasm"), Some(Status::Running));
    world.close().await;
}
