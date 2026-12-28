use app_kit::icon::IconSource;
use app_shell_core::{
    board::layout::Setting,
    desktop::{frame::Frame as CardFrame, settings::Saved},
};
use app_shell_native::{Desk as ScreenDesk, Pixels, Screen, Seen};
use app_shell_ui::{Standing, board::WidgetKind, desktop::Eyes};
use fuyu_api::PluginRuntime::{Node, Rust};

use super::*;

fn cards() -> Saved {
    let mut saved = Saved::default();
    saved.settings.on = true;
    for top in [16.0, 400.0] {
        let frame = CardFrame::new(16.0, top, 320.0, 176.0);
        saved.cards.add(ONE, "clock", Default::default(), frame).unwrap();
    }
    configure(&mut saved, 0, "Paris");
    configure(&mut saved, 1, "Tokyo");
    saved
}

fn configure(saved: &mut Saved, index: usize, city: &str) {
    let card = &mut saved.cards.items[index];
    card.settings = [("city".into(), Setting::Text(city.into()))].into();
    card.revision += 1;
}

fn attach(bridge: &Bridge, saved: &Saved, cx: &mut TestAppContext) {
    let area = Pixels::new(0, 0, 1920, 1080);
    let screen = Screen { id: "main".into(), area, work: area, scale: 1.0, primary: true, notch: None };
    let eyes = Eyes {
        desks: Arc::new(move || vec![ScreenDesk { screen: screen.clone(), seen: Seen::Open }]),
        cursor: Rc::new(|| None), menu: Rc::new(|_, _, _| {}), points: false,
    };
    let kind = WidgetKind {
        plugin: ONE.into(), widget: "clock".into(), title: "Clock".into(), maker: Default::default(),
        icon: IconSource::Name("clock".into()), sizes: Vec::new(), standing: Standing::Ready, settings: true,
    };
    cx.update(|cx| {
        bridge.keeps_desktop(eyes, |_| {}, cx);
        bridge.set_desktop(saved.clone(), cx);
        bridge.furnish_desktop(&[kind], cx);
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let one = bridge.desktop_window("1", cx).expect("第一张卡");
        let two = bridge.desktop_window("2", cx).expect("第二张卡");
        assert_ne!(one, two);
    });
}

fn received(rig: &Rig, cx: &mut TestAppContext) -> Vec<(String, u64, String)> {
    cx.run_until_parked();
    let mut received: Vec<_> = rig.calls(ONE).into_iter().map(|message| {
        let Inbound::RenderWidget { surface, frame, .. } = message else { panic!("不该收到页面绘制或取消") };
        let widget = frame.widget.unwrap();
        assert_eq!(widget.place, "desktop");
        assert_eq!(surface.instance.as_deref(), Some(widget.instance.as_str()));
        let city = widget.config["city"].as_str().unwrap().to_owned();
        (widget.instance, widget.revision, city)
    }).collect();
    received.sort();
    cx.run_until_parked();
    received
}

#[gpui::test]
fn two_desktop_instances_keep_their_own_queued_install_and_config(cx: &mut TestAppContext) {
    for (from, to) in [(Rust, Node), (Node, Rust)] {
        let rig = Rig::with(cx, from);
        let bridge = &rig.bridge;
        let mut saved = cards();
        attach(bridge, &saved, cx);
        assert_eq!(received(&rig, cx), [
            ("desktop/1".into(), 1, "Paris".into()), ("desktop/2".into(), 1, "Tokyo".into()),
        ]);
        configure(&mut saved, 0, "London");
        cx.update(|cx| bridge.set_desktop(saved.clone(), cx));
        rig.replace(to);
        configure(&mut saved, 1, "Rome");
        cx.update(|cx| bridge.set_desktop(saved.clone(), cx));
        rig.feed(cx);
        cx.run_until_parked();
        assert!(bridge.face_of("desktop/1").is_none() && bridge.face_of("desktop/2").is_none());
        assert_eq!(received(&rig, cx), [("desktop/2".into(), 2, "Rome".into())]);
        assert!(bridge.face_of("desktop/1").is_none());
        let second = bridge.face_of("desktop/2").unwrap().entity_id();
        assert!(bridge.refresh.borrow().flights.is_empty() && bridge.failed.borrow().is_empty());
        configure(&mut saved, 0, "Oslo");
        cx.update(|cx| bridge.set_desktop(saved.clone(), cx));
        assert_eq!(received(&rig, cx), [
            ("desktop/1".into(), 3, "Oslo".into()), ("desktop/2".into(), 2, "Rome".into()),
        ]);
        assert_ne!(bridge.face_of("desktop/1").unwrap().entity_id(), second);
        assert_eq!(bridge.face_of("desktop/2").unwrap().entity_id(), second);
        saved.settings.on = false;
        cx.update(|cx| bridge.set_desktop(saved, cx));
        rig.finish(cx);
    }
}

#[gpui::test]
fn a_buffered_card_and_a_bad_card_are_both_discarded_without_retry(cx: &mut TestAppContext) {
    let rig = Rig::with(cx, Node);
    let bridge = &rig.bridge;
    let mut saved = cards();
    saved.cards.items[1].settings.insert("invalid".into(), Setting::Flag(true));
    attach(bridge, &saved, cx);
    assert_eq!(received(&rig, cx).len(), 2);
    rig.replace(Node);
    rig.feed(cx);
    assert!(received(&rig, cx).is_empty());
    assert!(bridge.face_of("desktop/1").is_none() && bridge.face_of("desktop/2").is_none());
    assert!(bridge.refresh.borrow().flights.is_empty() && bridge.failed.borrow().is_empty());
    configure(&mut saved, 1, "Seoul");
    cx.update(|cx| bridge.set_desktop(saved.clone(), cx));
    assert_eq!(received(&rig, cx), [("desktop/2".into(), 2, "Seoul".into())]);
    assert!(bridge.face_of("desktop/2").is_some());
    saved.settings.on = false;
    cx.update(|cx| bridge.set_desktop(saved, cx));
    rig.finish(cx);
}
