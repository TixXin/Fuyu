use fuyu_libs_edits::json;
use serde_json::{Map, Value};

const WORDS: &str = " relay status cursor";

fn removed<'a>(hook: &'a Value, program: &str) -> Option<&'a str> {
    let command = hook["command"].as_str()?;
    let plain = command.replace('\\', "/");
    let named = !program.is_empty() && command.contains(program);
    (named || plain.contains("/bin/fuyu") && plain.contains(WORDS)).then_some(command)
}

fn theirs(content: &str, program: &str) -> Option<Value> {
    let mut top: Value = serde_json::from_str(content).ok()?;
    let object = top.as_object_mut()?;
    if let Some(events) = object.get_mut("hooks").and_then(Value::as_object_mut) {
        for list in events.values_mut() {
            if let Some(list) = list.as_array_mut() {
                list.retain(|hook| removed(hook, program).is_none());
            }
        }
        events.retain(|_, list| list.as_array().is_none_or(|list| !list.is_empty()));
    }
    if object.get("hooks").and_then(Value::as_object).is_some_and(Map::is_empty) {
        object.remove("hooks");
    }
    Some(top)
}

pub fn keeps_theirs(content: &str, program: &str) -> bool {
    let content = content.trim_start_matches('\u{feff}');
    let Ok(top) = serde_json::from_str::<Value>(content) else { return true };
    let events = top["hooks"].as_object().into_iter().flatten();
    let hooks = events.filter_map(|(_, list)| list.as_array()).flatten();
    let mut cut = content.to_owned();
    for command in hooks.filter_map(|hook| removed(hook, program)) {
        let Ok(next) = json::cut(&cut, &["hooks"], command) else { return false };
        cut = next;
    }
    theirs(content, program) == theirs(&cut, program)
}
