use serde_json::{Map, Value};

pub(crate) const KEY: &str = "fuyu-plugin-storage";
const MAX_VALUES_BYTES: usize = 32 * 1024;

pub(crate) fn syncable(item: &Value) -> Value {
    let mut next = Map::new();
    if let Some(id) = item.get("id") {
        next.insert("id".into(), id.clone());
    }
    if let Some(values) = item.get("values").filter(|values| values.is_object() && values.to_string().len() <= MAX_VALUES_BYTES) {
        next.insert("values".into(), values.clone());
    }
    Value::Object(next)
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Map, Value};

    use super::{syncable, KEY, MAX_VALUES_BYTES};
    use crate::sync::{
        categories::settings::{apply, to_doc, Local, Part},
        settings_meta::{whitelist, Mode, Rule, SettingsMeta, Whitelist},
    };

    fn only_storage() -> Whitelist {
        Whitelist::parse(&json!({ "keys": { KEY: "byId" } }).to_string()).expect("whitelist")
    }

    fn local(items: Value) -> Local {
        let mut keys = Map::new();
        keys.insert(KEY.into(), Value::String(items.to_string()));
        Local { keys, meta: SettingsMeta::default() }
    }

    #[test]
    fn plugin_storage_syncs_plugin_by_plugin() {
        assert!(matches!(whitelist().keys.get(KEY), Some(Rule::Whole(Mode::ById))));
    }

    #[test]
    fn only_the_id_and_values_under_the_limit_travel() {
        assert_eq!(syncable(&json!({ "id": "@a/b", "values": { "x": 1 }, "extra": true })), json!({ "id": "@a/b", "values": { "x": 1 } }));
        assert_eq!(syncable(&json!({ "id": "@a/b", "values": { "x": "a".repeat(MAX_VALUES_BYTES) } })), json!({ "id": "@a/b" }));
        assert_eq!(syncable(&json!({ "id": "@a/b", "values": [1] })), json!({ "id": "@a/b" }));
    }

    #[test]
    fn storage_reaches_a_device_that_has_none_and_oversized_values_are_dropped_on_the_way() {
        let list = only_storage();
        let here = local(json!([{ "id": "@a/notes", "values": { "theme": "dark" } }]));
        let mut doc = to_doc(&list, &here, Part::Settings, "a", &[]);
        assert_eq!(doc.entries["item:fuyu-plugin-storage:@a/notes"].value, json!({ "id": "@a/notes", "values": { "theme": "dark" } }));
        doc.entries.get_mut("item:fuyu-plugin-storage:@a/notes").expect("item").value["values"]["blob"] = json!("a".repeat(MAX_VALUES_BYTES));
        let there = apply(&list, &local(json!([])), &doc, Part::Settings, &[]);
        let stored: Value = serde_json::from_str(there.keys[KEY].as_str().expect("text")).expect("json");
        assert_eq!(stored, json!([{ "id": "@a/notes" }]));
    }
}
