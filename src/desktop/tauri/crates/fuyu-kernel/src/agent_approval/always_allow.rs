use serde_json::{json, Map, Value};

use super::rule_text::reads_as_written;

pub(super) fn applied_rules(suggestions: &Value) -> Option<Value> {
    let entries: Vec<Value> = suggestions.as_array()?.iter().filter_map(Value::as_object).filter_map(allow_entry).collect();
    (!entries.is_empty()).then_some(Value::Array(entries))
}

fn allow_entry(entry: &Map<String, Value>) -> Option<Value> {
    if entry.get("type")?.as_str()? != "addRules" || entry.get("behavior")?.as_str()? != "allow" {
        return None;
    }
    let rules: Vec<Value> = entry.get("rules")?.as_array()?.iter().filter_map(Value::as_object).filter_map(readable_rule).collect();
    (!rules.is_empty()).then(|| json!({ "type": "addRules", "rules": rules, "behavior": "allow", "destination": "session" }))
}

fn readable_rule(rule: &Map<String, Value>) -> Option<Value> {
    let readable = |value: &Value| value.as_str().filter(|text| reads_as_written(text)).map(str::to_owned);
    let tool = readable(rule.get("toolName")?)?;
    match rule.get("ruleContent") {
        None => Some(json!({ "toolName": tool })),
        Some(content) => Some(json!({ "toolName": tool, "ruleContent": readable(content)? })),
    }
}

#[cfg(test)]
#[path = "always_allow_tests.rs"]
mod tests;
