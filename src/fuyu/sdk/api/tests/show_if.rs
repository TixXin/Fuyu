use fuyu_api::{Setting, goes_round, is_wanted};
use serde_json::{Value, json};

fn setting(key: &str, kind: &str, default: Value, show_if: Value) -> Setting {
    let mut written = json!({ "key": key, "kind": kind, "title": { "zh": "中", "en": "en" }, "default": default });
    if !show_if.is_null() {
        written["show_if"] = show_if;
    }
    serde_json::from_value(written).unwrap()
}

fn wanted(settings: &[Setting], key: &str) -> bool {
    is_wanted(settings, key, &|setting| setting.default.clone())
}

fn asks(kind: &str, now: Value, show_if: Value) -> bool {
    wanted(&[setting("on", kind, now, Value::Null), setting("it", "text", json!(""), show_if)], "it")
}

#[test]
fn one_value_several_or_none_can_be_asked_for() {
    assert!(asks("choice", json!("b"), json!({ "key": "on", "is": "b" })));
    assert!(!asks("choice", json!("b"), json!({ "key": "on", "is": "a" })));
    assert!(asks("choice", json!("b"), json!({ "key": "on", "is": ["a", "b"] })));
    assert!(!asks("choice", json!("c"), json!({ "key": "on", "is": ["a", "b"] })));
    assert!(asks("toggle", json!(true), json!({ "key": "on" })));
    assert!(!asks("toggle", json!(false), json!({ "key": "on" })));
    assert!(asks("number", json!(1), json!({ "key": "on", "is": 1.0 })));
}

#[test]
fn a_setting_with_several_values_needs_one_of_them() {
    assert!(asks("multi", json!(["a", "c"]), json!({ "key": "on", "is": "c" })));
    assert!(asks("weekday", json!([1, 6]), json!({ "key": "on", "is": [6, 7] })));
    assert!(!asks("multi", json!(["a"]), json!({ "key": "on", "is": "c" })));
    assert!(!asks("multi", json!([]), json!({ "key": "on", "is": "c" })));
}

#[test]
fn a_list_of_conditions_must_all_hold() {
    let both = json!([{ "key": "one" }, { "key": "two", "is": "x" }]);
    let settings = |two: &str| {
        [
            setting("one", "toggle", json!(true), Value::Null),
            setting("two", "text", json!(two), Value::Null),
            setting("it", "text", json!(""), both.clone()),
        ]
    };
    assert!(wanted(&settings("x"), "it"));
    assert!(!wanted(&settings("y"), "it"));
}

#[test]
fn what_hangs_on_a_hidden_setting_is_hidden_too() {
    let chain = |first: bool| {
        [
            setting("third", "toggle", json!(true), json!({ "key": "second" })),
            setting("second", "toggle", json!(true), json!({ "key": "first" })),
            setting("first", "toggle", json!(first), Value::Null),
        ]
    };
    assert!(wanted(&chain(true), "third"));
    assert!(!wanted(&chain(false), "third"));
}

#[test]
fn a_mistake_never_hides_a_setting() {
    let broken = [json!({ "key": "gone" }), json!("on"), json!({ "is": true }), json!({ "key": "on", "not": 1 }), json!({ "key": "on", "is": [] })];
    for show_if in broken {
        assert!(asks("toggle", json!(false), show_if.clone()), "{show_if}");
    }
    let round = [
        setting("a", "toggle", json!(false), json!({ "key": "b" })),
        setting("b", "toggle", json!(false), json!({ "key": "a" })),
        setting("c", "toggle", json!(false), json!({ "key": "a" })),
        setting("d", "toggle", json!(false), json!({ "key": "d" })),
    ];
    assert_eq!(["a", "b", "c", "d"].map(|key| wanted(&round, key)), [true, true, false, true]);
    assert_eq!(["a", "b", "c", "d"].map(|key| goes_round(&round, key)), [true, true, false, true]);
}

#[test]
fn many_conditions_on_top_of_each_other_are_quick() {
    let mut settings = vec![setting("0", "toggle", json!(true), Value::Null)];
    for at in 1..60 {
        let before = (at - 1).to_string();
        let twice = json!([{ "key": before }, { "key": before, "is": [true] }]);
        settings.push(setting(&at.to_string(), "toggle", json!(true), twice));
    }
    assert!(wanted(&settings, "59"));
}

#[test]
fn conditions_survive_being_read_and_written() {
    let written = setting("it", "text", json!(""), json!([{ "key": "on", "is": [1, 2] }]));
    let again: Setting = serde_json::from_str(&serde_json::to_string(&written).unwrap()).unwrap();
    assert_eq!(again, written);
    assert_eq!(again.show_if().unwrap()[0].is, [json!(1), json!(2)]);
}
