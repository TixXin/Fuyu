use fuyu_api::decode;
use fuyu_system_input::{
    clipboard::{Content, Write},
    pointer::{MoveWatch, RegionCrossed, SetRegions},
    selection::{Picked, Selection},
};

#[test]
fn clipboard_writes_need_a_format() {
    assert!(decode::<Write>(br#"{}"#).is_err());
    assert!(decode::<Write>(br#"{"unrecorded":true}"#).is_err());
    let explicit: Write = decode(br#"{"text":{"inline":""}}"#).unwrap();
    assert_eq!(explicit.content, Content::text(""));
    assert!(!explicit.unrecorded);
}

#[test]
fn pointer_and_picked_defaults_stay_compatible() {
    assert_eq!(decode::<SetRegions>(br#"{}"#).unwrap(), SetRegions::default());
    assert_eq!(decode::<MoveWatch>(br#"{}"#).unwrap(), MoveWatch::new());
    let crossed: RegionCrossed = decode(br#"{"id":"top","entered":true,"x":10,"y":0}"#).unwrap();
    assert!(!crossed.left_down);
    let picked: Picked =
        decode(br#"{"selection":{"got":"text","text":"hi"},"at":{"x":12,"y":34}}"#).unwrap();
    assert_eq!(picked.at.bounds, None);
    assert_eq!(picked.app, None);
}

#[test]
fn new_selection_outcomes_are_not_empty_selections() {
    assert_eq!(decode::<Selection>(br#"{"got":"future","text":"x"}"#).unwrap(), Selection::Unknown);
    assert!(decode::<Selection>(br#"{"got":"text","text":false}"#).is_err());
}
