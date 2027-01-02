use app_shell_core::{
    place::{Edge, MonitorFollow},
    settings::IslandSettings,
};
use app_shell_native::{Pixels as Area, Point as Spot, Screen};
use gpui::TestAppContext;

use super::{MIDDLE, desktop_with, screen};

#[gpui::test]
fn docked_bottom_and_outer_edge_follow_across_screens_without_overwriting_saved_position(
    cx: &mut TestAppContext,
) {
    let settings = IslandSettings {
        screen: MonitorFollow::Cursor,
        ..crate::tests::plain()
    };
    let mut desktop = desktop_with(cx, settings.clone(), None);
    desktop
        .screens
        .borrow_mut()
        .push(screen("two", 1920, false));
    desktop.bench.ask(|island, _, cx| island.sit(cx));

    desktop.drag((960, 10), (960, 1030));
    let saved_bottom = desktop
        .bench
        .ask(|island, _, _| island.position())
        .expect("docked at bottom");
    assert_eq!(saved_bottom.edge, Some(Edge::Bottom));
    desktop.told();

    desktop.cursor.set(Spot { x: 2500, y: 500 });
    for _ in 0..3 {
        desktop.bench.wait(300);
    }
    let (middle, top) = desktop.middle_and_top();
    assert_eq!(middle, 1920.0 + MIDDLE);
    assert!(top > 900.0, "{top}");
    assert_eq!(
        desktop.bench.ask(|island, _, _| island.position()),
        Some(saved_bottom)
    );
    assert!(desktop.told().is_empty());

    desktop.unfold();
    assert_eq!(desktop.middle_and_top().0, 1920.0 + MIDDLE);
    desktop.fold();
    assert_eq!(
        desktop.bench.ask(|island, _, _| island.position()),
        Some(saved_bottom)
    );
    assert!(desktop.told().is_empty());

    let upper = Screen {
        area: Area::new(0, -1080, 1920, 1080),
        work: Area::new(0, -1080, 1920, 1080),
        ..screen("upper", 0, false)
    };
    *desktop.screens.borrow_mut() = vec![screen("one", 0, true), upper];
    desktop.cursor.set(Spot { x: 500, y: 500 });
    desktop.bench.ask(|island, _, cx| island.screens_changed(cx));
    desktop.drag((960, 1020), (8, 500));
    let saved_left = desktop
        .bench
        .ask(|island, _, _| island.position())
        .expect("docked at left");
    assert_eq!(saved_left.edge, Some(Edge::Left));
    desktop.told();

    desktop.cursor.set(Spot { x: 500, y: -500 });
    for _ in 0..3 {
        desktop.bench.wait(300);
    }
    let (left, top, _, _) = desktop.shown();
    assert_eq!(left, 0.0);
    assert!(top < 0.0, "{top}");
    assert_eq!(
        desktop.bench.ask(|island, _, _| island.position()),
        Some(saved_left)
    );
    assert!(desktop.told().is_empty());

    desktop.bench.ask(|island, _, cx| {
        island.set_settings(
            IslandSettings {
                screen: MonitorFollow::Primary,
                ..settings
            },
            cx,
        );
    });
    let (left, top, _, _) = desktop.shown();
    assert_eq!(left, 0.0);
    assert!(top > 0.0, "{top}");
    assert_eq!(
        desktop.bench.ask(|island, _, _| island.position()),
        Some(saved_left)
    );
    assert!(desktop.told().is_empty());
}
