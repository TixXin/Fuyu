use app_kernel::{News, OpenTarget};
use fuyu_api::{Inbound, Point};
use gpui::TestAppContext;
use serde_json::json;
use tokio::runtime::{Builder, Runtime};

use super::{At, Bridge};
use crate::offer::fake::{World, lock, plain};

const ID: &str = "@sample/gesture";
const DECLARATIONS: &str = r#"
points = [{ kind = "plugin-window/v1", id = "doc", window = "popup", title = { zh = "文档", en = "Document" } }]
commands = [{ id = "open:doc", title = { zh = "打开", en = "Open" }, view = "doc" }]
"#;

async fn install(world: &World, name: &str) {
    world.fakes.script(name, || plain(&[], |message, out| {
        if let Inbound::Command { id, .. } = message { out.done(*id, json!(null)); }
        Ok(())
    }));
    world.install(ID, name, DECLARATIONS).await;
    world.up(ID).await;
}

fn request(runtime: &Runtime, world: &World) -> OpenTarget {
    let waiting = world.kernel.bar_gesture(ID, "open:doc").unwrap();
    runtime.block_on(waiting).unwrap().unwrap()
}

#[gpui::test]
fn a_window_gesture_toggles_once_and_a_delayed_press_cannot_close_the_replacement(cx: &mut TestAppContext) {
    cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
    let runtime = Builder::new_current_thread().enable_all().build().unwrap();
    let world = runtime.block_on(async {
        let world = World::new();
        install(&world, "first").await;
        world
    });
    let (bridge, _) = Bridge::new(false);
    bridge.kernel.replace(Some(world.kernel.clone()));
    let key = At::new(ID, Point::Window, "doc");
    let press = |cx: &mut TestAppContext, target| {
        cx.update(|cx| bridge.gesture_popup(ID, target, cx));
        cx.run_until_parked();
    };
    let late = request(&runtime, &world);
    assert!(bridge.popups.borrow().is_empty());
    runtime.block_on(install(&world, "replacement"));
    press(cx, request(&runtime, &world));
    let shown = bridge.popups.borrow()[&key].host.clone();
    assert!(shown.info.borrow().visible && bridge.popups.borrow().len() == 1);
    press(cx, late);
    press(cx, "doc".into());
    assert!(shown.info.borrow().visible && !shown.info.borrow().closed);
    press(cx, request(&runtime, &world));
    assert!(shown.info.borrow().closed && bridge.popups.borrow().is_empty());
    assert_eq!(world.heard(ID, "open:doc"), 0);
    assert!(!lock(&world.news).iter().any(|n| matches!(n, News::OpenWindow { .. } | News::Open { .. })));
    runtime.block_on(world.kernel.close());
}
