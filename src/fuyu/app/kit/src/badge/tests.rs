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
