use super::*;

#[gpui::test]
fn released_editors_leave_no_keyboard_checks(cx: &mut gpui::TestAppContext) {
    use gpui::ParentElement;
    use crate::{input::{Input, InputSpec}, testing::Seen};
    let visible = Rc::new(std::cell::Cell::new(true));
    let shown = Rc::clone(&visible);
    let cx = crate::testing::show(cx, move |window, cx| {
        let count = if shown.get() { 8 } else { 0 };
        gpui::div().children((0..count).map(|index: usize| window.use_keyed_state(("input", index), cx, |window, cx| Input::new(InputSpec::default(), window, cx))))
    });
    let count = |cx: &mut gpui::VisualTestContext| cx.update(|window, cx| within(window, cx, |room| room.inputs.len()));
    assert_eq!(count(cx), Some(8));
    visible.set(false);
    cx.redraw();
    cx.redraw();
    cx.simulate_keystrokes("a");
    assert_eq!(count(cx), Some(0));
}

#[test]
fn a_closed_list_keeps_letters_but_not_shortcuts() {
    let picking = [KeyContext::parse(PICKING).unwrap()];
    let elsewhere = |keys: &str| belongs_elsewhere(&read(keys).unwrap(), &picking, false, false);
    assert!(elsewhere("K") && elsewhere("Down"));
    assert!(!elsewhere("Ctrl+Z") && !elsewhere("F5"));
    let input = [KeyContext::parse("Input").unwrap()];
    assert!(belongs_elsewhere(&read("Ctrl+Z").unwrap(), &input, false, false));
    assert!(!belongs_elsewhere(&read("Ctrl+Z").unwrap(), &input, false, true));
}

#[test]
fn a_shortcut_is_read_into_keys() {
    let keys = read("Ctrl+Shift+Enter").expect("it has a key");
    assert_eq!(keys.key, "enter");
    assert!(keys.modifiers.shift && (keys.modifiers.control || keys.modifiers.platform));
    assert_eq!(read("Esc").map(|keys| keys.key), Some("escape".to_owned()));
    assert!(read("Ctrl").is_none());
    assert!(read("A+B").is_none());
    assert!(read("").is_none());
}

const WRITTEN: [&str; 14] = [
    "Ctrl+Alt+Y",
    "Control+Alt+Y",
    "Ctrl+Shift+W",
    "Ctrl+Alt+Cmd+Space",
    "Shift+Win+V",
    "Alt+Shift+J",
    "Ctrl+Shift+Tab",
    "Ctrl+Alt+Left",
    "Ctrl+Enter",
    "Ctrl+Backspace",
    "Ctrl+Delete",
    "Ctrl+PageUp",
    "F5",
    "PrintScreen",
];

#[test]
fn what_is_drawn_can_be_read_back_as_the_very_same_keys() {
    for text in WRITTEN {
        for keys in [Keys::system_wide(text), Keys::in_window(text)] {
            let again = Keys::in_window(&keys.shown());
            assert_eq!(again, keys, "{text}");
            assert_eq!(again.caps(), keys.caps(), "{text}");
            assert_eq!(keys.keystroke(), read(&keys.shown()), "{text}");
        }
    }
}

#[test]
fn what_is_registered_is_written_the_way_it_always_was() {
    let written = |text: &str| Keys::system_wide(text).accelerator();
    for text in ["Ctrl+Alt+Y", "Ctrl+Shift+1", "Ctrl+Alt+Win+Space", "Shift+Win+V", "F5", "K"] {
        assert_eq!(written(text).as_deref(), Some(text));
    }
    assert_eq!(written("cmd + shift + v").as_deref(), Some("Shift+Win+v"));
    for text in ["", "Ctrl", "Ctrl+A+B", "Ctrl+Hyper+A"] {
        assert_eq!(written(text), None, "{text}");
    }
}

#[test]
fn the_same_words_mean_other_keys_in_a_window_and_everywhere() {
    let drawn = |text: &str| [Keys::system_wide(text).shown(), Keys::in_window(text).shown()];
    #[cfg(target_os = "macos")]
    {
        assert_eq!(drawn("Ctrl+Alt+Y"), ["⌃⌥Y", "⌥⌘Y"]);
        assert_eq!(drawn("Control+Shift+W"), ["⌃⇧W", "⌃⇧W"]);
        assert_eq!(drawn("Cmd+Shift+Enter"), ["⇧⌘↩", "⇧⌘↩"]);
        assert_eq!(drawn("Win+V"), ["⌘V", "⌘V"]);
        assert_eq!(drawn("Ctrl+Alt+Cmd+Space"), ["⌃⌥⌘Space", "⌥⌘Space"]);
        assert_eq!(drawn("Delete"), ["⌦", "⌦"]);
    }
    #[cfg(not(target_os = "macos"))]
    for text in ["Ctrl+Alt+Y", "Shift+Ctrl+W", "Ctrl+Shift+Enter", "Win+V", "Escape", "Delete", "Ctrl+0", "Alt+Left"] {
        assert_eq!(drawn(text), [text, text]);
    }
    assert_eq!(drawn(""), ["", ""]);
}

#[gpui::test]
fn a_sign_above_a_digit_is_that_digit_with_shift(cx: &mut gpui::TestAppContext) {
    let with_digit = |pressed: &Keystroke| cx.update(|cx| with_digit(pressed, cx));
    let press = |key: &str, modifiers| Keystroke { modifiers, key: key.to_owned(), ..Keystroke::default() };
    for (digit, sign) in ABOVE_DIGITS.iter().enumerate() {
        for held in [Modifiers::control(), Modifiers::alt(), Modifiers::command()] {
            let shifted = Modifiers { shift: true, ..held };
            assert_eq!(with_digit(&press(sign, held)), press(&digit.to_string(), shifted), "{sign}");
        }
    }
    for other in ["ctrl-3", "ctrl-shift-3", "ctrl-shift-k", "ctrl-[", "ctrl-;", "ctrl-tab", "alt-pageup", "f5"] {
        let pressed = Keystroke::parse(other).expect("keys");
        assert_eq!(with_digit(&pressed), pressed, "{other}");
    }
}

#[cfg(not(target_os = "macos"))]
#[test]
fn the_digit_row_is_that_of_the_layout() {
    let row = |alone: [&str; 10], above: [&str; 10]| std::array::from_fn(|at| (alone[at].to_owned(), above[at].to_owned()));
    let digits = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    let german = row(digits, ["=", "!", "\"", "§", "$", "%", "&", "/", "(", ")"]);
    let french = row(["à", "&", "é", "\"", "'", "(", "-", "è", "_", "ç"], digits);
    let read = |row: &[(String, String); 10], key: &str| {
        let pressed = Keystroke { key: key.to_owned(), modifiers: Modifiers::control(), ..Keystroke::default() };
        digit_of_row(&pressed, row).map(|keys| (keys.key, keys.modifiers.shift))
    };
    assert_eq!([read(&german, "&"), read(&german, "/"), read(&german, "3")], [("6", true), ("7", true), ("3", false)].map(|(key, shift)| Some((key.to_owned(), shift))));
    assert_eq!([read(&french, "&"), read(&french, "1"), read(&french, "é")], [("1", false), ("1", true), ("2", false)].map(|(key, shift)| Some((key.to_owned(), shift))));
    assert_eq!([read(&german, "#"), read(&french, "§")], [None, None]);
}

#[cfg(target_os = "macos")]
#[test]
fn the_signs_above_the_digits_are_those_of_the_layout() {
    let german = ["=", "!", "\"", "§", "$", "%", "&", "/", "(", ")"];
    let put_back = |sign: &str| {
        let pressed = Keystroke { key: sign.to_owned(), modifiers: Modifiers::control(), ..Keystroke::default() };
        digit_put_back(&pressed, &german).map(|keys| (keys.key, keys.modifiers))
    };
    let held = Modifiers { shift: true, ..Modifiers::control() };
    assert_eq!(put_back("&"), Some(("6".to_owned(), held)));
    assert_eq!(put_back("§"), Some(("3".to_owned(), held)));
    assert_eq!(put_back("#"), None);
}

#[test]
fn a_sign_alone_and_nonsense_are_drawn_as_they_are() {
    assert_eq!(Keys::in_window("A+B").shown(), "A+B");
    assert_eq!(Keys::in_window("Ctrl").shown(), if MAC { "⌘" } else { "Ctrl" });
    assert_eq!(Keys::system_wide("Ctrl").shown(), if MAC { "⌃" } else { "Ctrl" });
    assert_ne!(Keys::system_wide("Ctrl+A"), Keys::system_wide("Ctrl+B"));
    assert_eq!(Keys::system_wide("Shift+Ctrl+A"), Keys::system_wide("Control+Shift+a"));
}

#[test]
fn plus_is_kept_as_a_key_alone_and_with_modifiers() {
    for text in ["+", "Ctrl++", "Ctrl+Shift++"] {
        for keys in [Keys::system_wide(text), Keys::in_window(text)] {
            let stroke = keys.keystroke().expect("plus has a keystroke");
            assert_eq!(stroke.key, "+", "{text}");
            let again = Keys::in_window(&keys.shown());
            assert_eq!(again, keys, "{text}");
            assert_eq!(again.caps(), keys.caps(), "{text}");
        }
    }
    assert_eq!(Keys::in_window("Ctrl++").shown(), if MAC { "⌘+" } else { "Ctrl++" });
    assert_eq!(Keys::system_wide("Ctrl++").accelerator().as_deref(), Some("Ctrl++"));
}
