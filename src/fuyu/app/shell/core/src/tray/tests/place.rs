use crate::{
    place::Rect,
    tray::{
        Display, System, display_for, icon_in_points, mac_icon_in_points, place_beside, place_card,
    },
};

const CARD: (f64, f64) = (320.0, 400.0);
const NOWHERE: (i32, i32) = (0, 0);

fn display(area: (i32, i32, i32, i32), work: (i32, i32, i32, i32), scale: f64) -> Display {
    let rect = |(left, top, width, height)| Rect::new(left, top, width, height);
    Display {
        area: rect(area),
        work: rect(work),
        scale,
    }
}

fn icon(left: i32, top: i32, size: i32) -> Option<Rect> {
    Some(Rect::new(left, top, size, size))
}

fn bottom_taskbar() -> Display {
    display((0, 0, 1920, 1080), (0, 0, 1920, 1040), 1.0)
}

fn mac() -> Display {
    display((0, 0, 1512, 982), (0, 37, 1512, 945), 1.0)
}

fn windows(icon: Option<Rect>, pointer: (i32, i32), display: &Display) -> (i32, i32) {
    let at = place_card(System::Windows, icon, pointer, display, CARD);
    (at.left, at.top)
}

fn on_mac(icon: Option<Rect>, pointer: (i32, i32)) -> (i32, i32) {
    let at = place_card(System::Mac, icon, pointer, &mac(), CARD);
    (at.left, at.top)
}

#[test]
fn a_bottom_taskbar_opens_the_card_above_the_icon() {
    let bar = bottom_taskbar();
    assert_eq!(windows(icon(1700, 1050, 24), NOWHERE, &bar), (1552, 632));
    assert_eq!(windows(icon(1880, 1050, 24), NOWHERE, &bar), (1592, 632));
}

#[test]
fn a_top_taskbar_opens_the_card_below_the_icon() {
    let bar = display((0, 0, 1920, 1080), (0, 40, 1920, 1040), 1.0);
    assert_eq!(windows(icon(1700, 8, 24), NOWHERE, &bar), (1552, 48));
}

#[test]
fn side_taskbars_open_the_card_beside_the_icon_and_keep_it_on_screen() {
    let left = display((0, 0, 1920, 1080), (60, 0, 1860, 1080), 1.0);
    assert_eq!(windows(icon(18, 900, 24), NOWHERE, &left), (68, 672));
    let right = display((0, 0, 1920, 1080), (0, 0, 1860, 1080), 1.0);
    assert_eq!(windows(icon(1878, 500, 24), NOWHERE, &right), (1532, 312));
}

#[test]
fn an_icon_in_the_overflow_flyout_still_anchors_the_card() {
    assert_eq!(
        windows(icon(1600, 950, 24), NOWHERE, &bottom_taskbar()),
        (1452, 542)
    );
}

#[test]
fn a_card_with_no_room_on_its_side_turns_over() {
    let bar = bottom_taskbar();
    assert_eq!(windows(icon(1600, 300, 24), NOWHERE, &bar), (1452, 332));
    let left = display((0, 0, 1920, 1080), (60, 0, 1860, 1080), 1.0);
    assert_eq!(windows(icon(1700, 500, 24), NOWHERE, &left), (1372, 312));
}

#[test]
fn an_auto_hidden_taskbar_is_guessed_from_where_the_icon_is() {
    let hidden = display((0, 0, 1920, 1080), (0, 0, 1920, 1080), 1.0);
    let low = Some(Rect::new(1700, 1060, 24, 20));
    assert_eq!(windows(low, NOWHERE, &hidden), (1552, 652));
    assert_eq!(windows(icon(4, 500, 24), NOWHERE, &hidden), (36, 312));
}

#[test]
fn the_card_uses_the_scale_of_the_screen_the_icon_is_on() {
    let second = display((1920, 0, 3840, 2160), (1920, 0, 3840, 2088), 1.5);
    let displays = [bottom_taskbar(), second];
    let anchor = icon(5600, 2100, 36);
    let chosen = display_for(&displays, anchor, NOWHERE).expect("the second screen");
    assert_eq!(chosen.scale, 1.5);
    assert_eq!(
        place_card(System::Windows, anchor, NOWHERE, &chosen, CARD),
        Rect::new(5268, 1476, 480, 600)
    );
}

#[test]
fn without_a_usable_icon_the_pointer_picks_the_screen() {
    let second = display((1920, 0, 1920, 1080), (1920, 0, 1920, 1040), 1.25);
    let displays = [bottom_taskbar(), second];
    let scale = |target, pointer| display_for(&displays, target, pointer).map(|one| one.scale);
    assert_eq!(scale(None, (2000, 1060)), Some(1.25));
    assert_eq!(scale(icon(0, 0, 0), (2000, 1060)), Some(1.25));
    assert_eq!(scale(None, (-10, 10)), Some(1.0));
    assert_eq!(display_for(&[], None, NOWHERE), None);
}

#[test]
fn a_broken_icon_falls_back_to_the_pointer() {
    let bar = bottom_taskbar();
    assert_eq!(windows(icon(0, 0, 0), (1200, 1060), &bar), (1040, 632));
    assert_eq!(windows(None, (1200, 1060), &bar), (1040, 632));
}

#[test]
fn a_card_taller_than_the_screen_is_cut_to_fit() {
    let small = display((0, 0, 1366, 768), (0, 0, 1366, 728), 1.0);
    let tall = place_card(
        System::Windows,
        icon(1200, 736, 24),
        NOWHERE,
        &small,
        (344.0, 900.0),
    );
    assert_eq!((tall.top, tall.bottom()), (8, 720));
}

#[test]
fn the_mac_card_hangs_below_the_menu_bar_right_aligned_to_the_icon() {
    assert_eq!(on_mac(icon(1300, 0, 30), NOWHERE), (1010, 41));
    assert_eq!(on_mac(icon(1480, 0, 30), NOWHERE), (1184, 41));
}

#[test]
fn an_untrustworthy_mac_icon_falls_back_to_the_pointer() {
    for odd in [icon(1300, 500, 30), None, icon(3000, 0, 30)] {
        assert_eq!(on_mac(odd, (1250, 12)), (930, 41));
    }
}

#[test]
fn a_mac_icon_told_in_pixels_is_read_in_points_with_the_real_backing_scale() {
    let told = Rect::new(2600, 0, 60, 74);
    assert_eq!(icon_in_points(told, 2.0), Some(Rect::new(1300, 0, 30, 37)));
    assert_eq!(icon_in_points(told, 1.0), Some(told));
    assert_eq!(icon_in_points(told, 0.0), None);
    assert_eq!(icon_in_points(told, -2.0), None);
    assert_eq!(icon_in_points(told, f64::NAN), None);
    assert_eq!(icon_in_points(Rect::new(20, 0, 0, 24), 1.0), None);

    let plain_mac = display((0, 0, 1920, 1080), (0, 25, 1920, 1055), 1.0);
    let near_left = Rect::new(20, 0, 30, 24);
    assert_eq!(
        mac_icon_in_points(near_left, (22, 10), &[(plain_mac, 1.0)]),
        Some(near_left)
    );
    assert_eq!(
        place_card(
            System::Mac,
            mac_icon_in_points(near_left, (22, 10), &[(plain_mac, 1.0)]),
            (22, 10),
            &plain_mac,
            CARD,
        ),
        Rect::new(8, 29, 320, 400)
    );

    let external_plain = display((1512, 0, 1920, 1080), (1512, 25, 1920, 1055), 1.0);
    let mixed = [(mac(), 2.0), (external_plain, 1.0)];
    assert_eq!(
        mac_icon_in_points(told, (1310, 12), &mixed),
        Some(Rect::new(1300, 0, 30, 37))
    );
    let on_plain = Rect::new(2600, 0, 30, 24);
    assert_eq!(
        mac_icon_in_points(on_plain, (2610, 12), &mixed),
        Some(on_plain)
    );
    assert_eq!(
        mac_icon_in_points(Rect::new(2600, 1400, 60, 48), (1310, 12), &mixed),
        None
    );
}

#[test]
fn the_island_menu_opens_above_an_island_on_the_taskbar_without_covering_it() {
    let island = Rect::new(800, 1044, 240, 32);
    let beside = |pointer| {
        let at = place_beside(island, pointer, &bottom_taskbar(), (240.0, 300.0));
        (at.left, at.top)
    };
    assert_eq!(beside(900), (780, 732));
    assert_eq!(beside(1900), (920, 732));
}

#[test]
fn the_island_menu_opens_below_an_island_at_the_top_and_stays_on_screen() {
    let sharp = display((0, 0, 2880, 1800), (0, 0, 2880, 1800), 2.0);
    let island = Rect::new(20, 10, 400, 70);
    assert_eq!(
        place_beside(island, 40, &sharp, (240.0, 300.0)),
        Rect::new(16, 96, 480, 600)
    );
}
