use serde_json::{json, Map, Value};
use std::collections::HashSet;

use super::plugin_tools::{catalog, exposed_name, for_agents, key, tools_off, CALL, LIST, TOOLS_OFF};
use super::routes::route;

fn raw(plugin: &str, name: &str) -> Value {
    json!({
        "plugin": plugin,
        "pluginName": "Weather",
        "name": name,
        "title": { "zh-CN": "天气预报", "en": "Forecast" },
        "description": "Weather for a city.",
        "inputSchema": { "type": "object", "properties": { "city": { "type": "string" } } },
        "readOnly": true,
    })
}

#[test]
fn agents_see_each_plugin_tool_under_a_name_that_says_whose_it_is() {
    assert_eq!(exposed_name("@fuyu/weather", "forecast"), "fuyu_weather__forecast");
    assert_eq!(exposed_name("Hello-World", "say_hi"), "hello_world__say_hi");
    assert_eq!(exposed_name("天气", "forecast"), "plugin__forecast");
    let long = exposed_name(&"a".repeat(100), &"b".repeat(40));
    assert_eq!(long.len(), 64, "names stay within the 64 characters agents accept");
    assert!(long.ends_with(&format!("__{}", "b".repeat(40))), "the tool's own name is never cut");
    let builtin = ["notify", "add_todo", "append_note", "read_clipboard", "activity", "ask_user"];
    assert!(!builtin.contains(&exposed_name("x", "notify").as_str()), "a plugin cannot pass itself off as one of Fuyu's own tools");
}

#[test]
fn the_catalog_drops_what_cannot_be_called_and_marks_tools_the_user_switched_off() {
    let off: HashSet<String> = [key("@fuyu/weather", "details")].into_iter().collect();
    let tools = catalog(
        vec![raw("@fuyu/weather", "forecast"), raw("@fuyu/weather", "details"), raw("fuyu-weather", "forecast"), raw("", "forecast"), raw("x", "Bad Name"), json!("junk")],
        &off,
    );
    let names: Vec<(&str, bool)> = tools.iter().map(|tool| (tool.name.as_str(), tool.enabled)).collect();
    assert_eq!(names, vec![("fuyu_weather__forecast", true), ("fuyu_weather__details", false)], "a second plugin whose name maps to the same tool name is left out rather than shadowing the first");
    let listed = for_agents(&tools);
    let listed = listed["tools"].as_array().expect("tools");
    assert_eq!(listed.len(), 1, "switched-off tools are not offered to agents");
    assert_eq!(listed[0]["name"], "fuyu_weather__forecast");
    assert_eq!(listed[0]["title"], "Forecast");
    assert_eq!(listed[0]["annotations"], json!({ "readOnlyHint": true }));
    assert_eq!(listed[0]["inputSchema"]["properties"]["city"]["type"], "string");
}

#[test]
fn switched_off_tools_are_read_from_the_local_api_settings() {
    let mut config = Map::new();
    assert!(tools_off(&config).is_empty());
    config.insert(TOOLS_OFF.into(), json!("[\"a/x\",\"b/y\"]"));
    assert_eq!(tools_off(&config), ["a/x", "b/y"].into_iter().map(str::to_string).collect());
    config.insert(TOOLS_OFF.into(), json!("not json"));
    assert!(tools_off(&config).is_empty(), "a damaged setting switches nothing off rather than failing every call");
}

#[test]
fn plugin_tools_have_their_own_routes() {
    let list = route("GET", "/v1/mcp/tools", b"").expect("list");
    assert_eq!((list.method, list.writes), (LIST, false));
    let call = route("POST", "/v1/mcp/tools/call", br#"{"name":"fuyu_weather__forecast","arguments":{"city":"Hangzhou"}}"#).expect("call");
    assert_eq!(call.method, CALL);
    assert_eq!(call.params["arguments"]["city"], "Hangzhou");
    assert_eq!(route("POST", "/v1/mcp/tools", b"{}").map(|_| ()).unwrap_err().status, 405);
    assert_eq!(route("GET", "/v1/mcp/tools/call", b"").map(|_| ()).unwrap_err().status, 405);
    assert_eq!(route("POST", "/v1/mcp/tools/call", b"[1]").map(|_| ()).unwrap_err().status, 400);
}
