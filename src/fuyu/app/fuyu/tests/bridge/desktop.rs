#[path = "desktop/menu.rs"]
mod menu;

use std::{cell::RefCell, rc::Rc, sync::atomic::Ordering};

use app_kernel::{Patience, Why};
use app_shell_core::desktop::settings::Saved;
use fuyu_api::PluginRuntime;
use gpui::{AnyWindowHandle, TestAppContext, VisualTestContext};
use serde_json::json;

use crate::{
    asks::{Rig, point},
    lined::{furnishing, seen},
};

fn owner() -> &'static str {
    app_migrate::widgets::owner("launcher").expect("a widget that moved over").0
}

fn install_widget(rig: &Rig, runtime: PluginRuntime) {
    let quick = point("widget/v2", "quick", r#", sizes = ["s", "m"]"#);
    let manifest = format!("runtime = \"{}\"\npoints = [{quick}]", runtime.as_str());
    let folder = rig.world.package(owner(), "1.0.0", "drawing", &manifest);
    if runtime == PluginRuntime::Node {
        rig.world.fakes.node.store(true, Ordering::SeqCst);
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    rig.runtime.block_on(rig.world.kernel.install(folder, true, Patience::User)).unwrap();
    rig.runtime.block_on(rig.world.up(owner()));
    let installed = rig.world.kernel.plugins().into_iter().find(|plugin| plugin.id.as_ref() == owner()).unwrap();
    assert_eq!(installed.runtime, runtime);
}

fn on_card(rig: &mut Rig, cx: &mut TestAppContext, text: &str) -> AnyWindowHandle {
    let mut found = None;
    crate::until(cx, text, |cx| {
        rig.frame(cx);
        let mut others = cx.windows().into_iter().filter(|window| *window != rig.island.into());
        let Some(window) = others.next() else { return false };
        assert!(others.next().is_none(), "只应有一张桌面卡");
        let mut card = VisualTestContext::from_window(window, cx);
        card.simulate_accessibility_activation();
        card.update(|window, _| window.refresh());
        card.run_until_parked();
        let shown = card.update(|window, _| {
            window.last_a11y_tree_update().is_some_and(|tree| tree.nodes.iter().any(|(_, node)| {
                node.label().is_some_and(|label| label.starts_with(text)) || node.description() == Some(text)
            }))
        });
        found = shown.then_some(window);
        shown
    });
    found.unwrap()
}

#[gpui::test]
fn a_card_on_the_desktop_is_drawn_seen_and_kept_beside_the_home_page(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_quit_mode(gpui::QuitMode::Explicit));
    for runtime in [PluginRuntime::Rust, PluginRuntime::Node] {
        desktop_and_home(cx, runtime);
    }
}

fn desktop_and_home(cx: &mut TestAppContext, runtime: PluginRuntime) {
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("board.json");
    let board = json!({ "layout": { "items": [{ "id": "1", "plugin": owner(), "widget": "quick", "size": "s" }], "made": 1 } });
    std::fs::write(&file, board.to_string()).expect("written");
    let mut rig = Rig::with(cx, furnishing, &[], |bridge| bridge.keeps_board(file, || None));
    install_widget(&rig, runtime);
    rig.ready(cx);
    let kept: Rc<RefCell<Vec<Saved>>> = Rc::default();
    let (bridge, keep) = (rig.bridge.clone(), Rc::clone(&kept));
    let (eyes, menus) = menu::eyes();
    cx.update(|cx| bridge.keeps_desktop(eyes, move |saved| keep.borrow_mut().push(saved), cx));
    bridge.speak(true);
    cx.run_until_parked();

    let asked = json!({ "on": true, "items": [{ "plugin": owner(), "widget": "quick" }], "made": 1 });
    let asked: Saved = serde_json::from_value(asked).expect("a desktop");
    cx.update(|cx| bridge.set_desktop(asked.cleaned(), cx));
    let card = on_card(&mut rig, cx, "drawn:quick");
    assert_eq!(seen(&rig.world, owner(), "quick", true), 1);
    let placed = kept.borrow().last().cloned().expect("the place it got is kept");
    assert_eq!(placed.cards.items.len(), 1);
    assert!(placed.cards.items[0].frame.is_good() && placed.cards.items[0].home.id == "main");
    cx.update(|cx| bridge.set_desktop(placed.clone(), cx));
    cx.run_until_parked();
    assert_eq!(kept.borrow().len(), 1);
    cx.update(|cx| bridge.desktop_looks(cx));

    rig.open(cx, "fuyu#home");
    rig.see(cx, "the same widget at home", |frame, _| frame.contains("drawn:quick"));
    rig.fold(cx);
    cx.run_until_parked();
    rig.see(cx, "only the home instance hidden", |_, world| seen(world, owner(), "quick", false) == 1);
    assert_eq!(seen(&rig.world, owner(), "quick", true), 2);
    {
        let heard = crate::fake::lock(&rig.world.fakes.heard);
        let mut live = std::collections::HashSet::new();
        for (_, text) in heard.iter().filter(|(plugin, _)| &**plugin == owner()) {
            if let Ok(fuyu_api::Inbound::Visible { surface, visible }) = serde_json::from_str(text)
                && surface.id == "quick"
            {
                let id = surface.instance.expect("a card");
                if visible {
                    live.insert(id);
                } else {
                    live.remove(&id);
                }
            }
        }
        assert_eq!(live.len(), 1);
        assert!(live.contains(&format!("desktop/{}", placed.cards.items[0].id)));
    }

    let old = menus.remove_row(card, cx);
    rig.runtime.block_on(rig.world.kernel.turn_off(owner(), Why::User)).expect("turned off");
    let placeholder = on_card(&mut rig, cx, "插件没装或关着");
    assert!(cx.update(|cx| bridge.desktop_picked(&old, cx)));
    cx.run_until_parked();
    assert!(cx.windows().contains(&placeholder));
    assert_eq!(kept.borrow().as_slice(), std::slice::from_ref(&placed));

    let remove = menus.remove_row(placeholder, cx);
    for _ in 0..2 {
        assert!(cx.update(|cx| bridge.desktop_picked(&remove, cx)));
        cx.run_until_parked();
        assert_eq!(cx.windows(), [rig.island.into()]);
        assert_eq!(kept.borrow().len(), 2);
        assert!(kept.borrow().last().is_some_and(|saved| saved.cards.items.is_empty() && saved.settings.on));
    }
    rig.close(cx);
}
