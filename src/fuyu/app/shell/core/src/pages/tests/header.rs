use crate::pages::header::{HeaderFit, HeaderTabs, beside_notch, menu_max_height};

const WITH_TEXT: [f64; 6] = [52.0, 34.0, 34.0, 34.0, 34.0, 34.0];
const ICONS: [f64; 6] = [34.0; 6];

fn tabs(available: f64) -> HeaderTabs<'static> {
    HeaderTabs {
        available,
        beside_title: 2,
        with_text: &WITH_TEXT,
        icons: &ICONS,
        title_with_text: 0.0,
        title_with_icons: 0.0,
        row_min: 96.0,
        more: 42.0,
        gap: 2.0,
    }
}

fn fit(icons_only: bool, visible: usize) -> HeaderFit {
    HeaderFit {
        icons_only,
        visible,
    }
}

#[test]
fn tabs_keep_their_text_while_the_full_row_fits() {
    assert_eq!(tabs(400.0).fit(), fit(false, 6));
    assert_eq!(tabs(230.0).fit(), fit(false, 6));
}

#[test]
fn tabs_drop_their_text_before_any_of_them_is_hidden() {
    assert_eq!(tabs(227.0).fit(), fit(true, 6));
    assert_eq!(tabs(214.0).fit(), fit(true, 6));
}

#[test]
fn the_title_text_only_fits_in_the_full_layout() {
    let titled = |available| HeaderTabs {
        title_with_text: 40.0,
        ..tabs(available)
    };
    assert_eq!(titled(260.0).fit(), fit(true, 6));
    assert_eq!(titled(270.0).fit(), fit(false, 6));
}

#[test]
fn icon_tabs_that_still_overflow_leave_room_for_the_more_button() {
    assert_eq!(tabs(200.0).fit(), fit(true, 4));
}

#[test]
fn the_row_keeps_its_minimum_width_when_only_the_more_button_is_left() {
    assert_eq!(tabs(166.0).fit(), fit(true, 3));
    assert_eq!(tabs(165.0).fit(), fit(true, 1));
    assert_eq!(tabs(120.0).fit(), fit(true, 0));
}

#[test]
fn an_unmeasured_header_shows_every_tab() {
    assert_eq!(tabs(0.0).fit(), fit(false, 6));
    let empty = HeaderTabs {
        with_text: &[],
        icons: &[],
        ..tabs(300.0)
    };
    assert_eq!(empty.fit(), fit(false, 0));
}

#[test]
fn beside_the_notch_all_tabs_stay_when_they_fit_without_a_more_button() {
    let widths = [54.0, 28.0, 28.0, 28.0, 28.0];
    assert_eq!(beside_notch(210.0, &widths, 42.0, 2.0), 5);
    assert_eq!(beside_notch(174.0, &widths, 42.0, 2.0), 5);
    assert_eq!(beside_notch(210.0, &[], 42.0, 2.0), 0);
}

#[test]
fn beside_the_notch_overflow_reserves_room_for_the_more_button() {
    let mut widths = [28.0; 9];
    widths[0] = 54.0;
    let visible = beside_notch(210.0, &widths, 42.0, 2.0);
    assert_eq!(visible, 4);
    let used: f64 = widths[..visible].iter().sum::<f64>() + visible as f64 * 2.0 + 42.0;
    assert!(used <= 210.0);
}

#[test]
fn a_narrow_last_tab_that_fits_is_never_hidden_behind_a_wider_more_button() {
    assert_eq!(beside_notch(118.0, &[28.0; 4], 42.0, 2.0), 4);
    assert_eq!(beside_notch(110.0, &[28.0; 4], 42.0, 2.0), 2);
}

#[test]
fn a_very_narrow_notch_wing_puts_every_tab_into_the_menu() {
    assert_eq!(beside_notch(50.0, &[54.0, 28.0, 28.0], 42.0, 2.0), 0);
}

#[test]
fn the_overflow_menu_stays_inside_a_short_panel() {
    assert_eq!(menu_max_height(209.0, 40.0), 161.0);
    assert_eq!(menu_max_height(320.0, 40.0), 240.0);
    assert_eq!(menu_max_height(80.0, 40.0), 44.0);
    assert_eq!(menu_max_height(0.0, 40.0), 240.0);
}

#[test]
fn shorter_icon_widths_never_panic_when_tabs_overflow() {
    let uneven = HeaderTabs {
        with_text: &[52.0, 52.0, 52.0, 52.0],
        icons: &[34.0, 34.0],
        row_min: 0.0,
        beside_title: 0,
        ..tabs(80.0)
    };
    let fitted = uneven.fit();
    assert_eq!(fitted, fit(true, 2));
    let cramped = HeaderTabs {
        available: 50.0,
        ..uneven
    };
    assert_eq!(cramped.fit(), fit(true, 0));
}
