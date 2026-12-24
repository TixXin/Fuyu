use std::time::{Duration, Instant};

use super::super::follow::{LAYOUT_COOLDOWN, LayoutCooldown, may_move, polls_on, sorted_layout};
use super::super::*;
use super::stage;

#[test]
fn the_island_follows_only_when_asked_and_only_while_collapsed() {
    assert_eq!(
        MonitorFollow::from_name("cursor"),
        Some(MonitorFollow::Cursor)
    );
    assert_eq!(
        MonitorFollow::from_name("foreground"),
        Some(MonitorFollow::Foreground)
    );
    assert_eq!(
        MonitorFollow::from_name("primary"),
        Some(MonitorFollow::Primary)
    );
    assert_eq!(MonitorFollow::from_name("all"), None);
    assert_eq!(Stage::default().monitor_follow, MonitorFollow::Primary);

    let left = Rect::new(-1920, 0, 1920, 1080);
    assert!(left.contains((-1, 0)) && left.contains((-1920, 1079)));
    assert!(!left.contains((0, 0)) && !left.contains((-100, 1080)));

    let mut collapsed = stage(Mode::Collapsed, 1.0, DEFAULT_EXPANDED_HEIGHT);
    assert!(may_move(&collapsed));
    collapsed.tucked = true;
    assert!(may_move(&collapsed), "a tucked island follows too");
    collapsed.dragging = true;
    assert!(!may_move(&collapsed));
    assert!(
        !may_move(&stage(Mode::Expanded, 1.0, DEFAULT_EXPANDED_HEIGHT)),
        "an open panel stays under the pointer"
    );
}

#[test]
fn a_display_counts_only_while_the_point_stays_on_it() {
    let external = Rect::new(1710, -200, 2560, 1440);
    assert_eq!(polls_on(None, external), 1);
    assert_eq!(polls_on(Some((external, 1)), external), 2);
    assert_eq!(
        polls_on(Some((Rect::new(0, 0, 1710, 1107), 3)), external),
        1
    );
}

#[test]
fn displays_without_an_area_are_left_out_and_order_does_not_matter() {
    let built_in = Rect::new(0, 0, 1710, 1107);
    let external = Rect::new(1710, -200, 2560, 1440);
    assert_eq!(
        sorted_layout([
            external,
            Rect::new(0, 0, 0, 1080),
            built_in,
            Rect::new(3000, 0, 1920, 0)
        ]),
        vec![built_in, external]
    );
    assert_eq!(
        sorted_layout([built_in, external]),
        sorted_layout([external, built_in])
    );
}

#[test]
fn following_waits_two_seconds_after_the_layout_changes() {
    let start = Instant::now();
    let one = vec![Rect::new(0, 0, 1920, 1080)];
    let two = vec![Rect::new(0, 0, 1920, 1080), Rect::new(1920, 0, 2560, 1440)];
    let mut cooldown = LayoutCooldown::default();
    assert!(cooldown.settled(one.clone(), start));
    assert!(cooldown.settled(one.clone(), start + Duration::from_millis(300)));
    assert!(!cooldown.settled(two.clone(), start + Duration::from_millis(600)));
    assert!(!cooldown.settled(
        two.clone(),
        start + Duration::from_millis(600) + LAYOUT_COOLDOWN - Duration::from_millis(1)
    ));
    assert!(cooldown.settled(
        two.clone(),
        start + Duration::from_millis(600) + LAYOUT_COOLDOWN
    ));
    assert!(!cooldown.settled(one, start + Duration::from_secs(5)));
}
