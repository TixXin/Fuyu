use std::collections::HashSet;

use super::ClipboardHistoryItem;

pub const MAX_IDS: usize = 1_000;

pub type Removed = Vec<(ClipboardHistoryItem, usize)>;

pub fn checked(ids: Vec<String>) -> Result<Vec<String>, String> {
    if ids.len() > MAX_IDS {
        return Err(format!("Too many entries at once (at most {MAX_IDS})."));
    }
    Ok(ids)
}

pub fn take_items(items: &mut Vec<ClipboardHistoryItem>, ids: &[String]) -> Removed {
    let wanted: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let mut removed = Vec::new();
    let mut kept = Vec::with_capacity(items.len());
    for (index, item) in std::mem::take(items).into_iter().enumerate() {
        if wanted.contains(item.id.as_str()) {
            removed.push((item, index));
        } else {
            kept.push(item);
        }
    }
    *items = kept;
    removed
}

pub fn put_back(items: &mut Vec<ClipboardHistoryItem>, removed: &mut Removed, ids: &[String]) -> bool {
    let wanted: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let (mut back, left): (Removed, Removed) = std::mem::take(removed).into_iter().partition(|(item, _)| wanted.contains(item.id.as_str()));
    *removed = left;
    back.sort_by_key(|(_, index)| *index);
    let restored = !back.is_empty();
    for (item, index) in back {
        if items.iter().any(|existing| existing.id == item.id) {
            continue;
        }
        let index = index.min(items.len());
        items.insert(index, item);
    }
    restored
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str) -> ClipboardHistoryItem {
        serde_json::from_value(serde_json::json!({
            "id": id, "kind": "text", "hash": id, "createdAt": 0, "copiedAt": 0, "preview": id, "text": id
        }))
        .expect("item")
    }

    fn ids(items: &[ClipboardHistoryItem]) -> Vec<&str> {
        items.iter().map(|item| item.id.as_str()).collect()
    }

    fn strings(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    #[test]
    fn several_entries_come_out_and_go_back_where_they_were() {
        let mut items: Vec<_> = ["a", "b", "c", "d", "e"].into_iter().map(item).collect();
        let mut removed = take_items(&mut items, &strings(&["d", "b", "missing", "a"]));
        assert_eq!(ids(&items), ["c", "e"]);
        assert_eq!(removed.iter().map(|(item, index)| (item.id.as_str(), *index)).collect::<Vec<_>>(), [("a", 0), ("b", 1), ("d", 3)]);
        assert!(put_back(&mut items, &mut removed, &strings(&["a", "b", "d"])));
        assert_eq!(ids(&items), ["a", "b", "c", "d", "e"]);
        assert!(removed.is_empty());
    }

    #[test]
    fn restoring_keeps_what_was_not_asked_for_and_skips_duplicates() {
        let mut items: Vec<_> = ["a", "b", "c"].into_iter().map(item).collect();
        let mut removed = take_items(&mut items, &strings(&["a", "c"]));
        items.push(item("c"));
        assert!(put_back(&mut items, &mut removed, &strings(&["c"])));
        assert_eq!(ids(&items), ["b", "c"]);
        assert_eq!(removed.len(), 1);
        assert!(!put_back(&mut items, &mut removed, &strings(&["zzz"])));
        assert!(put_back(&mut items, &mut removed, &strings(&["a"])));
        assert_eq!(ids(&items), ["a", "b", "c"]);
    }

    #[test]
    fn a_single_id_still_works_and_too_many_are_refused() {
        let mut items: Vec<_> = ["a", "b"].into_iter().map(item).collect();
        let removed = take_items(&mut items, &strings(&["b"]));
        assert_eq!((ids(&items), removed[0].1), (vec!["a"], 1));
        assert!(checked(vec![String::new(); MAX_IDS + 1]).is_err());
        assert!(checked(vec![String::new(); MAX_IDS]).is_ok());
    }
}
