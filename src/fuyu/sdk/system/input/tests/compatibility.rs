use fuyu_api::decode;
use fuyu_system_input::{clipboard::{Content, Write}, selection::Selection};

#[test]
fn clipboard_writes_need_a_format() {
    assert!(decode::<Write>(br#"{}"#).is_err());
    assert!(decode::<Write>(br#"{"unrecorded":true}"#).is_err());
    let explicit: Write = decode(br#"{"text":{"inline":""}}"#).unwrap();
    assert_eq!(explicit.content, Content::text(""));
    assert!(!explicit.unrecorded);
}

#[test]
fn new_selection_outcomes_are_not_empty_selections() {
    assert_eq!(decode::<Selection>(br#"{"got":"future","text":"x"}"#).unwrap(), Selection::Unknown);
    assert!(decode::<Selection>(br#"{"got":"text","text":false}"#).is_err());
}
