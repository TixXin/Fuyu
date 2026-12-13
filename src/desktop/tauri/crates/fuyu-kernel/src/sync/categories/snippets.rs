use serde_json::Value;

use super::{records_doc, records_from, tombstone_list};
use crate::sync::{layout::Doc, Tombstone};

pub fn to_doc(snippets: &[Value], tombstones: &[Tombstone], device: &str) -> Doc {
    records_doc(snippets, tombstones, device)
}

pub fn apply(local: &[Value], merged: &Doc) -> (Vec<Value>, Vec<Tombstone>) {
    (records_from(merged, local), tombstone_list(&merged.tombstones))
}
