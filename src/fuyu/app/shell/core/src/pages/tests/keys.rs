use crate::pages::{
    keys::{Focus, Held, KeyAction, KeyPress, action, escape_closes},
    layout::Step,
};

const NEXT: Option<KeyAction> = Some(KeyAction::Turn(Step::Forward));
const PREVIOUS: Option<KeyAction> = Some(KeyAction::Turn(Step::Back));

fn key(key: &str) -> KeyPress<'_> {
    KeyPress {
        key,
        ..KeyPress::default()
    }
}

fn held(name: &str) -> Held {
    Held {
        ctrl: name == "ctrl",
        alt: name == "alt",
        shift: name == "shift",
        win: name == "win",
    }
}

fn plain(press: &KeyPress<'_>, expanded: bool) -> Option<KeyAction> {
    action(press, expanded, Focus::Nothing)
}

#[test]
fn in_the_panel_left_and_right_turn_the_page_and_up_closes_it() {
    assert_eq!(plain(&key("left"), true), PREVIOUS);
    assert_eq!(plain(&key("right"), true), NEXT);
    assert_eq!(plain(&key("up"), true), Some(KeyAction::Collapse));
    assert_eq!(plain(&key("down"), true), None);
    assert_eq!(plain(&key("enter"), true), None);
}

#[test]
fn on_the_bar_down_and_enter_open_it_and_nothing_else_does() {
    assert_eq!(plain(&key("down"), false), Some(KeyAction::Open));
    assert_eq!(plain(&key("enter"), false), Some(KeyAction::Open));
    assert_eq!(plain(&key("up"), false), None);
    assert_eq!(plain(&key("right"), false), None);
}

#[test]
fn modifier_combinations_stay_with_the_shortcuts_that_own_them() {
    for name in ["ctrl", "alt", "shift", "win"] {
        let press = |key| KeyPress {
            key,
            held: held(name),
            ..KeyPress::default()
        };
        assert_eq!(plain(&press("right"), true), None, "{name}");
        assert_eq!(plain(&press("down"), false), None, "{name}");
        let tab = if name == "shift" { PREVIOUS } else { None };
        assert_eq!(plain(&press("tab"), true), tab, "{name}");
    }
}

#[test]
fn in_the_panel_tab_turns_to_the_next_page() {
    assert_eq!(plain(&key("tab"), true), NEXT);
    assert_eq!(plain(&key("tab"), false), None);
}

#[test]
fn tab_turns_the_page_from_a_list_but_not_out_of_a_filled_text_box() {
    assert_eq!(action(&key("tab"), true, Focus::ArrowOwner), NEXT);
    assert_eq!(action(&key("right"), true, Focus::ArrowOwner), None);
    assert_eq!(action(&key("tab"), true, Focus::EmptyText), NEXT);
    assert_eq!(action(&key("tab"), true, Focus::FilledText), None);
}

#[test]
fn a_held_key_turns_only_one_page() {
    let press = KeyPress {
        repeat: true,
        ..key("right")
    };
    assert_eq!(plain(&press, true), None);
}

#[test]
fn keys_a_control_handled_or_the_ime_is_composing_are_left_alone() {
    let handled = KeyPress {
        handled: true,
        ..key("up")
    };
    let composing = |name| KeyPress {
        composing: true,
        ..key(name)
    };
    assert_eq!(plain(&handled, true), None);
    assert_eq!(plain(&composing("left"), true), None);
    assert_eq!(plain(&composing("enter"), false), None);
}

#[test]
fn an_empty_text_box_does_not_stop_the_arrows_and_a_filled_one_keeps_its_keys() {
    let collapse = Some(KeyAction::Collapse);
    assert_eq!(action(&key("right"), true, Focus::EmptyText), NEXT);
    assert_eq!(action(&key("up"), true, Focus::EmptyText), collapse);
    assert_eq!(action(&key("right"), true, Focus::FilledText), None);
    assert_eq!(action(&key("left"), true, Focus::FilledText), None);
}

#[test]
fn fields_whose_arrows_change_a_value_keep_them() {
    assert_eq!(action(&key("right"), true, Focus::ValueField), None);
}

#[test]
fn enter_on_a_button_presses_the_button() {
    let open = Some(KeyAction::Open);
    assert_eq!(action(&key("enter"), false, Focus::Pressable), None);
    assert_eq!(action(&key("down"), false, Focus::Pressable), open);
    assert_eq!(action(&key("down"), false, Focus::EmptyText), None);
}

#[test]
fn escape_closes_the_panel_unless_something_else_takes_it() {
    assert!(escape_closes(&key("escape"), false));
    assert!(!escape_closes(&key("escape"), true));
    assert!(!escape_closes(&key("enter"), false));
    let composing = KeyPress {
        composing: true,
        ..key("escape")
    };
    assert!(!escape_closes(&composing, false));
}
