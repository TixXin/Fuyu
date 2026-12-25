use fuyu_libs_edits::json::{add, cut, get, read, remove, set};
use serde_json::json;

const HOOKS: &str = r#"{
  // mine
  "model": "big",
  "hooks": {
    "Stop": [
      { "hooks": [{ "type": "command", "command": "say done" }] },
      { "matcher": "*", "hooks": [{ "type": "command", "command": "/h/fuyu relay stop" }] }
    ],
    "Start": [
      { "hooks": [{ "command": "/h/fuyu relay start" }, { "command": "mine" }] }
    ],
    "End": [
      { "hooks": [{ "command": ["/h/fuyu", "relay"] }] }
    ]
  },
  "last": [1, 2,],
}
"#;

#[test]
fn named_items_are_cut_and_the_rest_keeps_its_bytes() {
    let left = cut(HOOKS, &["hooks"], "/h/fuyu").unwrap();
    assert_eq!(
        read(&left).unwrap()["hooks"],
        json!({
            "Stop": [{ "hooks": [{ "type": "command", "command": "say done" }] }],
            "Start": [{ "hooks": [{ "command": "mine" }] }],
        })
    );
    for kept in ["// mine", "\"last\": [1, 2,],", "say done"] {
        assert!(left.contains(kept), "{kept} is gone from {left}");
    }
    assert_eq!(cut(HOOKS, &["hooks"], "elsewhere").unwrap(), HOOKS);
    assert_eq!(cut(HOOKS, &["nothing", "there"], "fuyu").unwrap(), HOOKS);
    assert!(cut(HOOKS, &["hooks"], " ").is_err());
}

#[test]
fn what_is_added_can_be_cut_again() {
    let before = "{\r\n  \"a\": 1\r\n}\r\n";
    let item = json!({ "matcher": "*", "hooks": [{ "command": "/h/fuyu x" }] });
    let with = add(before, &["hooks", "Stop"], &item).unwrap();
    assert!(!with.replace("\r\n", "").contains('\n'), "{with:?}");
    assert_eq!(add(&with, &["hooks", "Stop"], &item).unwrap(), with);
    assert_eq!(get(&with, &["hooks", "Stop"]).unwrap(), Some(json!([item])));
    let without = cut(&with, &["hooks"], "/h/fuyu").unwrap();
    assert_eq!(read(&without).unwrap(), json!({ "a": 1 }));
}

#[test]
fn a_list_that_was_empty_before_stays() {
    let text =
        r#"{ "hooks": { "A": [{ "matcher": "x", "hooks": [] }], "B": [{ "command": "fuyu" }] } }"#;
    let left = read(&cut(text, &["hooks"], "fuyu").unwrap()).unwrap();
    assert_eq!(
        left["hooks"],
        json!({ "A": [{ "matcher": "x", "hooks": [] }] })
    );
}

#[test]
fn a_key_is_set_and_removed_with_the_objects_it_needed() {
    let before = "\u{feff}{\n  \"a\": 1, // one\n}\n";
    let with = set(
        before,
        &["servers", "fuyu"],
        &json!({ "command": "f", "port": 1.5 }),
    )
    .unwrap();
    assert!(with.starts_with('\u{feff}') && with.contains("// one"));
    assert_eq!(
        get(&with, &["servers", "fuyu", "port"]).unwrap(),
        Some(json!(1.5))
    );
    let changed = set(&with, &["a"], &json!("two")).unwrap();
    assert_eq!(get(&changed, &["a"]).unwrap(), Some(json!("two")));
    let without = remove(&with, &["servers", "fuyu"]).unwrap();
    assert_eq!(read(&without).unwrap(), json!({ "a": 1 }));
    assert_eq!(
        read(&set("", &["a"], &json!(null)).unwrap()).unwrap(),
        json!({ "a": null })
    );
}

#[test]
fn a_text_that_is_not_understood_is_left_alone() {
    for text in ["{", "[1]", "{a: 1}", "{\"a\": 1 \"b\": 2}"] {
        assert!(set(text, &["a"], &json!(1)).is_err(), "{text}");
    }
    assert!(add("{\"a\": 1}", &["a"], &json!(1)).is_err());
    assert!(set("{\"a\": 1}", &["a", "b"], &json!(1)).is_err());
    assert!(set("{}", &[], &json!(1)).is_err());
}

#[test]
fn a_change_never_takes_a_comment_with_it() {
    let text = "{\n  \"env\": { // mine\n    \"A\": \"1\" }\n}\n";
    assert!(set(text, &["env"], &json!({ "B": "2" })).is_err());
    let hooks = "{ \"hooks\": { /* mine */ \"Stop\": [{ \"command\": \"fuyu\" }] } }";
    assert!(cut(hooks, &["hooks"], "fuyu").is_err());
    assert!(remove(hooks, &["hooks", "Stop"]).is_err());
    let apart = "{\n  \"hooks\": {\n    // mine\n    \"Stop\": [{ \"command\": \"fuyu\" }]\n  }\n}\n";
    let left = cut(apart, &["hooks"], "fuyu").unwrap();
    assert!(left.contains("// mine") && !left.contains("command"), "{left}");
}
