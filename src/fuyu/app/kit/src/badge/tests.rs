use super::*;

#[test]
fn a_big_count_is_cut_short() {
    assert_eq!(count_text(0), "0");
    assert_eq!(count_text(99), "99");
    assert_eq!(count_text(100), "99+");
}

#[test]
fn keys_are_split_and_named_the_way_the_system_names_them() {
    #[cfg(target_os = "macos")]
    assert_eq!(key_text("Ctrl+Enter"), ["⌘", "↩"]);
    #[cfg(not(target_os = "macos"))]
    assert_eq!(key_text("Ctrl+Enter"), ["Ctrl", "Enter"]);
    assert_eq!(key_text("k"), ["K"]);
    assert_eq!(key_text("escape"), ["Esc"]);
    assert_eq!(key_text("F5"), ["F5"]);
    assert!(key_text("").is_empty());
}

#[test]
fn a_registered_shortcut_is_drawn_with_the_keys_that_are_registered() {
    let drawn = |keys: &str| key_text(&Keys::system_wide(keys).shown());
    #[cfg(target_os = "macos")]
    {
        assert_eq!(drawn("Ctrl+Alt+Y"), ["⌃", "⌥", "Y"]);
        assert_eq!(drawn("Ctrl+Alt+Cmd+Space"), ["⌃", "⌥", "⌘", "Space"]);
        assert_eq!(drawn("Shift+Win+V"), ["⇧", "⌘", "V"]);
        assert_eq!(key_text("Ctrl+Alt+Up"), ["⌥", "⌘", "↑"]);
    }
    #[cfg(not(target_os = "macos"))]
    {
        assert_eq!(drawn("Ctrl+Alt+Y"), ["Ctrl", "Alt", "Y"]);
        assert_eq!(drawn("Shift+Win+V"), ["Shift", "Win", "V"]);
        assert_eq!(key_text("Shift+Ctrl+Up"), ["Shift", "Ctrl", "↑"]);
    }
}

#[gpui::test]
fn a_blinking_badge_stands_still_in_a_still_preview(cx: &mut gpui::TestAppContext) {
    use crate::testing::Seen;
    let draws = std::rc::Rc::new(std::cell::Cell::new(0_usize));
    let count = std::rc::Rc::clone(&draws);
    let cx = crate::testing::show(cx, move |_, cx| {
        count.set(count.get() + 1);
        crate::theme::scope(Theme::of(cx), Badge::new(BadgeKind::Dot).blink(true)).still()
    });
    cx.redraw();
    let settled = draws.get();
    cx.wait(500);
    assert_eq!(draws.get(), settled);
}
