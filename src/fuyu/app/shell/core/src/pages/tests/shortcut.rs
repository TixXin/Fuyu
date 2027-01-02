use crate::pages::{
    keys::Held,
    layout::Step,
    shortcut::{NEXT, PREVIOUS, digit_modifiers, in_effect, normalize, pressed_cycle, pressed_digit},
};

const NONE: Held = Held {
    ctrl: false,
    alt: false,
    shift: false,
    win: false,
};
const ALT: Held = Held { alt: true, ..NONE };
const CTRL: Held = Held { ctrl: true, ..NONE };

#[test]
fn digit_modifiers_are_ordered_and_fall_back_to_alt() {
    assert_eq!(digit_modifiers("Shift+control"), "Ctrl+Shift");
    assert_eq!(digit_modifiers("option"), "Alt");
    for bad in ["", "Win", "Alt+K", "+"] {
        assert_eq!(digit_modifiers(bad), "Alt", "{bad}");
    }
}

#[test]
fn a_digit_only_counts_with_exactly_the_chosen_modifiers() {
    assert_eq!(pressed_digit("3", ALT, false, "Alt"), Some(3));
    assert_eq!(pressed_digit("0", ALT, false, "Alt"), None);
    assert_eq!(pressed_digit("a", ALT, false, "Alt"), None);
    assert_eq!(pressed_digit("3", ALT, true, "Alt"), None);
    assert_eq!(pressed_digit("3", NONE, false, "Alt"), None);
    assert_eq!(pressed_digit("3", CTRL, false, "Alt"), None);
    let with_win = Held { win: true, ..ALT };
    assert_eq!(pressed_digit("3", with_win, false, "Alt"), None);
}

#[test]
fn page_shortcuts_are_normalized_and_the_systems_own_are_refused() {
    assert_eq!(normalize("shift+ctrl+tab").as_deref(), Some(PREVIOUS));
    assert_eq!(normalize("cmd+k").as_deref(), Some("Win+K"));
    assert_eq!(normalize("command+k").as_deref(), Some("Win+K"));
    assert_eq!(normalize("f13").as_deref(), Some("F13"));
    assert_eq!(normalize("ctrl+arrowleft").as_deref(), Some("Ctrl+Left"));
    for bad in [
        "",
        "Ctrl",
        "K",
        "Alt+Tab",
        "Shift+Alt+Tab",
        "Win+Tab",
        "F25",
    ] {
        assert_eq!(normalize(bad), None, "{bad}");
    }
}

#[test]
fn a_key_with_a_name_turns_the_page_however_it_is_written() {
    for (saved, pressed) in [
        ("Ctrl+PageDown", "pagedown"),
        ("Ctrl+PageUp", "pageup"),
        ("Ctrl+Page Up", "pageup"),
        ("Ctrl+Home", "home"),
        ("Ctrl+End", "end"),
        ("Ctrl+Delete", "delete"),
        ("Ctrl+Del", "delete"),
        ("Ctrl+Backspace", "backspace"),
        ("Ctrl+Insert", "insert"),
        ("Ctrl+Enter", "enter"),
        ("Ctrl+Return", "enter"),
        ("Ctrl+Space", "space"),
        ("Ctrl+Esc", "escape"),
        ("Ctrl+Up", "up"),
        ("Ctrl+Down", "down"),
        ("Ctrl+Left", "left"),
        ("Ctrl+5", "5"),
    ] {
        let step = pressed_cycle(pressed, CTRL, false, saved, PREVIOUS);
        assert_eq!(step, Some(Step::Forward), "{saved}");
        let other = pressed_cycle("tab", CTRL, false, saved, PREVIOUS);
        assert_eq!(other, None, "{saved}");
    }
}

#[test]
fn the_shortcut_in_effect_is_the_saved_one_or_the_usual_one() {
    assert_eq!(in_effect("control+pagedown", NEXT), "Ctrl+PageDown");
    for refused in ["", "K", "Alt+Tab", "Win+Tab"] {
        assert_eq!(in_effect(refused, NEXT), NEXT, "{refused}");
    }
}

#[test]
fn cycling_uses_the_saved_shortcuts_and_the_defaults_for_bad_ones() {
    let back = Held {
        shift: true,
        ..CTRL
    };
    let press = |key, held, repeat| pressed_cycle(key, held, repeat, NEXT, PREVIOUS);
    assert_eq!(press("tab", CTRL, false), Some(Step::Forward));
    assert_eq!(press("tab", back, false), Some(Step::Back));
    assert_eq!(press("tab", CTRL, true), None);
    assert_eq!(press("tab", NONE, false), None);
    let saved = |key, held| pressed_cycle(key, held, false, "Alt+Right", "Alt+Tab");
    assert_eq!(saved("right", ALT), Some(Step::Forward));
    assert_eq!(saved("tab", CTRL), None);
    assert_eq!(saved("tab", back), Some(Step::Back));
}

#[test]
fn empty_keys_never_match_space_and_plus_shortcuts_are_accepted_without_multiple_keys() {
    assert_eq!(pressed_cycle("", CTRL, false, "Ctrl+Space", PREVIOUS), None);
    assert_eq!(
        pressed_cycle(" ", CTRL, false, "Ctrl+Space", PREVIOUS),
        Some(Step::Forward)
    );
    assert_eq!(normalize("Ctrl++").as_deref(), Some("Ctrl++"));
    assert_eq!(normalize("Ctrl+Shift++").as_deref(), Some("Ctrl+Shift++"));
    assert_eq!(
        pressed_cycle("+", CTRL, false, "Ctrl++", PREVIOUS),
        Some(Step::Forward)
    );
    for bad in ["+", "++", "Ctrl+", "Ctrl+++", "Ctrl+A+B", "Ctrl+A++"] {
        assert_eq!(normalize(bad), None, "{bad}");
    }
}
