use serde_json::Value;
use std::collections::BTreeMap;

use super::{records_doc, records_from, tombstone_list};
use crate::sync::{layout::Doc, Hlc, Tombstone};

pub fn to_doc(links: &[Value], tombstones: &[Tombstone], device: &str) -> Doc {
    records_doc(links, tombstones, device)
}

pub fn apply(local: &[Value], merged: &Doc) -> (Vec<Value>, Vec<Tombstone>) {
    (records_from(merged, local), tombstone_list(&merged.tombstones))
}

fn text<'a>(value: &'a Value, field: &str) -> &'a str {
    value.get(field).and_then(Value::as_str).unwrap_or_default()
}

fn drop_duplicate_urls(doc: &mut Doc, tick: &mut dyn FnMut() -> Hlc) {
    let mut newest: BTreeMap<String, (Hlc, String)> = BTreeMap::new();
    let mut losers = Vec::new();
    for (id, entry) in &doc.entries {
        let url = text(&entry.value, "url").to_string();
        match newest.get(&url) {
            Some((kept, _)) if *kept >= entry.updated_at => losers.push(id.clone()),
            _ => {
                if let Some((_, previous)) = newest.insert(url, (entry.updated_at.clone(), id.clone())) {
                    losers.push(previous);
                }
            }
        }
    }
    for id in losers {
        doc.entries.remove(&id);
        doc.tombstones.insert(id, tick());
    }
}

fn spread_sort_keys(
    doc: &mut Doc,
    tick: &mut dyn FnMut() -> Hlc,
    key_between: &dyn Fn(Option<&str>, Option<&str>) -> String,
) {
    let mut order: Vec<(String, String)> = doc.entries.iter().map(|(id, entry)| (text(&entry.value, "sortKey").to_string(), id.clone())).collect();
    order.sort();
    let mut previous: Option<String> = None;
    for index in 0..order.len() {
        let key = order[index].0.clone();
        let fine = !key.is_empty() && previous.as_ref().is_none_or(|previous| key > *previous);
        if fine {
            previous = Some(key);
            continue;
        }
        let upper = order[index + 1..].iter().map(|(key, _)| key.as_str()).find(|next| previous.as_deref().is_none_or(|previous| *next > previous));
        let fresh = key_between(previous.as_deref(), upper);
        if let Some(entry) = doc.entries.get_mut(&order[index].1) {
            if let Some(object) = entry.value.as_object_mut() {
                object.insert("sortKey".into(), Value::String(fresh.clone()));
            }
            entry.updated_at = tick();
        }
        previous = Some(fresh);
    }
}

pub fn tidy_with(
    doc: &mut Doc,
    tick: &mut dyn FnMut() -> Hlc,
    key_between: impl Fn(Option<&str>, Option<&str>) -> String,
) {
    drop_duplicate_urls(doc, tick);
    spread_sort_keys(doc, tick, &key_between);
}
