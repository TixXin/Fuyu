use super::super::geometry::{anchored_below, shift_custom_position, stage_height_for, STAGE_WINDOW_WIDTH};
use super::super::state::IslandMode;
use super::*;

const W: f64 = STAGE_WINDOW_WIDTH;
const LAPTOP: Screen = Screen { id: 1, frame: (0, 0, 1920, 1080), work: (0, 0, 1920, 1040), scale: 1.0 };
const EXTERNAL: Screen = Screen { id: 2, frame: (1920, 0, 2560, 1440), work: (1920, 0, 2560, 1400), scale: 1.0 };

fn free(x: i32, y: i32) -> IslandPosition {
    IslandPosition::at(x, y)
}

fn bottom(screen: Screen, center: i32) -> IslandPosition {
    let y = screen.work.1 + screen.work.3 - (STAGE_WINDOW_HEIGHT * screen.scale).round() as i32;
    let x = center - half_stage(W, screen.scale);
    IslandPosition { edge: Some(Edge::Bottom), screen: Some(screen.mark()), ..free(x, y) }
}

fn right(screen: Screen, along: f64) -> IslandPosition {
    let stage = (W * screen.scale).round() as i32;
    let x = screen.work.0 + screen.work.2 - stage;
    let y = screen.work.1 + (along * f64::from(screen.work.3)) as i32;
    IslandPosition { edge: Some(Edge::Right), along: Some(along), screen: Some(screen.mark()), ..free(x, y) }
}

fn left(screen: Screen, along: f64) -> IslandPosition {
    let x = screen.work.0;
    let y = screen.work.1 + (along * f64::from(screen.work.3)) as i32;
    IslandPosition { edge: Some(Edge::Left), along: Some(along), screen: Some(screen.mark()), ..free(x, y) }
}

fn at(position: IslandPosition) -> IslandWindowState {
    IslandWindowState { custom_position: Some(position), attached_edge: position.edge, ..IslandWindowState::default() }
}

fn center_x(position: IslandPosition, scale: f64) -> f64 {
    position.center(W, scale).0
}

#[test]
fn an_island_whose_screen_is_away_is_judged_as_if_it_sat_at_home() {
    let home = IslandWindowState { is_tucked: true, mode: IslandMode::Collapsed, ..IslandWindowState::default() };
    let docked = [bottom(EXTERNAL, 3200), IslandPosition { taskbar: true, ..bottom(EXTERNAL, 3200) }, right(EXTERNAL, 0.5)];
    for position in docked {
        let away = settled(IslandWindowState { is_tucked: true, ..at(position) }, &[LAPTOP], W);
        assert_eq!((away.placed_position(), away.attached_edge), (None, None));
        assert!(!anchored_below(away));
        assert!(!super::super::taskbar::wanted(away));
        assert_eq!(stage_height_for(away), stage_height_for(home));
        assert_eq!(away.custom_position, Some(position));
    }
}

#[test]
fn a_saved_place_is_not_touched_while_its_screen_is_away_and_lands_right_when_it_is_back() {
    let half = Screen { scale: 0.5, ..EXTERNAL };
    let saved = free(2400, 300);
    let away = settled(at(saved), &[LAPTOP], W);
    let widened = shift_custom_position(away, -180);
    assert_eq!(widened.custom_position, Some(saved));

    let back = settled(settled(widened, &[LAPTOP], 1180.0), &[LAPTOP, half], 1180.0);
    let landed = back.placed_position().expect("the screen is back");
    assert_eq!(landed.center(1180.0, 0.5).0, center_x(saved, 0.5));
    assert_eq!(landed.y, saved.y);
}

#[test]
fn a_docked_island_stays_on_its_edge_when_its_screen_changes() {
    let larger_text = Screen { scale: 1.5, ..LAPTOP };
    let smaller = Screen { frame: (0, 0, 1280, 720), work: (0, 0, 1280, 680), ..LAPTOP };
    for changed in [larger_text, smaller] {
        for position in [bottom(LAPTOP, 480), IslandPosition { taskbar: true, along: Some(0.3), ..bottom(LAPTOP, 480) }] {
            let after = settled(at(position), &[changed], W);
            let placed = after.placed_position().expect("still docked");
            assert_eq!((after.attached_edge, placed.taskbar, placed.along), (Some(Edge::Bottom), position.taskbar, position.along));
            assert!((center_x(placed, changed.scale) / f64::from(changed.frame.2) - 0.25).abs() < 0.001);
            assert_eq!(after.custom_position, settled(after, &[changed], W).custom_position);
            let restored = settled(after, &[LAPTOP], W).placed_position().expect("still docked");
            assert!((restored.x - position.x).abs() <= 1);
        }
        let after = settled(at(right(LAPTOP, 0.8)), &[changed], W);
        assert_eq!((after.attached_edge, after.placed_position().and_then(side::stored_side)), (Some(Edge::Right), Some((Edge::Right, 0.8))));
    }
}

#[test]
fn a_docked_island_follows_its_own_screen_when_another_becomes_the_main_one() {
    let external_main = Screen { frame: (0, 0, 2560, 1440), work: (0, 0, 2560, 1400), ..EXTERNAL };
    let laptop_beside = Screen { frame: (-1920, 0, 1920, 1080), work: (-1920, 0, 1920, 1040), ..LAPTOP };
    let screens = [laptop_beside, external_main];
    let on_external = settled(at(bottom(EXTERNAL, 1920 + 640)), &screens, W).placed_position().expect("still docked");
    assert_eq!(center_x(on_external, 1.0), 640.0);
    let on_laptop = settled(at(bottom(LAPTOP, 480)), &screens, W).placed_position().expect("still docked");
    assert_eq!(center_x(on_laptop, 1.0), -1440.0);
}

#[test]
fn an_island_docked_on_an_unplugged_main_screen_goes_back_to_it() {
    let main = Screen { frame: LAPTOP.frame, work: LAPTOP.work, ..EXTERNAL };
    let beside = Screen { frame: (1920, 0, 1920, 1080), work: (1920, 0, 1920, 1040), ..LAPTOP };
    let alone = settled(at(bottom(main, 1280)), &[LAPTOP], W);
    assert_eq!(alone.attached_edge, Some(Edge::Bottom));
    let back = settled(alone, &[beside, main], W).placed_position().expect("docked on its own screen");
    assert_eq!(center_x(back, 1.0), 1280.0);
}

#[test]
fn one_of_two_identical_screens_going_away_does_not_dock_the_island_on_the_other() {
    let twin = Screen { frame: (4480, 0, 2560, 1440), work: (4480, 0, 2560, 1400), ..EXTERNAL };
    let docked = settled(at(bottom(twin, 5760)), &[LAPTOP, EXTERNAL, twin], W);
    assert_eq!(docked.placed_position().map(|position| center_x(position, 1.0)), Some(5760.0));
    assert_eq!(settled(docked, &[LAPTOP, EXTERNAL], W).placed_position(), None);
}

#[test]
fn a_place_saved_before_screens_were_recorded_is_found_by_its_coordinates() {
    let old = IslandPosition { screen: None, ..bottom(EXTERNAL, 3200) };
    let placed = settled(at(old), &[LAPTOP, EXTERNAL], W).placed_position().expect("on the external screen");
    assert_eq!((placed.x, placed.y, placed.screen), (old.x, old.y, Some(EXTERNAL.mark())));
    assert_eq!(settled(at(old), &[LAPTOP], W).placed_position(), None);
}

#[test]
fn widening_the_stage_shifts_by_the_scale_of_the_screen_the_island_is_on() {
    let right_200 = Screen { frame: (1920, 0, 3840, 2160), work: (1920, 0, 3840, 2120), scale: 2.0, ..EXTERNAL };
    for screens in [[LAPTOP, right_200], [right_200, LAPTOP]] {
        for (x, home, shift) in [(1400, LAPTOP, -180), (1300, right_200, -360)] {
            let on = dropped_on(free(x, 300), &screens, W, Some(home.scale)).map(|index| screens[index]);
            assert_eq!(on, Some(home));
            let dropped = settled(at(IslandPosition { screen: on.map(Screen::mark), ..free(x, 300) }), &screens, W);
            assert_eq!(shift_between(dropped, &screens, W, 1180.0), Some(shift), "{x} {screens:?}");
            let wide = settled(shift_custom_position(dropped, shift), &screens, 1180.0);
            assert_eq!(shift_between(wide, &screens, 1180.0, W), Some(-shift), "{x} {screens:?}");
        }
    }
    let away = settled(at(free(5000, 300)), &[LAPTOP], W);
    assert_eq!(shift_between(away, &[LAPTOP], W, 1180.0), None);
}

#[test]
fn identical_screens_stacked_on_each_other_are_told_apart() {
    let lower = Screen { frame: (1920, 1440, 2560, 1440), work: (1920, 1440, 2560, 1400), ..EXTERNAL };
    let screens = [LAPTOP, EXTERNAL, lower];
    for position in [bottom(lower, 3200), right(lower, 0.5)] {
        let placed = settled(at(position), &screens, W).placed_position().expect("on the lower screen");
        assert!(placed.y >= 1440, "{placed:?}");
    }
    let mut no_top = bottom(lower, 3200);
    no_top.screen = no_top.screen.map(|mark| PositionScreen { top: None, ..mark });
    assert!(settled(at(no_top), &screens, W).placed_position().is_some_and(|placed| placed.y >= 1440));
}

#[test]
fn what_is_saved_for_one_of_two_identical_screens_does_not_land_on_the_other_after_a_restart() {
    let twin = Screen { frame: (4480, 0, 2560, 1440), work: (4480, 0, 2560, 1400), ..EXTERNAL };
    let dropped = at(bottom(twin, 5760));
    let settled_once = settled(dropped, &[LAPTOP, EXTERNAL, twin], W);
    let saved = to_save_again(dropped, settled_once).expect("the page saves the new mark");
    let stored = serde_json::to_string(&saved).unwrap();
    let restored = settled(at(serde_json::from_str(&stored).unwrap()), &[LAPTOP, EXTERNAL], W);
    assert_eq!((restored.placed_position(), restored.custom_position), (None, Some(saved)));
    let both = settled(restored, &[LAPTOP, EXTERNAL, twin], W);
    assert_eq!(both.placed_position().map(|position| center_x(position, 1.0)), Some(5760.0));
    assert_eq!(to_save_again(settled_once, settled(settled_once, &[LAPTOP, EXTERNAL, twin], W)), None);
}

#[test]
fn a_screen_list_that_is_empty_for_a_moment_decides_nothing() {
    let docked = settled(at(bottom(EXTERNAL, 3200)), &[LAPTOP, EXTERNAL], W);
    let blink = settled(docked, &[], W);
    assert_eq!((blink.placed_position(), blink.attached_edge), (docked.placed_position(), Some(Edge::Bottom)));
}

#[test]
fn a_saved_mark_without_a_top_is_still_read() {
    let old = r#"{"x":550,"y":580,"edge":"bottom","screen":{"id":2,"left":1920,"width":2560,"scale":1.0}}"#;
    let position: IslandPosition = serde_json::from_str(old).unwrap();
    assert_eq!(position.screen.map(|mark| (mark.id, mark.top)), Some((2, None)));
    assert_eq!(serde_json::to_string(&position).unwrap(), old);
}

#[test]
fn an_island_on_one_of_two_identical_screens_follows_it_again_once_the_other_is_gone() {
    let twin = Screen { frame: (4480, 0, 2560, 1440), work: (4480, 0, 2560, 1400), ..EXTERNAL };
    let both = settled(at(bottom(EXTERNAL, 3200)), &[LAPTOP, EXTERNAL, twin], W);
    let alone = settled(both, &[LAPTOP, EXTERNAL], W);
    let saved = to_save_again(both, alone).expect("the page saves the id again");
    let moved = Screen { frame: (0, 0, 2560, 1440), work: (0, 0, 2560, 1400), ..EXTERNAL };
    let beside = Screen { frame: (-1920, 0, 1920, 1080), work: (-1920, 0, 1920, 1040), ..LAPTOP };
    let followed = settled(at(saved), &[beside, moved], W).placed_position().expect("still docked");
    assert_eq!(center_x(followed, 1.0), 1280.0);
}

#[test]
fn unplugging_both_identical_external_screens_does_not_hand_their_place_to_a_different_laptop_screen() {
    let external_main = Screen { id: 2, frame: (0, 0, 2560, 1080), work: (0, 0, 2560, 1040), scale: 1.0 };
    let twin = Screen { id: 2, frame: (2560, 0, 2560, 1080), work: (2560, 0, 2560, 1040), scale: 1.0 };
    let laptop_beside = Screen { id: 1, frame: (-1710, 0, 1710, 1107), work: (-1710, 0, 1710, 1067), scale: 1.0 };
    let laptop_alone = Screen { id: 1, frame: (0, 0, 1710, 1107), work: (0, 0, 1710, 1067), scale: 1.0 };

    for initial in [left(external_main, 0.5), bottom(external_main, 640)] {
        let with_twin = settled(at(initial), &[laptop_beside, external_main, twin], W);
        let cleared = to_save_again(at(initial), with_twin).expect("saves cleared id 0");
        assert_eq!(cleared.screen.map(|mark| mark.id), Some(0));

        let on_laptop_once = settled(at(cleared), &[laptop_alone], W);
        assert_eq!(to_save_again(at(cleared), on_laptop_once), None);
        let on_laptop_twice = settled(on_laptop_once, &[laptop_alone], W);
        assert_eq!(to_save_again(on_laptop_once, on_laptop_twice), None);
        assert_eq!(on_laptop_twice.custom_position.and_then(|pos| pos.screen).map(|mark| (mark.id, mark.width)), Some((0, 2560)));

        let reconnected = settled(on_laptop_twice, &[laptop_beside, external_main], W);
        let placed = reconnected.placed_position().expect("back on external main");
        assert!(placed.x >= 0, "{placed:?}");
        let restored = to_save_again(on_laptop_twice, reconnected).expect("restores external id once unique and matching");
        assert_eq!(restored.screen.map(|mark| mark.id), Some(2));
    }
}

#[test]
fn a_freely_placed_island_on_one_of_two_same_id_screens_with_different_scales_keeps_its_screen_across_restarts() {
    let left_100 = Screen { id: 2, frame: (0, 0, 1920, 1080), work: (0, 0, 1920, 1040), scale: 1.0 };
    let right_200 = Screen { id: 2, frame: (1920, 0, 3840, 2160), work: (1920, 0, 3840, 2120), scale: 2.0 };
    let screens = [left_100, right_200];

    let on = dropped_on(free(1300, 300), &screens, W, Some(2.0)).map(|index| screens[index]);
    assert_eq!(on, Some(right_200));
    assert_eq!(dropped_mark(free(1300, 300), &screens, W, Some(2.0)).map(|mark| mark.id), Some(0));
    let raw_drop = at(IslandPosition { screen: Some(right_200.mark()), ..free(1300, 300) });
    let after_drop = settled(raw_drop, &screens, W);
    assert_eq!(shift_between(after_drop, &screens, W, 1180.0), Some(-360));
    let saved_zero = to_save_again(raw_drop, after_drop).expect("saves cleared id 0 for free placement too");
    assert_eq!(saved_zero.screen.map(|mark| (mark.id, mark.left, mark.width)), Some((0, 1920, 3840)));

    let stored = serde_json::to_string(&saved_zero).unwrap();
    let reloaded = settled(at(serde_json::from_str(&stored).unwrap()), &screens, W);
    assert_eq!(shift_between(reloaded, &screens, W, 1180.0), Some(-360));
    assert_eq!(to_save_again(at(saved_zero), reloaded), None);

    let laptop_smaller = Screen { id: 1, frame: (0, 0, 1710, 1107), work: (0, 0, 1710, 1067), scale: 1.0 };
    let on_laptop = settled(reloaded, &[laptop_smaller], W);
    assert_eq!(to_save_again(reloaded, on_laptop), None);

    let unique_again = settled(reloaded, &[LAPTOP, right_200], W);
    let saved_restored = to_save_again(reloaded, unique_again).expect("restores id 2 once unique and matching");
    assert_eq!(saved_restored.screen.map(|mark| mark.id), Some(2));

    let resized_200 = Screen { id: 2, frame: (1920, 0, 3000, 1800), work: (1920, 0, 3000, 1760), scale: 2.0 };
    let after_resize = settled(at(saved_restored), &[LAPTOP, resized_200], W);
    assert_eq!(shift_between(after_resize, &[LAPTOP, resized_200], W, 1180.0), Some(-360));
}

#[test]
fn an_island_on_one_of_two_identical_screens_keeps_its_share_of_the_width_when_that_screen_changes_size() {
    let main = Screen { id: 2, frame: (0, 0, 2560, 1440), work: (0, 0, 2560, 1400), scale: 1.0 };
    let after_main = Screen { frame: (2560, 0, 2560, 1440), work: (2560, 0, 2560, 1400), ..main };
    let before_main = Screen { frame: (-2560, 0, 2560, 1440), work: (-2560, 0, 2560, 1400), ..main };
    let main_4k = Screen { frame: (0, 0, 3840, 2160), work: (0, 0, 3840, 2120), scale: 1.5, ..main };
    let pushed_right = Screen { frame: (3840, 0, 2560, 1440), work: (3840, 0, 2560, 1400), ..main };
    let after_4k = Screen { frame: (2560, 0, 3840, 2160), work: (2560, 0, 3840, 2120), scale: 1.5, ..main };
    let before_4k = Screen { frame: (-3840, 0, 3840, 2160), work: (-3840, 0, 3840, 2120), scale: 1.5, ..main };

    for (home, twin, changed, twin_after) in [(main, after_main, main_4k, pushed_right), (after_main, main, after_4k, main), (before_main, main, before_4k, main)] {
        let docked = settled(at(bottom(home, home.frame.0 + 1280)), &[home, twin], W);
        let saved = docked.custom_position.expect("still docked");
        assert_eq!(saved.screen.map(|mark| mark.id), Some(0));
        let after = settled(at(saved), &[twin_after, changed], W);
        let placed = after.placed_position().expect("on the same screen");
        assert_eq!(center_x(placed, changed.scale), f64::from(changed.frame.0) + 1920.0, "{changed:?}");
        assert_eq!(placed.screen, Some(PositionScreen { id: 0, ..changed.mark() }));
        assert_eq!(settled(after, &[twin_after, changed], W).custom_position, after.custom_position);
    }
}

#[test]
fn an_island_at_the_bottom_of_one_of_two_identical_screens_stays_there_when_that_screen_gets_smaller() {
    let main = Screen { id: 2, frame: (0, 0, 2560, 1440), work: (0, 0, 2560, 1400), scale: 1.0 };
    let beside = Screen { frame: (2560, 0, 2560, 1440), work: (2560, 0, 2560, 1400), ..main };
    let main_small = Screen { frame: (0, 0, 1920, 1080), work: (0, 0, 1920, 1040), ..main };
    let beside_small = Screen { frame: (1920, 0, 2560, 1440), work: (1920, 0, 2560, 1400), ..main };
    let main_large = Screen { frame: (0, 0, 3840, 2160), work: (0, 0, 3840, 2120), ..main };
    let beside_large = Screen { frame: (3840, 0, 2560, 1440), work: (3840, 0, 2560, 1400), ..main };

    for (center, share) in [(1280, 0.5), (2200, 2200.0 / 2560.0)] {
        let docked = settled(at(bottom(main, center)), &[main, beside], W);
        for steps in [vec![[main_small, beside_small]], vec![[main_large, beside_large], [main, beside]], vec![[main_large, beside_large], [main_small, beside_small]]] {
            let after = steps.iter().fold(docked, |state, screens| settled(state, screens, W));
            let screen = steps.last().unwrap()[0];
            let placed = after.placed_position().expect("still on the main screen");
            assert!((center_x(placed, 1.0) - share * f64::from(screen.frame.2)).abs() <= 1.0, "{placed:?}");
            assert_eq!((placed.y, placed.edge), (bottom(screen, 0).y, Some(Edge::Bottom)));
            assert_eq!(placed.screen, Some(PositionScreen { id: 0, ..screen.mark() }));
        }
    }
}

#[test]
fn an_island_goes_back_to_the_bottom_of_one_of_two_identical_screens_shorter_than_the_laptop() {
    let main = Screen { id: 2, frame: (0, 0, 1920, 1080), work: (0, 0, 1920, 1080), scale: 1.0 };
    let beside = Screen { frame: (1920, 0, 1920, 1080), work: (1920, 0, 1920, 1080), ..main };
    let laptop_beside = Screen { id: 1, frame: (-1728, 0, 1728, 1117), work: (-1728, 0, 1728, 1117), scale: 1.0 };
    let laptop_alone = Screen { frame: (0, 0, 1728, 1117), work: (0, 0, 1728, 1117), ..laptop_beside };

    let docked = settled(at(bottom(main, 960)), &[main, laptop_beside, beside], W);
    let unplugged = settled(docked, &[laptop_alone], W);
    assert_eq!(unplugged.placed_position().map(|position| position.y), Some(bottom(laptop_alone, 0).y));
    let back = settled(unplugged, &[main, laptop_beside, beside], W);
    assert_eq!(back.placed_position(), docked.placed_position());
    assert!(back.placed_position().is_some());
}

#[test]
fn a_main_screen_that_grows_up_to_the_far_edge_of_its_twin_does_not_take_the_twins_island() {
    let main = Screen { id: 2, frame: (0, 0, 1920, 1080), work: (0, 0, 1920, 1040), scale: 1.0 };
    let beside = Screen { frame: (1920, 0, 1920, 1080), work: (1920, 0, 1920, 1040), ..main };
    let main_large = Screen { frame: (0, 0, 3840, 2160), work: (0, 0, 3840, 2120), ..main };
    let pushed = Screen { frame: (3840, 0, 1920, 1080), work: (3840, 0, 1920, 1040), ..main };

    let docked = settled(at(bottom(beside, 2880)), &[main, beside], W);
    let during = settled(docked, &[main_large, pushed], W);
    assert_eq!(during.custom_position.and_then(|position| position.screen), Some(PositionScreen { id: 0, ..beside.mark() }));
    assert_eq!(settled(during, &[main, beside], W).placed_position(), docked.placed_position());
}

#[test]
fn an_island_goes_back_to_its_screen_when_identical_screens_left_one_by_one_and_return_together() {
    let main = Screen { id: 2, frame: (0, 0, 1920, 1080), work: (0, 0, 1920, 1080), scale: 1.0 };
    let beside = Screen { frame: (1920, 0, 1920, 1080), work: (1920, 0, 1920, 1080), ..main };
    let laptop_beside = Screen { id: 1, frame: (-1728, 0, 1728, 1117), work: (-1728, 0, 1728, 1117), scale: 1.0 };
    let laptop_alone = Screen { frame: (0, 0, 1728, 1117), work: (0, 0, 1728, 1117), ..laptop_beside };

    for center in [960, 1440] {
        let docked = settled(at(bottom(main, center)), &[main, laptop_beside, beside], W);
        let one_left = settled(docked, &[main, laptop_beside], W);
        assert_eq!(one_left.custom_position.and_then(|position| position.screen), Some(main.mark()));
        let unplugged = settled(one_left, &[laptop_alone], W);
        let back = settled(unplugged, &[main, laptop_beside, beside], W);
        assert_eq!(back.placed_position(), docked.placed_position());
        assert!(back.placed_position().is_some());
    }
}
