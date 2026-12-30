use app_kit::icon::IconSource;
use app_shell_core::desktop::{frame::Frame as CardFrame, settings::Saved};
use app_shell_native::{Desk, Pixels, Screen as Display, Seen};
use app_shell_ui::{Island, Room, Standing, board::WidgetKind, desktop::Eyes};

use super::*;

fn cards(bridge: &Bridge, cx: &mut App) {
    let area = Pixels::new(0, 0, 1920, 1080);
    let screen = Display { id: "main".into(), area, work: area, scale: 1.0, primary: true, notch: None };
    let eyes = Eyes {
        desks: Arc::new(move || vec![Desk { screen: screen.clone(), seen: Seen::Open }]),
        cursor: Rc::new(|| None), menu: Rc::new(|_, _, _| {}), points: false,
    };
    let kinds = [A, B].map(|plugin| WidgetKind {
        plugin: plugin.into(), widget: "card".into(), title: "Card".into(), maker: Default::default(),
        icon: IconSource::Name("clock".into()), sizes: Vec::new(), standing: Standing::Ready, settings: false,
    });
    let mut saved = Saved::default();
    saved.settings.on = true;
    for (plugin, top) in [(A, 16.0), (B, 400.0)] {
        saved.cards.add(plugin, "card", Default::default(), CardFrame::new(16.0, top, 320.0, 176.0)).unwrap();
    }
    bridge.keeps_desktop(eyes, |_| {}, cx);
    bridge.set_desktop(saved, cx);
    bridge.furnish_desktop(&kinds, cx);
}

#[gpui::test]
fn two_desktop_cards_share_the_volume_subscription_but_keep_separate_installations(cx: &mut TestAppContext) {
    let host = Host::new();
    host.install(A, "first", Rust);
    host.install(B, "second", Js);
    let rig = Rig::system(AUDIO, &host.world.kernel);
    cx.update(|cx| {
        cx.set_quit_mode(gpui::QuitMode::Explicit);
        app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx);
    });
    let bridge = rig.bridge.clone();
    let island = cx.add_window(move |_, _| {
        Island::new(bridge, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
    });
    cx.update(|cx| {
        rig.bridge.feed(island, cx);
        cards(&rig.bridge, cx);
    });
    cx.run_until_parked();
    for plugin in [A, B] {
        host.runtime.block_on(host.world.kernel.render(plugin, fuyu_api::Surface::page("main"), fuyu_api::Frame::default())).unwrap();
    }
    cx.run_until_parked();
    let [a, b] = [(A, "desktop/1"), (B, "desktop/2")].map(|(plugin, instance)| {
        let at = rig.bridge.face_at(instance).unwrap();
        assert_eq!(&*at.plugin, plugin);
        at
    });
    rig.echo(0.5, cx);
    assert_eq!(rig.bridge.bindings.borrow().channels[&key(&a.plugin, AUDIO)].watchers.len(), 2);
    let release = host.hold();
    let left = rig.drag(&a, 1, Some(0.5), cx);
    left.send(SlidePhase::Move, 0.75, cx);
    later(16, cx);
    host.expect(1, 0, 0, 0);
    left.send(SlidePhase::Commit, 0.875, cx);
    let right = rig.drag(&b, 1, Some(0.75), cx);
    right.send(SlidePhase::Commit, 0.25, cx);
    host.install(A, "next", Rust);
    release.send(()).unwrap();
    later(16, cx);
    host.expect(2, 2, 0, 0);
    assert_eq!(*fake::lock(&host.requests.volume), [
        (false, SetVolume::new(0.75).with_from(Some(0.5))),
        (false, SetVolume::new(0.25).with_from(Some(0.75))),
    ]);
    island.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
}
