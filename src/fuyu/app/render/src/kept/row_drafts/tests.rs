use super::*;

fn entry(key: &str, len: usize) -> Draft {
    Draft {
        owner: ("items".into(), "one".into()),
        revision: 1,
        key: key.into(),
        on: "write".into(),
        submit: "send".into(),
        send: SendWhen::Enter,
        initial: "原文".into(),
        known: "旧值".into(),
        text: "a".repeat(len).into(),
        edited: false,
    }
}

#[test]
fn the_entry_limit_evicts_old_drafts_and_leaves_the_latest_usable_once() {
    let mut drafts = RowDrafts::default();
    for i in 0..=MAX_DRAFTS {
        assert!(drafts.store(entry(&i.to_string(), 1)));
    }
    assert!(drafts.take("0").is_none());
    assert!(drafts.take("1").is_some());
    let newest = MAX_DRAFTS.to_string();
    assert_eq!(drafts.take(&newest).unwrap().text, "a");
    assert!(drafts.take(&newest).is_none());
    drafts.forget("items");
    assert!(drafts.waiting.is_empty());
    assert_eq!(drafts.bytes, 0);
}

#[test]
fn the_byte_limit_includes_the_evidence_and_does_not_evict_for_an_oversize_field() {
    let mut drafts = RowDrafts::default();
    assert!(drafts.store(entry("a", MAX_BYTES / 2)));
    assert!(drafts.store(entry("b", MAX_BYTES / 2)));
    assert!(drafts.take("a").is_none());
    let mut oversize = entry("long", 0);
    oversize.on = "字".repeat(MAX_BYTES / 3).into_boxed_str();
    assert!(!drafts.store(oversize));
    assert!(drafts.take("long").is_none());
    assert!(drafts.take("b").is_some());
    assert_eq!(drafts.bytes, 0);
}
