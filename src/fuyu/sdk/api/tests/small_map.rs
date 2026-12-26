use std::collections::BTreeMap;

use fuyu_api::SmallMap;

#[test]
fn reads_and_keeps_entries_the_way_a_btree_map_does() {
    let text = r#"{"b":2,"c":3,"a":1,"b":20}"#;
    let wanted: BTreeMap<String, u32> = serde_json::from_str(text).unwrap();
    let mut map: SmallMap<String, u32> = serde_json::from_str(text).unwrap();
    assert_eq!(map.entries(), wanted.into_iter().collect::<Vec<_>>());
    assert_eq!(map.insert("c".to_owned(), 30), Some(3));
    assert_eq!(map.remove("a"), Some(1));
    assert_eq!((map.get("a"), map.get("c")), (None, Some(&30)));
    assert!(serde_json::from_str::<SmallMap<String, u32>>("[1]").is_err());
}
