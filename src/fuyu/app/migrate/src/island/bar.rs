use serde_json::{Value, json};

const BECOMES: [(&str, &str); 9] = [
    ("bar-clock", "@fuyu/world-clock#clock"),
    ("unread", "@fuyu/messages#unread"),
    ("mail", "@fuyu/mail#unread"),
    ("device-use", "@fuyu/system-indicators#device-use"),
    ("caps-lock", "@fuyu/system-indicators#caps-badge"),
    ("shelf", "@fuyu/file-shelf#count"),
    ("music", "@fuyu/music#playing"),
    ("timer", "@fuyu/timer#timer"),
    ("session-count", "@fuyu/agents#status"),
];
const USAGE_OF: &str = "usage:";
const USAGE: &str = "@fuyu/agent-usage#bar";

fn now_called(old: &str) -> &str {
    if old.starts_with(USAGE_OF) {
        return USAGE;
    }
    BECOMES.iter().find(|(was, _)| *was == old).map_or(old, |(_, id)| *id)
}

fn on_bar(item: &Value) -> bool {
    item["hidden"] != true && item["in_more"] != true
}

pub fn changed(old: &Value) -> Option<Value> {
    if old["version"] != 1 {
        return None;
    }
    let mut placed: Vec<Value> = Vec::new();
    for item in old["items"].as_array()? {
        let (Some(id), Some(zone @ ("left" | "center" | "right"))) = (item["id"].as_str(), item["zone"].as_str()) else {
            continue;
        };
        let id = now_called(id);
        let next = json!({ "id": id, "zone": zone, "hidden": item["hidden"] == true, "in_more": item["shelf"] == true });
        match placed.iter().position(|before| before["id"] == id) {
            None => placed.push(next),
            Some(at) if on_bar(&next) && !on_bar(&placed[at]) => {
                placed.remove(at);
                placed.push(next);
            }
            Some(_) => {}
        }
    }
    (!placed.is_empty()).then_some(Value::Array(placed))
}
