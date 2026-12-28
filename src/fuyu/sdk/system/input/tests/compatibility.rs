use fuyu_api::decode;
use fuyu_system_input::{
    clipboard::{Content, Write},
    keyboard::{KeyTap, Modifier, TypeText},
    paste::{Key, PasteTo, Pasted, SubmitKey, WindowKey},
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
fn keyboard_and_paste_contracts_preserve_defaults_and_future_outcomes() {
    assert_eq!(decode::<Pasted>(br#""future-outcome""#).unwrap(), Pasted::Unknown);
    assert!(decode::<SubmitKey>(br#""alt-enter""#).is_err());
    assert!(decode::<Key>(br#""enter""#).is_err());
    assert_eq!(decode::<WindowKey>(br#"{"window":7}"#).unwrap(), WindowKey::new(7));
    let targeted: PasteTo = decode(br#"{"window":7,"text":"ok"}"#).unwrap();
    assert!(targeted.preserve_clipboard);
    assert_eq!(targeted.submit, SubmitKey::None);
    assert_eq!(decode::<TypeText>(br#"{"text":"hi"}"#).unwrap(), TypeText::new("hi"));
    let tap: KeyTap = decode(br#"{"key":"a","modifiers":["ctrl"]}"#).unwrap();
    assert_eq!(tap.modifiers, [Modifier::Ctrl]);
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
