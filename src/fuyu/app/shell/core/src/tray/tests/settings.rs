use crate::tray::{TraySettings, TrayStyle};

fn read(text: &str) -> TraySettings {
    let read: TraySettings = serde_json::from_str(text).expect("odd values are left out");
    read.cleaned()
}

#[test]
fn the_style_falls_back_to_the_shortcuts_one() {
    assert_eq!(read(r#"{"style":"status"}"#).style, TrayStyle::Status);
    assert_eq!(read(r#"{"style":"compact"}"#).style, TrayStyle::Compact);
    for odd in ["{}", r#"{"style":null}"#, r#"{"style":"\"status\""}"#] {
        assert_eq!(read(odd).style, TrayStyle::Entry, "{odd}");
    }
}

#[test]
fn the_icon_stays_unless_the_file_clearly_hides_it() {
    assert!(!read(r#"{"visible":false}"#).visible);
    for shown in ["{}", r#"{"visible":true}"#, r#"{"visible":"no"}"#] {
        assert!(read(shown).visible, "{shown}");
    }
}

#[test]
fn a_broken_list_of_cards_means_none_and_leaves_the_rest_alone() {
    for none in ["{}", r#"{"cards":null}"#, r#"{"cards":{"a":1}}"#] {
        assert!(read(none).cards.is_empty(), "{none}");
    }
    let mixed = read(r#"{"visible":false,"cards":["ann.a","",3,"ann.a","ann.b"]}"#);
    assert_eq!(mixed.cards, ["ann.a", "ann.b"]);
    assert!(!mixed.visible);
}

#[test]
fn what_is_saved_reads_back_the_same() {
    let settings = TraySettings {
        visible: false,
        style: TrayStyle::Compact,
        cards: vec!["ann.b".to_owned(), "ann.a".to_owned()],
    };
    let text = serde_json::to_string(&settings).expect("it can be saved");
    assert_eq!(
        text,
        r#"{"visible":false,"style":"compact","cards":["ann.b","ann.a"]}"#
    );
    assert_eq!(read(&text), settings);
}
