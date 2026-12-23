use std::collections::BTreeSet;

use serde_json::{Map, Value};

pub fn merge(current: Option<&str>, before: Option<&str>, after: Option<&str>, tidied: &[String]) -> Option<String> {
    let after = after?;
    let Some(current) = current else { return Some(after.to_owned()) };
    if current == after || before == Some(current) {
        return Some(after.to_owned());
    }
    let parse = |text: &str| serde_json::from_str::<Value>(text).ok();
    let (Some(now), Some(next)) = (parse(current), parse(after)) else { return Some(after.to_owned()) };
    let merged = merge_value(&now, before.and_then(parse).as_ref(), &next, tidied);
    Some(if merged == next {
        after.to_owned()
    } else if merged == now {
        current.to_owned()
    } else {
        merged.to_string()
    })
}

fn merge_value(current: &Value, before: Option<&Value>, after: &Value, tidied: &[String]) -> Value {
    match (current, after) {
        (Value::Object(current), Value::Object(after)) => {
            let empty = Map::new();
            merge_fields(current, before.and_then(Value::as_object).unwrap_or(&empty), after, tidied)
        }
        _ => merge_list(current, before, after).unwrap_or_else(|| after.clone()),
    }
}

fn merge_fields(current: &Map<String, Value>, before: &Map<String, Value>, after: &Map<String, Value>, tidied: &[String]) -> Value {
    let mut merged = current.clone();
    let fields: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    for field in fields {
        let (old, new) = (before.get(field), after.get(field));
        if old == new || (tidied.contains(field) && current.get(field) != old) {
            continue;
        }
        match (new, current.get(field)) {
            (Some(new), Some(now)) => merged.insert(field.clone(), merge_list(now, old, new).unwrap_or_else(|| new.clone())),
            (Some(new), None) => merged.insert(field.clone(), new.clone()),
            (None, _) => merged.remove(field),
        };
    }
    Value::Object(merged)
}

fn id_of(item: &Value) -> Option<&str> {
    item.get("id").or_else(|| item.get("process"))?.as_str()
}

fn by_id(list: &Value) -> Option<Vec<(&str, &Value)>> {
    let items = list.as_array()?;
    let listed: Vec<(&str, &Value)> = items.iter().filter_map(|item| Some((id_of(item)?, item))).collect();
    let ids: BTreeSet<&str> = listed.iter().map(|(id, _)| *id).collect();
    (ids.len() == items.len()).then_some(listed)
}

fn merge_list(current: &Value, before: Option<&Value>, after: &Value) -> Option<Value> {
    let (now, new) = (by_id(current)?, by_id(after)?);
    let old = before.map_or_else(|| Some(Vec::new()), by_id)?;
    let find = |list: &[(&str, &Value)], id: &str| list.iter().find(|(item, _)| *item == id).map(|(_, value)| (*value).clone());
    let ids = |list: &[(&str, &Value)]| list.iter().map(|(id, _)| (*id).to_owned()).collect::<Vec<_>>();
    let reordered = ids(&old) != ids(&new);
    let (first, second) = if reordered { (ids(&new), ids(&now)) } else { (ids(&now), ids(&new)) };
    let mut merged: Vec<Value> = Vec::new();
    let mut placed = BTreeSet::new();
    for id in first.into_iter().chain(second) {
        if !placed.insert(id.clone()) {
            continue;
        }
        let (old, new, now) = (find(&old, &id), find(&new, &id), find(&now, &id));
        merged.extend(if old == new { now } else { new });
    }
    Some(Value::Array(merged))
}
