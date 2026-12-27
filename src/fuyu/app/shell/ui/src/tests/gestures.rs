use app_shell_core::{
    bar::gestures::{BarGestures, Gesture},
    open::{collapse::Trigger, session::OpenedBy},
    pages::size::{MIN_HEIGHT, MIN_WIDTH, PanelSize},
    settings::IslandSettings,
};
use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext};

use super::{BAR, Bench, bench_with};
use crate::Face;

fn bound(gestures: BarGestures) -> IslandSettings {
    IslandSettings {
        trigger: Trigger::Click,
        gestures,
        ..IslandSettings::default()
    }
}

fn click(bench: &mut Bench<'_>, button: MouseButton, click_count: usize) {
    bench.cx.simulate_event(MouseDownEvent {
        position: BAR,
        modifiers: Modifiers::default(),
        button,
        click_count,
        first_mouse: false,
    });
    bench.cx.simulate_event(MouseUpEvent {
        position: BAR,
        modifiers: Modifiers::default(),
        button,
        click_count,
    });
    bench.redraw();
}

#[gpui::test]
fn a_double_click_does_what_was_chosen_and_does_not_open_the_island(cx: &mut TestAppContext) {
    let mut bench = bench_with(
        cx,
        bound(BarGestures {
            double_click: Gesture::PlayPause,
            ..BarGestures::default()
        }),
    );
    click(&mut bench, MouseButton::Left, 1);
    bench.wait(100);
    click(&mut bench, MouseButton::Left, 2);
    bench.wait(1_000);
    assert_eq!(bench.host.gestures.take(), [Gesture::PlayPause]);
    assert_eq!(bench.face(), Face::Bar);
    click(&mut bench, MouseButton::Left, 1);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    assert!(bench.host.gestures.take().is_empty());
}

#[gpui::test]
fn without_a_double_click_a_click_opens_at_once(cx: &mut TestAppContext) {
    let mut bench = bench_with(cx, bound(BarGestures::default()));
    click(&mut bench, MouseButton::Left, 1);
    assert_eq!(bench.face(), Face::Panel);
}

#[gpui::test]
fn the_middle_button_and_the_wheel_work_on_the_bar_only(cx: &mut TestAppContext) {
    let mut bench = bench_with(
        cx,
        bound(BarGestures {
            double_click: Gesture::PlayPause,
            middle_click: Gesture::Toggle,
            wheel_up: Gesture::VolumeUp,
            wheel_down: Gesture::VolumeDown,
        }),
    );
    click(&mut bench, MouseButton::Left, 1);
    bench.ask(|island, window, cx| island.show(false, window, cx));
    bench.redraw();
    bench.wheel(BAR, 40.0);
    click(&mut bench, MouseButton::Middle, 1);
    assert!(bench.host.gestures.take().is_empty());
    assert_eq!(bench.face(), Face::Bar);
    bench.ask(|island, window, cx| island.show(true, window, cx));
    bench.redraw();
    bench.wheel(BAR, 40.0);
    bench.wheel(BAR, 40.0);
    bench.wait(300);
    bench.wheel(BAR, -40.0);
    let heard = bench.host.gestures.take();
    assert_eq!(heard, [Gesture::VolumeUp, Gesture::VolumeDown]);
    assert_eq!(bench.face(), Face::Bar);
    click(&mut bench, MouseButton::Middle, 1);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    bench.wheel(BAR, 40.0);
    assert!(bench.host.gestures.take().is_empty());
}

#[gpui::test]
fn a_right_click_on_the_bar_opens_its_menu_and_one_on_the_header_the_size_menu(cx: &mut TestAppContext) {
    let mut bench = bench_with(
        cx,
        bound(BarGestures {
            middle_click: Gesture::PlayPause,
            ..BarGestures::default()
        }),
    );
    click(&mut bench, MouseButton::Right, 1);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    let rows = bench.host.menus.take();
    let [rows] = rows.as_slice() else { panic!("{rows:?}") };
    assert!(rows.iter().any(|row| matches!(row, app_shell_native::Row::Command { label, .. } if label == "排列…")));
    bench.ask(|island, window, cx| island.unfold(OpenedBy::Click, window, cx));
    bench.wait(1_000);
    click(&mut bench, MouseButton::Right, 1);
    assert!(bench.shows("紧凑"));
    assert!(bench.host.gestures.take().is_empty());
    bench.keys("escape");
    assert!(!bench.shows("紧凑"));
    assert_eq!(bench.face(), Face::Panel);
    assert!(bench.host.sizes.take().is_empty());
    assert!(bench.host.escapes.take().is_empty());
    click(&mut bench, MouseButton::Right, 1);
    bench.press("紧凑");
    assert!(!bench.shows("紧凑"));
    let compact = PanelSize { width: MIN_WIDTH, height: MIN_HEIGHT };
    assert_eq!(bench.host.sizes.take(), [crate::SizeChange::Page("a".into(), compact)]);
}
