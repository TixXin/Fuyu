use std::{cell::RefCell, rc::Rc, sync::Arc};

use app_kernel::Why;
use app_shell_core::desktop::settings::Saved;
use app_shell_native::{Desk, Pixels, Point, Screen, Seen};
use app_shell_ui::desktop::Eyes;
use gpui::{TestAppContext, VisualTestContext};
use serde_json::json;

use crate::{
    asks::{Rig, point},
    lined::{furnishing, seen},
};

fn owner() -> &'static str {
    app_migrate::widgets::owner("launcher").expect("a widget that moved over").0
}

fn eyes() -> Eyes {
    let area = Pixels::new(0, 0, 1920, 1080);
    let screen = Screen { id: "main".into(), area, work: area, scale: 1.0, primary: true, notch: None };
    Eyes {
        cursor: Rc::new(|| Some(Point { x: 5, y: 5 })),
        desks: Arc::new(move || vec![Desk { screen: screen.clone(), seen: Seen::Open }]),
        menu: Rc::new(|_, _, _| {}),
        points: false,
    }
}

fn frame(cx: &mut TestAppContext, not: gpui::AnyWindowHandle) -> String {
    let Some(card) = cx.windows().into_iter().find(|window| *window != not) else { return String::new() };
    let mut card = VisualTestContext::from_window(card, cx);
    card.simulate_accessibility_activation();
    card.update(|window, _| window.refresh());
    card.run_until_parked();
    card.update(|window, _| window.last_a11y_tree_update().map(|tree| format!("{:?}", tree.nodes)).unwrap_or_default())
}

fn on_card(rig: &mut Rig, cx: &mut TestAppContext, what: &str, ready: impl Fn(&str) -> bool) {
    let began = std::time::Instant::now();
    loop {
        rig.frame(cx);
        let card = frame(cx, rig.island.into());
        if ready(&card) {
            return;
        }
        assert!(began.elapsed().as_secs() < 20, "{what} did not happen: {card}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[gpui::test]
fn a_card_on_the_desktop_is_drawn_seen_and_kept_beside_the_home_page(cx: &mut TestAppContext) {
    let points = vec![point("widget/v2", "quick", r#", sizes = ["s", "m"]"#)];
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("board.json");
    let board = json!({ "layout": { "items": [{ "id": "1", "plugin": owner(), "widget": "quick", "size": "s" }], "made": 1 } });
    std::fs::write(&file, board.to_string()).expect("written");
    let mut rig = Rig::with(cx, furnishing, &[(owner(), &points)], |bridge| bridge.keeps_board(file, || None));
    rig.ready(cx);
    let kept: Rc<RefCell<Vec<Saved>>> = Rc::default();
    let (bridge, keep) = (rig.bridge.clone(), Rc::clone(&kept));
    cx.update(|cx| bridge.keeps_desktop(eyes(), move |saved| keep.borrow_mut().push(saved), cx));
    bridge.speak(true);
    cx.run_until_parked();

    let asked = json!({ "on": true, "items": [{ "plugin": owner(), "widget": "quick" }], "made": 1 });
    let asked: Saved = serde_json::from_value(asked).expect("a desktop");
    cx.update(|cx| bridge.set_desktop(asked.cleaned(), cx));
    on_card(&mut rig, cx, "the card drawn in its own window", |card| card.contains("drawn:quick"));
    assert_eq!(seen(&rig.world, owner(), "quick", true), 1);
    let placed = kept.borrow().last().cloned().expect("the place it got is kept");
    assert!(placed.cards.items[0].frame.is_good() && placed.cards.items[0].home.id == "main");
    cx.update(|cx| bridge.set_desktop(placed, cx));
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
        assert!(live.iter().all(|id| id.starts_with("desktop/")));
    }

    rig.runtime.block_on(rig.world.kernel.turn_off(owner(), Why::User)).expect("turned off");
    on_card(&mut rig, cx, "the card without its plugin", |card| card.contains("插件没装或关着"));
    let row = format!("desktop|{}|remove", kept.borrow()[0].cards.items[0].id);
    assert!(cx.update(|cx| bridge.desktop_picked(&row, cx)));
    on_card(&mut rig, cx, "the window gone", str::is_empty);
    assert!(kept.borrow().last().is_some_and(|saved| saved.cards.items.is_empty() && saved.settings.on));
    rig.close(cx);
}
