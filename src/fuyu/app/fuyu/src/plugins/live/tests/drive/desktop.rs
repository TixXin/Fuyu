use app_kit::icon::IconSource;
use app_shell_core::desktop::{frame::Frame as CardFrame, settings::Saved};
use app_shell_native::{Desk, Pixels, Screen as Display, Seen};
use app_shell_ui::{Island, Room, Standing, board::WidgetKind, desktop::Eyes};

use super::*;

fn cards(bridge: &Bridge, cx: &mut App) -> Saved {
    let area = Pixels::new(0, 0, 1920, 1080);
    let screen = Display { id: "main".into(), area, work: area, scale: 1.0, primary: true, notch: None };
    let eyes = Eyes {
        desks: Arc::new(move || vec![Desk { screen: screen.clone(), seen: Seen::Open }]),
        cursor: Rc::new(|| None), menu: Rc::new(|_, _, _| {}), points: false,
    };
    let kind = WidgetKind {
        plugin: ID.into(), widget: "card".into(), title: "Card".into(), maker: Default::default(),
        icon: IconSource::Name("clock".into()), sizes: Vec::new(), standing: Standing::Ready, settings: false,
    };
    let mut saved = Saved::default();
    saved.settings.on = true;
    for top in [16.0, 400.0] {
        saved.cards.add(ID, "card", Default::default(), CardFrame::new(16.0, top, 320.0, 176.0)).unwrap();
    }
    bridge.keeps_desktop(eyes, |_| {}, cx);
    bridge.set_desktop(saved.clone(), cx);
    bridge.furnish_desktop(&[kind], cx);
    saved
}

fn check(kind: PluginRuntime, cx: &mut TestAppContext) {
    let host = Host::new(kind);
    let rig = &host.rig;
    cx.update(|cx| {
        cx.set_quit_mode(gpui::QuitMode::Explicit);
        app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx);
    });
    let bridge = rig.bridge.clone();
    let island = cx.add_window(move |_, _| {
        Island::new(bridge, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
    });
    let mut saved = cx.update(|cx| {
        rig.bridge.feed(island, cx);
        cards(&rig.bridge, cx)
    });
    cx.run_until_parked();
    assert!(host.received().is_empty());
    cx.run_until_parked();
    let [a, b] = ["desktop/1", "desktop/2"].map(|id| rig.bridge.face_at(id).unwrap());
    cx.update(|cx| rig.bridge.live_put(ID.into(), NAME.into(), 1, LiveValue::Number(0.25), cx));
    let left = rig.drag(&a, 1, None, cx);
    let right = rig.drag(&b, 1, None, cx);
    right.send(SlidePhase::Move, 0.4, cx);
    left.send(SlidePhase::Move, 0.5, cx);
    let delayed = release(&left).unwrap();
    saved.cards.remove("1").unwrap();
    cx.update(|cx| {
        rig.bridge.set_desktop(saved, cx);
        rig.bridge.receive_slider(delayed, cx);
    });
    later(16, cx);
    right.send(SlidePhase::Commit, 0.6, cx);
    assert_eq!(host.received(), [(0.4, false), (0.6, true)]);
    island.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
}

#[gpui::test]
fn rust_dropping_one_card_preserves_the_other_move(cx: &mut TestAppContext) {
    check(Rust, cx);
}

#[gpui::test]
fn node_dropping_one_card_preserves_the_other_move(cx: &mut TestAppContext) {
    check(Js, cx);
}
