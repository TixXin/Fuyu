use super::*;
use serde_json::json;

const LIST: Schema<'static> = Schema::new("todos/v1", 1, &[("title", Kind::Text), ("completed", Kind::Boolean)]);
const SAMPLE: &[u8] = include_bytes!("../../../examples/transfer/sample.json");
const RETURN: &[u8] = include_bytes!("../../../examples/transfer/return.json");
const CONFLICT: &[u8] = include_bytes!("../../../examples/transfer/conflict.json");
const FUTURE: &[u8] = include_bytes!("../../../examples/transfer/bad-version.json");
const INVALID: &[u8] = include_bytes!("../../../examples/transfer/invalid-records.json");

#[test]
fn two_authors_preserve_ids_and_only_add_new_records() {
    let mut local = Vec::new();
    let first = preview(SAMPLE, &[LIST], &local).unwrap();
    assert!(local.is_empty());
    assert_eq!(first.source, "@birch/rust-list");
    assert_eq!((first.new_count, first.unchanged), (2, 0));
    assert_eq!(first.additions[0].key, "9007199254740993");
    assert_eq!(first.additions[1].key, "花园-2");
    assert_eq!(first.additions[1].body, json!({"title":"给绿植浇水","completed":true}));
    local.extend(first.additions);
    let back = preview(RETURN, &[LIST], &local).unwrap();
    assert_eq!(back.source, "@cedar/node-list");
    assert_eq!((back.new_count, back.unchanged), (1, 2));
    assert!(back.conflicts.is_empty());
    local.extend(back.additions);
    let encoded = encode(&LIST, "@cedar/node-list", &local).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&encoded).unwrap(), serde_json::from_slice::<Value>(RETURN).unwrap());
    let again = preview(&encoded, &[LIST], &local).unwrap();
    assert_eq!(again.unchanged, 3);
    assert!(again.additions.is_empty());
}

#[test]
fn a_conflict_blocks_even_the_first_clean_row() {
    let local = decode(SAMPLE, &[LIST]).unwrap().records;
    let before = local.clone();
    let plan = preview(CONFLICT, &[LIST], &local).unwrap();
    assert_eq!((plan.new_count, plan.unchanged), (1, 0));
    assert_eq!(plan.conflicts, ["9007199254740993"]);
    assert!(plan.additions.is_empty());
    assert_eq!(local, before);
    let duplicate = vec![local[0].clone(), local[0].clone()];
    assert!(preview(SAMPLE, &[LIST], &duplicate).is_err());
    assert!(encode(&LIST, "@birch/rust-list", &duplicate).is_err());
}

#[test]
fn only_explicit_service_and_data_versions_are_accepted() {
    let later = Schema::new("todos/v1", 2, LIST.fields);
    assert!(decode(FUTURE, &[LIST]).unwrap_err().is(Failure::UNSUPPORTED));
    assert_eq!(decode(FUTURE, &[LIST, later]).unwrap().data_version, 2);
    assert!(decode(SAMPLE, &[Schema::new("todos/v2", 1, LIST.fields)]).is_err());
    assert!(decode(SAMPLE, &[LIST, LIST]).is_err());
    let mut file: Value = serde_json::from_slice(SAMPLE).unwrap();
    for name in ["format", "service", "dataVersion", "source", "records"] {
        let mut incomplete = file.clone();
        incomplete.as_object_mut().unwrap().remove(name);
        assert!(decode(&serde_json::to_vec(&incomplete).unwrap(), &[LIST]).is_err());
    }
    file["format"] = json!(2);
    assert!(decode(&serde_json::to_vec(&file).unwrap(), &[LIST]).unwrap_err().is(Failure::UNSUPPORTED));
}

#[test]
fn a_bad_last_record_rejects_the_batch() {
    let invalid_rows: Vec<String> = serde_json::from_slice(INVALID).unwrap();
    let header = r#"{"format":1,"service":"todos/v1","dataVersion":1,"source":"@a/list","records":["#;
    let first = r#"{"key":"existing","body":{"title":"A","completed":false}}"#;
    for row in invalid_rows {
        let input = format!("{header}{first},{row}]}}");
        assert!(preview(input.as_bytes(), &[LIST], &[]).is_err(), "{row}");
    }
    let duplicate = format!(r#"{header}] , "sour\u0063e":"@b/list"}}"#);
    assert!(decode(duplicate.as_bytes(), &[LIST]).is_err());
    let extra = Record::new("a", json!({"title":"A","completed":false,"other":1}));
    assert!(encode(&LIST, "@a/list", &[extra]).is_err());
}

#[test]
fn only_safe_integer_tokens_cross_the_boundary() {
    let schema = Schema::new("counts/v1", 1, &[("n", Kind::Integer)]);
    for n in [-9_007_199_254_740_991_i64, 0, 9_007_199_254_740_991] {
        let records = vec![Record::new("a", json!({"n": n}))];
        let bytes = encode(&schema, "@a/counts", &records).unwrap();
        assert_eq!(decode(&bytes, &[schema]).unwrap().records, records);
    }
    let file = r#"{"format":1,"service":"counts/v1","dataVersion":1,"source":"@a/counts","records":[{"key":"a","body":{"n":N}}]}"#;
    for token in ["1e0", "1.00000000000000001", "-0", "9007199254740992", "-9007199254740993"] {
        assert!(decode(file.replace('N', token).as_bytes(), &[schema]).is_err(), "{token}");
    }
}

#[test]
fn limits_count_utf8_bytes_and_reject_trailing_data() {
    let mut bytes = SAMPLE.to_vec();
    bytes.resize(MAX_BYTES, b' ');
    assert!(decode(&bytes, &[LIST]).is_ok());
    bytes.push(b' ');
    assert!(decode(&bytes, &[LIST]).unwrap_err().is(Failure::TOO_LARGE));
    for suffix in [0xff, b'{'] {
        assert!(decode(&[SAMPLE, &[suffix]].concat(), &[LIST]).is_err());
    }
    let mut file: Value = serde_json::from_slice(SAMPLE).unwrap();
    file["records"] = Value::Array(vec![Value::Null; MAX_RECORDS + 1]);
    assert!(decode(&serde_json::to_vec(&file).unwrap(), &[LIST]).unwrap_err().is(Failure::TOO_LARGE));
    let item = Record::new("a", json!({"title":"花".repeat(1366),"completed":true}));
    assert!(encode(&LIST, "@a/list", &[item]).is_err());
}
