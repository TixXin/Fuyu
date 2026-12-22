use serde_json::{json, Value};

use super::{parse, rewrite};

fn ours() -> Value {
    json!({ "hooks": [{ "type": "command", "command": "ours" }] })
}

fn with_hooks(text: &str) -> Value {
    let mut config = if text.trim().is_empty() { json!({}) } else { parse(text).unwrap() };
    for event in ["Start", "Stop"] {
        let hooks = config.as_object_mut().unwrap().entry("hooks").or_insert_with(|| json!({}));
        let list = hooks.as_object_mut().unwrap().entry(event).or_insert_with(|| json!([]));
        list.as_array_mut().unwrap().push(ours());
    }
    config
}

const LAYOUTS: [&str; 16] = [
    "{\n  \"model\": \"opus\"\n}\n",
    "{\n  \"model\": \"opus\"\n}",
    "{\r\n\t\"model\": \"opus\",\r\n\t\"list\": [1, 2,],\r\n}\r\n",
    "{\"model\":\"opus\"}",
    "{ \"model\": \"opus\", \"b\": [ ] }",
    "\u{feff}{\n    \"z\": 1,\n    \"a\": { \"deep\": true }\n}\n",
    "// top\n{\n  // before\n  \"z\": 1, // after z\n  /* block */\n  \"a\": 2 // after a\n  // the end　\n}\n// tail\n",
    "{\n  \"url\": \"http://x/*no*/\", // yes \"quoted\"\n  \"b\": \"a\\\"//\", /* , */\n}\n",
    "{\n  \"a\": 1,\n  \"b\": 2 }\n",
    "{\n  \"a\": 1\n  , \"b\": 2\n}\n",
    "{\n  \"hooks\": {\n    // mine\n    \"Stop\": [\n      // first\n      { \"hooks\": [{ \"type\": \"command\", \"command\": \"mine\" }] }, // why\n    ],\n  },\n  \"a\": 1,\n}\n",
    "{\n  \"hooks\": {\n    \"Stop\": [{ \"hooks\": [{ \"command\": \"mine\" }] }]\n  }\n}\n",
    "{\"hooks\":{\"Stop\":[{\"hooks\":[{\"command\":\"mine\"}]}]},\"z\":1.50,\"big\":123456789012345678901234567890}",
    "{\n  \"hooks\": {\n    \"Other\": [ /* none */ ]\n  }\n}\n",
    "{\n\n  \"a\": 1,\n\n\n  \"b\": 2\n\n}\n\n",
    "{\n\"a\": 1,\n\"b\": 2\n}\n",
];

#[test]
fn adding_and_taking_away_our_entries_gives_every_byte_back() {
    for text in LAYOUTS {
        let before = parse(text).unwrap();
        let target = with_hooks(text);
        let installed = rewrite(text, &target).unwrap_or_else(|error| panic!("{error}: {text}"));
        assert_eq!(parse(&installed).unwrap(), target, "{installed}");
        assert_eq!(rewrite(&installed, &target).unwrap(), installed);
        assert_eq!(rewrite(&installed, &before).unwrap(), text, "{installed}");
        assert_eq!(installed.contains("\r\n"), installed.contains('\n') && text.contains("\r\n"));
    }
}

#[test]
fn new_entries_follow_the_layout_of_the_file() {
    let text = "{\n    // mine\n    \"model\": \"opus\" // fast\n}\n";
    let next = rewrite(text, &json!({ "model": "opus", "hooks": { "Stop": [1] } })).unwrap();
    assert_eq!(next, "{\n    // mine\n    \"model\": \"opus\", // fast\n    \"hooks\": {\n        \"Stop\": [\n            1\n        ]\n    }\n}\n");
    assert_eq!(rewrite("{\"a\":1}", &json!({ "a": 1, "b": [2] })).unwrap(), "{\"a\":1,\"b\":[2]}");
    assert_eq!(rewrite("{}", &json!({ "b": 2 })).unwrap(), "{\n  \"b\": 2\n}");
    assert_eq!(rewrite("", &json!({ "b": 2 })).unwrap(), "{\n  \"b\": 2\n}\n");
}

#[test]
fn comments_inside_a_removed_entry_stay_in_the_file() {
    let text = "{\n  \"a\": 1,\n  \"hooks\": {\n    // keep me\n    \"Stop\": [\"ours\"] /* and me */\n  }\n}\n";
    let next = rewrite(text, &json!({ "a": 1 })).unwrap();
    assert_eq!(next, "{\n  \"a\": 1\n  // keep me\n  /* and me */\n}\n");
    let text = "{\n  \"a\": 1, // note\n  \"b\": 2 }";
    assert_eq!(rewrite(text, &json!({ "a": 1 })).unwrap(), "{\n  \"a\": 1 // note\n  }");
}

#[test]
fn an_entry_shared_with_the_user_loses_only_our_part() {
    let text = "[\n  { \"matcher\": \"*\", \"hooks\": [\"ours\", /* mine */ \"mine\"] },\n  \"old\"\n]";
    let next = rewrite(text, &json!([{ "matcher": "*", "hooks": ["mine"] }, "new"])).unwrap();
    assert_eq!(next, "[\n  { \"matcher\": \"*\", \"hooks\": [/* mine */ \"mine\"] },\n  \"new\"\n]");
}

#[test]
fn a_change_that_would_cost_comments_is_refused() {
    assert!(rewrite("{ \"a\": [ /* mine */ 1 ] }", &json!({ "a": 2 })).is_err());
    assert!(rewrite("{ \"a\": [ /* mine */ 1 ] }", &json!({ "a": [2, 1] })).is_err());
    assert_eq!(rewrite("{ \"a\": [ 1 ] }", &json!({ "a": [2, 1] })).unwrap(), "{ \"a\": [\n  2,\n  1\n] }".replace("\n  ", "").replace("\n", ""));
}

#[test]
fn only_comments_and_trailing_commas_are_forgiven() {
    assert_eq!(parse("{\"a\": [1, 2,], /* x */ }").unwrap(), json!({ "a": [1, 2] }));
    assert_eq!(parse("{\"a\": 1, \"a\": 2}").unwrap(), json!({ "a": 2 }));
    for broken in ["{,}", "[1,,2]", "{\"a\":1,,}", "{\"a\":,}", "{a:1}", "{\"a\":1", "/* open", "{\"a\":1} x", "// only", "{\"a\": \"x"] {
        assert!(parse(broken).is_err(), "{broken}");
        assert!(rewrite(broken, &json!({ "b": 1 })).is_err(), "{broken}");
    }
}
