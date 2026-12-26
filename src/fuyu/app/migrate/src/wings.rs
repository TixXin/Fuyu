use std::io;

use serde_json::{Map, Value, json};

use crate::{legacy, old::Install};

const DOCKS: &str = "fuyu-side-docks";
const NUMBERS: [(&str, &str); 9] = [
    ("hoverDelayMs", "hover_delay_ms"),
    ("leaveDelayMs", "leave_delay_ms"),
    ("drawerWidth", "drawer_width"),
    ("drawerHeight", "drawer_height"),
    ("outerRadius", "radius"),
    ("gap", "gap"),
    ("handleWidth", "handle_width"),
    ("handleHeight", "handle_height"),
    ("handleOpacity", "handle_opacity"),
];
const CHOICES: [(&str, &str, &[&str]); 5] = [
    ("autoDrawer", "reveals", &["auto", "hover-item", "click"]),
    ("trigger", "opens", &["hover", "click"]),
    ("stripStyle", "strip_look", &["label", "icon"]),
    ("headerStyle", "header", &["full", "icons", "minimal"]),
    ("density", "density", &["cozy", "compact"]),
];
const FLAGS: [(&str, &str); 3] = [("handleDot", "handle_dot"), ("dragDropShelf", "takes_files"), ("hideInFullscreen", "hides_in_fullscreen")];
pub fn read(install: &Install) -> io::Result<Option<Map<String, Value>>> {
    if install.home().is_none() {
        return Ok(None);
    }
    let found = legacy::stored(install, &[DOCKS.to_owned()]);
    if !found.complete {
        return Err(io::Error::other("the old side docks"));
    }
    let old = found.values.get(DOCKS).and_then(|text| serde_json::from_str(text).ok());
    Ok(Some(changed(&old.unwrap_or(Value::Null))))
}

fn side(old: &Value) -> Value {
    let along = old["along"].as_f64().filter(|along| (0.0..=1.0).contains(along)).unwrap_or(0.5);
    json!({ "on": old["enabled"] == true, "along": along, "pinned": old["pinned"] == true, "last_page": null })
}

fn changed(old: &Value) -> Map<String, Value> {
    let mut new = Map::new();
    if old["version"] != 1 {
        return new;
    }
    for edge in ["left", "right"] {
        if old[edge].is_object() {
            new.insert(edge.to_owned(), side(&old[edge]));
        }
    }
    if let Some(stages) = old["stages"].as_u64() {
        new.insert("strip".to_owned(), json!(stages != 2));
    }
    for (from, to) in NUMBERS {
        if old[from].is_number() {
            new.insert(to.to_owned(), old[from].clone());
        }
    }
    for (from, to, known) in CHOICES {
        if old[from].as_str().is_some_and(|chosen| known.contains(&chosen)) {
            new.insert(to.to_owned(), old[from].clone());
        }
    }
    for (from, to) in FLAGS {
        if old[from].is_boolean() {
            new.insert(to.to_owned(), old[from].clone());
        }
    }
    new
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_old_side_docks_were_set_to_is_named_as_it_is_here() {
        let old = json!({
            "version": 1, "left": { "enabled": false }, "right": { "enabled": true, "along": 0.3, "pinned": true, "lastPage": "todo" },
            "stages": 2, "autoDrawer": "hover-item", "trigger": "click", "drawerWidth": 420, "handleDot": false, "density": "compact",
            "headerStyle": 7, "appearance": "custom", "quickStripItems": ["page:todo"],
        });
        let new = Value::Object(changed(&old));
        assert_eq!(new, json!({
            "left": { "on": false, "along": 0.5, "pinned": false, "last_page": null },
            "right": { "on": true, "along": 0.3, "pinned": true, "last_page": null },
            "strip": false, "reveals": "hover-item", "opens": "click", "drawer_width": 420, "handle_dot": false, "density": "compact",
        }));
        assert!(changed(&json!({ "right": { "enabled": true } })).is_empty());
    }
}
