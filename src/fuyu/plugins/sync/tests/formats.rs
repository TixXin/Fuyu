use serde_json::json;
use sync::{
    clock::{Hlc, Tombstone, tombstones_in, tombstones_value},
    layout::{DocFile, Meta, encode_plain, parse, pretty},
};

#[test]
fn the_header_keeps_the_fields_it_does_not_know_in_the_same_place() {
    let text = "{\n  \"schemaVersion\": 1,\n  \"app\": \"fuyu\",\n  \"createdAt\": 7,\n  \"later\": {\n    \"on\": true\n  },\n  \"ours\": [\n    1,\n    2\n  ]\n}\n";
    let meta: Meta = parse(text.as_bytes()).unwrap();
    assert_eq!((meta.schema_version, meta.created_at, meta.extra.len()), (1, 7, 2));
    assert_eq!(String::from_utf8(encode_plain(&meta).unwrap()).unwrap(), text);

    let marked: Meta = parse(b"\xEF\xBB\xBF{\"app\":\"fuyu\",\"schemaVersion\":1,\"encryption\":null}").unwrap();
    assert_eq!((marked.created_at, marked.encryption), (0, None));
    assert!(parse::<Meta>(br#"{"app":"fuyu"}"#).is_err());
}

#[test]
fn a_category_file_is_written_field_for_field_as_before() {
    let text = "{\n  \"schemaVersion\": 1,\n  \"category\": \"links\",\n  \"deviceId\": \"deva000000000001\",\n  \"writtenAt\": 7,\n  \"entries\": {},\n  \"tombstones\": {}\n}\n";
    let file: DocFile = parse(text.as_bytes()).unwrap();
    assert_eq!(String::from_utf8(encode_plain(&file).unwrap()).unwrap(), text);
    let with_more = br#"{"schemaVersion":1,"category":"links","deviceId":"d","entries":{},"tombstones":{},"later":3}"#;
    assert!(parse::<DocFile>(with_more).is_ok());
}

#[test]
fn deletion_records_written_by_hand_match_the_derived_form() {
    let stones = vec![Tombstone {
        id: "a".into(),
        deleted_at: Hlc::from_millis(1_800_000_000_000, "deva000000000001"),
        device_id: "deva000000000001".into(),
    }];
    let value = tombstones_value(&stones);
    assert_eq!(value, serde_json::to_value(&stones).unwrap());
    assert_eq!(tombstones_in(Some(&value)), stones);
    assert!(tombstones_in(Some(&json!("broken"))).is_empty() && tombstones_in(None).is_empty());
}

#[test]
fn files_are_laid_out_byte_for_byte_as_serde_json_lays_them_out() {
    let value = json!({
        "empty": {}, "none": [], "nested": [[], [{}], [1, -2.5e30, null, true]],
        "text": "a \"quoted\" \\ back\\slash, {not: [structure]}\n\t\u{1}end\\",
        "k:,{": "浮屿",
    });
    assert_eq!(pretty(&value).unwrap(), serde_json::to_vec_pretty(&value).unwrap());
    for alone in [json!("x"), json!([]), json!({}), json!(0)] {
        assert_eq!(pretty(&alone).unwrap(), serde_json::to_vec_pretty(&alone).unwrap());
    }
}
