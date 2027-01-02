use super::super::*;

const LAPTOP: Screen = Screen::new(
    1,
    Rect::new(0, 0, 1920, 1080),
    Rect::new(0, 0, 1920, 1040),
    1.0,
);
const BESIDE: Screen = Screen::new(
    2,
    Rect::new(1920, 0, 2560, 1440),
    Rect::new(1920, 0, 2560, 1400),
    1.0,
);
const ROOM: (f64, f64) = (1200.0, 800.0);

fn top_only() -> Stage {
    Stage {
        collapsed_scale: 1.0,
        expanded_scale: 1.0,
        expanded_width: 760.0,
        expanded_height: 600.0,
        resize_reach: ROOM,
        snaps_home: true,
        only_top: true,
        ..Stage::default()
    }
}

fn placed(stage: &Stage, screens: &[Screen]) -> Placement {
    place_sized(stage, screens, 0, ROOM).expect("a screen to sit on")
}

fn dropped(stage: &Stage, screens: &[Screen], middle: i32, top: i32) -> Stage {
    let start = placed(stage, screens);
    let island = start.island_on_screen();
    let by = (
        middle - (island.left + island.width / 2.0) as i32,
        top - island.top as i32,
    );
    let held = begin_drag(&start.stage, start.window).expect("an island that can be dragged");
    let window = Rect {
        left: start.window.left + by.0,
        top: start.window.top + by.1,
        ..start.window
    };
    let moved = drag_moved(&held, (window.left, window.top));
    drop_island(&moved, screens, 0, window, 1.0)
}

fn shown(stage: &Stage, screens: &[Screen]) -> (f64, f64, Option<Edge>) {
    let placed = placed(stage, screens);
    let island = placed.island_on_screen();
    let middle = island.left + island.width / 2.0;
    (middle, island.top, placed.stage.attached_edge)
}

#[test]
fn near_the_top_it_hangs_from_the_edge_and_further_down_it_floats() {
    let screens = [LAPTOP];
    let hung = dropped(&top_only(), &screens, 500, 16);
    assert_eq!(shown(&hung, &screens), (500.0, 0.0, Some(Edge::Top)));
    let floats = dropped(&top_only(), &screens, 500, 17);
    assert_eq!(shown(&floats, &screens), (500.0, 17.0, None));
}

#[test]
fn at_a_side_or_at_the_bottom_it_floats_inside_the_work_area() {
    let screens = [LAPTOP];
    let left = dropped(&top_only(), &screens, 100, 500);
    assert_eq!(left.position.and_then(|position| position.edge), None);
    assert_eq!(shown(&left, &screens), (170.0, 500.0, None));
    let right = dropped(&top_only(), &screens, 1900, 500);
    assert_eq!(shown(&right, &screens), (1750.0, 500.0, None));
    let bottom = dropped(&top_only(), &screens, 600, 1020);
    assert_eq!(bottom.position.and_then(|position| position.edge), None);
    assert_eq!(shown(&bottom, &screens), (600.0, 1002.0, None));
}

#[test]
fn while_dragged_only_the_middle_of_the_top_edge_pulls() {
    let screens = [LAPTOP];
    let start = placed(&top_only(), &screens);
    let held = begin_drag(&start.stage, start.window).expect("dragged");
    let at = |left: i32, top: i32| Rect {
        left,
        top,
        ..start.window
    };
    assert_eq!(aligned_drag(&held, &screens, at(370, 10)), (360, 10));
    assert_eq!(aligned_drag(&held, &screens, at(373, 10)), (373, 10));
    assert_eq!(aligned_drag(&held, &screens, at(370, 300)), (370, 300));
    assert_eq!(aligned_drag(&held, &screens, at(370, 995)), (370, 995));
    assert_eq!(aligned_drag(&held, &screens, at(-430, 508)), (-430, 508));
}

#[test]
fn within_forty_pixels_of_the_home_spot_the_position_is_forgotten() {
    let screens = [LAPTOP, BESIDE];
    let away = dropped(&top_only(), &screens, 500, 300);
    assert!(away.position.is_some());
    assert_eq!(dropped(&away, &screens, 1000, 5).position, None);
    assert_eq!(dropped(&away, &screens, 920, 5).position, None);
    assert!(dropped(&away, &screens, 1001, 5).position.is_some());
    assert!(dropped(&away, &screens, 960, 100).position.is_some());
    assert!(dropped(&away, &screens, 3200, 5).position.is_some());
}

#[test]
fn dropped_with_its_middle_past_every_screen_it_stays_on_the_nearest() {
    let screens = [LAPTOP, BESIDE];
    let left = dropped(&top_only(), &screens, -60, 400);
    assert_eq!(shown(&left, &screens), (170.0, 400.0, None));
    let right = dropped(&top_only(), &screens, 4600, 400);
    assert_eq!(shown(&right, &screens), (4310.0, 400.0, None));
    let corner = dropped(&top_only(), &screens, -60, 4);
    assert_eq!(shown(&corner, &screens), (170.0, 0.0, Some(Edge::Top)));
}

#[test]
fn a_screen_with_another_scale_resizes_the_window_around_the_island() {
    let large = Screen::new(
        3,
        Rect::new(1920, 0, 2880, 1800),
        Rect::new(1920, 0, 2880, 1728),
        1.5,
    );
    let screens = [LAPTOP, large];
    let start = placed(&dropped(&top_only(), &screens, 1700, 960), &screens);
    let held = begin_drag(&start.stage, start.window).expect("dragged");
    let over = Rect {
        left: start.window.left + 1200,
        ..start.window
    };
    let middle = |stage: &Stage, window: Rect| {
        let island = island_area(window.into(), stage);
        (island.left + island.width / 2.0, island.top, island.width)
    };
    let before = middle(&held, over);
    let (stage, window) = drag_at_scale(&drag_moved(&held, (over.left, over.top)), over, 1.5);
    let after = middle(&stage, window);
    assert_eq!((window.width, window.height), (1800, 1200));
    assert!((after.0 - before.0).abs() <= 1.0 && (after.1 - before.1).abs() <= 1.0);
    assert_eq!(after.2, 510.0);
    let landed = drop_island(&stage, &screens, 0, window, 1.5);
    let (shown_middle, shown_top, _) = shown(&landed, &screens);
    assert!((shown_middle - before.0).abs() <= 1.0 && (shown_top - before.1).abs() <= 1.0);
}

#[test]
fn a_panel_opened_at_the_corner_stays_in_the_work_area_and_the_window_stays_put() {
    let screens = [LAPTOP];
    let corner = dropped(&top_only(), &screens, 1700, 960);
    let bar = placed(&corner, &screens);
    let open = placed(
        &Stage {
            mode: Mode::Expanded,
            ..bar.stage
        },
        &screens,
    );
    assert_eq!(open.window, bar.window);
    assert_eq!(
        open.island_on_screen(),
        Area::new(1160.0, 440.0, 760.0, 600.0)
    );
    let shut = placed(
        &Stage {
            mode: Mode::Collapsed,
            ..open.stage
        },
        &screens,
    );
    assert_eq!(shut.island_on_screen(), bar.island_on_screen());
}

#[test]
fn a_size_between_the_bar_and_the_panel_moves_without_a_jump() {
    let screens = [LAPTOP];
    let corner = dropped(&top_only(), &screens, 1700, 960);
    let stage = placed(&corner, &screens).stage;
    let spots: Vec<_> = (0..=100)
        .map(|step| {
            let part = f64::from(step) / 100.0;
            let size = (340.0 + 420.0 * part, 38.0 + 562.0 * part);
            let (left, top) = island_spot(&stage, ROOM, size);
            assert!(left + size.0 <= ROOM.0 && top + size.1 <= ROOM.1);
            (left, top)
        })
        .collect();
    for pair in spots.windows(2) {
        assert!((pair[1].0 - pair[0].0).abs() < 6.0);
        assert!((pair[1].1 - pair[0].1).abs() < 6.0);
    }
}

#[test]
fn dragging_a_bottom_docked_island_to_the_side_keeps_its_screen_below_an_upper_monitor() {
    let upper = Screen::new(
        3,
        Rect::new(0, -1080, 1920, 1080),
        Rect::new(0, -1080, 1920, 1080),
        1.0,
    );
    let screens = [LAPTOP, upper];
    let docked_bottom = dropped(&Stage::default(), &screens, 960, 1010);
    assert_eq!(docked_bottom.attached_edge, Some(Edge::Bottom));

    let docked_left = dropped(&docked_bottom, &screens, 20, 500);
    let (left, top, edge) = {
        let placed = placed(&docked_left, &screens);
        let island = placed.island_on_screen();
        (island.left, island.top, placed.stage.attached_edge)
    };
    assert_eq!(edge, Some(Edge::Left));
    assert_eq!(left, 0.0);
    assert!(top > 0.0, "{top}");
}
