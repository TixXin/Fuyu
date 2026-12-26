use std::collections::BTreeMap;

use crate::open::collapse::{
    CollapseMode::{self, Leave, Manual, Outside},
    CollapseRules, Holds, Leaving,
    Trigger::{self, Click, Hover, Preview},
};

fn overrides() -> BTreeMap<String, CollapseMode> {
    [
        ("translation", Manual),
        ("todos", Outside),
        ("music", Leave),
    ]
    .map(|(page, mode)| (page.to_owned(), mode))
    .into()
}

fn check(
    mode: CollapseMode,
    page: &str,
    held: bool,
    expected: impl Fn(CollapseRules<'_>) -> bool,
) -> bool {
    let by_page = overrides();
    expected(CollapseRules {
        mode,
        by_page: &by_page,
        page: Some(page),
        held,
    })
}

const FOCUSED: Leaving = Leaving {
    opened_by_hover: false,
    focused: true,
    quiet: false,
    overlay_open: false,
};
const HOVERED: Leaving = Leaving {
    opened_by_hover: true,
    ..FOCUSED
};

#[test]
fn a_page_can_have_its_own_way_to_close() {
    let mode = |mode, page| {
        let by_page = overrides();
        CollapseRules {
            mode,
            by_page: &by_page,
            page: Some(page),
            held: false,
        }
        .mode()
    };
    assert_eq!(mode(Leave, "translation"), Manual);
    assert_eq!(mode(Leave, "todos"), Outside);
    assert_eq!(mode(Manual, "music"), Leave);
    assert_eq!(mode(Outside, "calendar"), Outside);
}

#[test]
fn leaving_the_panel_closes_it_by_mode_and_by_how_it_was_opened() {
    let unfocused = Leaving {
        focused: false,
        ..FOCUSED
    };
    let on_leave = |mode, page, leaving| check(mode, page, false, |rules| rules.on_leave(leaving));
    assert!(on_leave(Leave, "calendar", FOCUSED));
    assert!(on_leave(Outside, "calendar", HOVERED));
    assert!(!on_leave(Outside, "calendar", FOCUSED));
    assert!(on_leave(Outside, "calendar", unfocused));
    assert!(!on_leave(Manual, "calendar", unfocused));
    assert!(!on_leave(Manual, "calendar", HOVERED));
    assert!(on_leave(Leave, "todos", HOVERED));
    assert!(!on_leave(Leave, "todos", FOCUSED));
    assert!(on_leave(Manual, "music", FOCUSED));
    let held = check(Leave, "calendar", true, |rules| rules.on_leave(FOCUSED));
    assert!(!held);
}

#[test]
fn an_open_card_or_a_quiet_island_does_not_close_on_leave() {
    let card = Leaving {
        overlay_open: true,
        ..HOVERED
    };
    let quiet = Leaving {
        quiet: true,
        ..HOVERED
    };
    for leaving in [card, quiet] {
        assert!(!check(Leave, "calendar", false, |rules| {
            rules.on_leave(leaving)
        }));
    }
}

#[test]
fn losing_the_focus_closes_the_panel_unless_the_page_is_manual_or_held() {
    let on_blur = |mode, page, held| check(mode, page, held, |rules| rules.on_blur());
    assert!(on_blur(Leave, "calendar", false));
    assert!(on_blur(Outside, "calendar", false));
    assert!(!on_blur(Manual, "calendar", false));
    assert!(!on_blur(Leave, "translation", false));
    assert!(on_blur(Manual, "music", false));
    assert!(!on_blur(Outside, "calendar", true));
}

#[test]
fn the_close_button_shows_where_nothing_else_closes_the_panel() {
    let button = |mode, page, held| check(mode, page, held, |rules| rules.shows_button());
    assert!(!button(Leave, "calendar", false));
    assert!(!button(Outside, "calendar", false));
    assert!(button(Manual, "calendar", false));
    assert!(button(Leave, "translation", false));
    assert!(!button(Manual, "music", false));
    assert!(button(Leave, "calendar", true));
}

#[test]
fn a_blank_click_closes_unless_the_page_is_manual() {
    let blank = |mode, page| check(mode, page, false, |rules| rules.on_blank_click());
    assert!(blank(Leave, "calendar"));
    assert!(blank(Outside, "calendar"));
    assert!(!blank(Manual, "calendar"));
    assert!(!blank(Leave, "translation"));
}

#[test]
fn switching_the_trigger_keeps_the_way_each_trigger_used_to_close() {
    for (mode, before, after, expected) in [
        (Outside, Click, Hover, Leave),
        (Leave, Hover, Click, Outside),
        (Leave, Hover, Preview, Outside),
        (Leave, Click, Preview, Leave),
        (Outside, Preview, Click, Outside),
        (Manual, Click, Hover, Manual),
        (Manual, Hover, Click, Manual),
        (Leave, Hover, Hover, Leave),
    ] {
        assert_eq!(mode.after_trigger_change(before, after), expected);
    }
}

#[test]
fn a_new_install_opens_on_hover_and_closes_on_leave() {
    assert_eq!(Trigger::default(), Hover);
    assert_eq!(CollapseMode::default(), Leave);
    assert_eq!(Trigger::from_name("click"), Click);
    assert_eq!(Trigger::from_name("preview"), Preview);
    assert_eq!(CollapseMode::from_name("outside"), Some(Outside));
    assert_eq!(CollapseMode::from_name("auto"), None);
}

#[test]
fn a_page_that_stays_open_does_not_hold_the_others_and_says_when_it_changed() {
    let mut holds = Holds::default();
    assert!(holds.set("translation", true));
    assert!(!holds.set("translation", true));
    assert!(holds.holds(Some("translation")));
    assert!(!holds.holds(Some("todos")) && !holds.holds(None));
    assert!(!holds.set("todos", false));
    assert!(holds.set("translation", false));
    assert!(!holds.holds(Some("translation")));
}
