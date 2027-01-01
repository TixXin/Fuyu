use app_shell_core::board::size::WidgetSize;
use app_shell_ui::{Island, Room, board::Piece};
use gpui::{WindowHandle, size};

use super::*;
use crate::plugins::faces::Place;

impl Meters {
    fn island(&self, cx: &mut TestAppContext) -> WindowHandle<Island> {
        let host = self.bridge.clone();
        let island = cx.add_window(move |_, _| {
            Island::new(host, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
        });
        cx.update(|cx| self.bridge.feed(island, cx));
        self.teller.ready(self.world.kernel.clone());
        self.flush(cx);
        island
    }

    fn cards(&self, ids: &[&'static str], cx: &mut TestAppContext) {
        let pieces = ids.iter().map(|id| Piece {
            id: (*id).into(),
            plugin: A.into(),
            widget: "meter".into(),
            widget_size: WidgetSize::S,
            room: size(160.0, 140.0),
            scale: 1.0,
        }).collect();
        cx.update(|cx| self.bridge.showing(Place::Home, pieces, cx));
        cx.run_until_parked();
        self.send(A, &[]);
        self.flush(cx);
    }

    fn changes(&self, ids: &[&str], cx: &mut TestAppContext) -> Vec<Entity<usize>> {
        ids.iter().map(|id| {
            let page = self.bridge.face_of(id).unwrap();
            observe(&page, cx)
        }).collect()
    }
}

fn counts(changes: &[Entity<usize>], cx: &mut TestAppContext) -> Vec<usize> {
    cx.update(|cx| changes.iter().map(|count| *count.read(cx)).collect())
}

#[gpui::test]
fn two_cards_follow_one_sequence_without_more_renders_and_both_rebind_to_hidden_updates(cx: &mut TestAppContext) {
    let rig = Meters::new(cx);
    rig.load(A, "meter", Rust, Some(0.1), false);
    rig.load(B, "separate", Js, None, false);
    let island = rig.island(cx);
    rig.cards(&["1", "2"], cx);
    let both = rig.changes(&["1", "2"], cx);
    let renders = || rig.world.heard(A, "render");
    assert_eq!(renders(), 2);
    rig.send(A, &[level(2, 0.2), level(1, 0.8), level(2, 0.9)]);
    rig.send(B, &[level(20, 0.7)]);
    rig.flush(cx);
    assert_eq!(rig.value(A), Some(Live::number(0.2)));
    assert_eq!(rig.value(B), Some(Live::number(0.7)));
    assert_eq!(counts(&both, cx), [1, 1]);
    rig.cards(&["2"], cx);
    rig.send(A, &[level(3, 0.3)]);
    rig.flush(cx);
    assert_eq!(counts(&both, cx), [1, 2]);
    rig.cards(&[], cx);
    rig.send(A, &[level(4, 0.4)]);
    rig.flush(cx);
    assert_eq!(counts(&both, cx), [1, 2]);
    assert_eq!(renders(), 2);
    rig.cards(&["1", "2"], cx);
    let reopened = rig.changes(&["1", "2"], cx);
    assert_eq!(rig.value(A), Some(Live::number(0.4)));
    for id in ["1", "2"] {
        assert!(writable(&rig.bridge.face_of(id).unwrap(), cx));
    }
    rig.send(A, &[level(3, 0.8), level(5, 0.4)]);
    rig.flush(cx);
    assert_eq!(counts(&reopened, cx), [0, 0]);
    rig.send(A, &[level(6, 0.6)]);
    rig.flush(cx);
    assert_eq!(rig.value(A), Some(Live::number(0.6)));
    assert_eq!(counts(&reopened, cx), [1, 1]);
    assert_eq!(renders(), 4);
    rig.cards(&[], cx);
    island.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
}

#[gpui::test]
fn both_visible_cards_receive_the_accepted_first_sample_before_running_without_requesting_a_tree(cx: &mut TestAppContext) {
    let rig = Meters::new(cx);
    rig.load(A, "before", Rust, None, false);
    rig.send(A, &[level(3, 0.3)]);
    let island = rig.island(cx);
    rig.cards(&["1", "2"], cx);
    assert_eq!(rig.value(A), Some(Live::number(0.3)));
    let before = rig.world.heard(A, "render");
    rig.load(A, "after", Js, Some(0.1), false);
    assert_eq!(rig.world.heard(A, "render"), before + 1);
    let mut accepted = false;
    let pending = std::mem::take(&mut *fake::lock(&rig.world.news));
    for notice in pending {
        if matches!(notice, News::Status { status: app_kernel::Status::Running, .. }) {
            assert!(accepted);
        }
        if matches!(notice, News::Live { seq: 1, .. }) {
            let both = rig.changes(&["1", "2"], cx);
            rig.teller.news(notice);
            cx.run_until_parked();
            rig.send(A, &[]);
            cx.run_until_parked();
            assert_eq!(rig.value(A), Some(Live::number(0.1)));
            assert_eq!(counts(&both, cx), [1, 1]);
            assert_eq!(rig.world.heard(A, "render"), before + 1);
            accepted = true;
        } else {
            rig.teller.news(notice);
            cx.run_until_parked();
        }
    }
    assert!(accepted);
    rig.cards(&["1", "2"], cx);
    assert_eq!(rig.value(A), Some(Live::number(0.1)));
    rig.cards(&[], cx);
    island.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
}

#[gpui::test]
fn named_readings_respect_limits_unknown_intervals_and_system_channels(cx: &mut TestAppContext) {
    let rig = Meters::settings(cx);
    rig.load(A, "source", Rust, Some(0.5), false);
    rig.flush(cx);
    let page = rig.bind(cx);
    let changed = observe(&page, cx);
    let sample = |seq, value| Outbound::LivePut { name: "level".into(), seq, value };
    rig.send(A, &[sample(2, LiveValue::Unknown), level(1, 0.4)]);
    rig.flush(cx);
    assert_eq!(rig.value(A), Some(unknown()));
    assert!(!writable(&page, cx));
    rig.send(A, &[sample(3, LiveValue::Samples(vec![-1.0, 2.0]))]);
    rig.flush(cx);
    assert!(!writable(&page, cx));
    assert_eq!(rig.value(A).unwrap().samples.as_deref(), Some(&[0.0, 1.0][..]));
    rig.send(A, &[sample(99, LiveValue::Samples(vec![0.0; 1025])), level(4, 0.4)]);
    rig.flush(cx);
    assert!(writable(&page, cx));
    assert_eq!(rig.value(A), Some(Live::number(0.4)));
    assert_eq!(cx.update(|cx| *changed.read(cx)), 3);
    let named = |name: String| Outbound::LivePut { name, seq: 1, value: LiveValue::Number(1.0) };
    rig.send(A, &[named(AUDIO.into()), named(SCREEN.into()), named(String::new()), named("a".repeat(257))]);
    let batch: Vec<_> = (0..256).map(|index| named(format!("extra-{index}"))).collect();
    rig.send(A, &batch);
    rig.flush(cx);
    {
        let bindings = rig.bridge.bindings.borrow();
        assert_eq!(bindings.channels.len(), 256);
        assert!(bindings.channels.contains_key(&key(&A.into(), "extra-254")));
        assert!(!bindings.channels.contains_key(&key(&A.into(), "extra-255")));
    }
    let at = At::new(A, Point::Settings, "extra");
    let extra = cx.new(|_| Page::new(|_| {}));
    draw(&extra, plain("extra-255"), cx);
    rig.bridge.shown.borrow_mut().insert(at.clone());
    cx.update(|cx| rig.bridge.bind(&at, &extra, cx));
    rig.send(A, &[named("extra-255".into()), level(5, 0.5)]);
    rig.flush(cx);
    assert_eq!(cx.update(|cx| extra.read(cx).writers().active().count()), 0);
    assert_eq!(rig.value(A), Some(Live::number(0.5)));
    cx.update(|cx| rig.bridge.unbind(&at, cx));
    assert_eq!(rig.bridge.bindings.borrow().channels.len(), 256);
    rig.load(A, "next", Js, Some(0.1), false);
    rig.flush(cx);
    assert_eq!(rig.value(A), Some(Live::number(0.1)));
    assert_eq!(rig.bridge.bindings.borrow().channels.len(), 1);
}
