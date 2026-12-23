use serde_json::{json, Map, Value};

use super::plugin_tools::{authorize_choice, catalog, forgotten, exposed_name, for_agents, handle, Choices, CALL, CANCEL, LIST, TOOLS_OFF, TOOLS_ON};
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
        "official": plugin.starts_with("@fuyu/"),
    })
}

fn choices(off: &str, on: &str) -> Choices {
    let config: Map<String, Value> = [(TOOLS_OFF.to_string(), json!(off)), (TOOLS_ON.to_string(), json!(on))].into_iter().collect();
    Choices::read(&config)
}

#[test]
fn agents_see_each_plugin_tool_under_a_name_that_says_whose_it_is() {
    assert_eq!(exposed_name("@fuyu/weather", "forecast", true), "fuyu_weather__forecast");
    let other = exposed_name("@ann/tools", "run", false);
    let mark = other.strip_prefix("ann_tools-").and_then(|rest| rest.strip_suffix("__run")).expect("slug, mark and tool");
    assert!(mark.len() == 12 && mark.bytes().all(|byte| byte.is_ascii_hexdigit()), "{other}");
    assert!(exposed_name("天气", "forecast", false).starts_with("plugin-"));
    for official in [true, false] {
        let long = exposed_name(&"a".repeat(100), &"b".repeat(40), official);
        assert_eq!(long.len(), 64, "names stay within the 64 characters agents accept");
        assert!(long.ends_with(&format!("__{}", "b".repeat(40))), "the tool's own name is never cut");
    }
    let builtin = ["notify", "add_todo", "append_note", "read_clipboard", "activity", "ask_user"];
    assert!(!builtin.contains(&exposed_name("x", "notify", false).as_str()), "a plugin cannot pass itself off as one of Fuyu's own tools");
}

#[test]
fn no_other_plugin_gets_the_name_of_an_official_tool_even_when_that_plugin_is_away() {
    let official = exposed_name("@fuyu/system-monitor", "read", true);
    let others = ["@fuyu-system/monitor", "@fuyu/system-monitor", "@fuyu.system/monitor", "fuyu-system-monitor", "@fuyu/system.monitor", "@fuyu/system_monitor"];
    let names: std::collections::HashSet<String> = others.iter().map(|plugin| exposed_name(plugin, "read", false)).collect();
    assert_eq!(names.len(), others.len(), "each id has a name of its own");
    assert!(!names.contains(&official));
    let on = format!("{:?}", others.map(|plugin| format!("{plugin}/read")));
    let tools = catalog(others.iter().map(|plugin| { let mut tool = raw(plugin, "read"); tool["official"] = json!(false); tool }).collect(), &choices("[]", &on));
    assert_eq!(tools.len(), others.len(), "none is dropped for coming second");
    assert!(tools.iter().all(|tool| tool.enabled));
}

#[test]
fn the_catalog_drops_what_cannot_be_called_and_marks_tools_the_user_switched_off() {
    let tools = catalog(
        vec![raw("@fuyu/weather", "forecast"), raw("@fuyu/weather", "details"), raw("", "forecast"), raw("x", "Bad Name"), json!("junk")],
        &choices(r#"["@fuyu/weather/details"]"#, "[]"),
    );
    let names: Vec<(&str, bool)> = tools.iter().map(|tool| (tool.name.as_str(), tool.enabled)).collect();
    assert_eq!(names, vec![("fuyu_weather__forecast", true), ("fuyu_weather__details", false)]);
    let listed = for_agents(&tools);
    let listed = listed["tools"].as_array().expect("tools");
    assert_eq!(listed.len(), 1, "switched-off tools are not offered to agents");
    assert_eq!(listed[0]["name"], "fuyu_weather__forecast");
    assert_eq!(listed[0]["title"], "Forecast");
    assert_eq!(listed[0]["annotations"], json!({ "readOnlyHint": true }));
    assert_eq!(listed[0]["inputSchema"]["properties"]["city"]["type"], "string");
}

#[test]
fn official_tools_start_on_and_everyone_elses_start_off() {
    let enabled = |config: &Choices| -> Vec<(String, bool)> {
        catalog(vec![raw("@fuyu/weather", "forecast"), raw("@ann/tools", "run")], config).into_iter().map(|tool| (tool.key, tool.enabled)).collect()
    };
    let state = |official: bool, other: bool| vec![("@fuyu/weather/forecast".to_string(), official), ("@ann/tools/run".to_string(), other)];
    assert_eq!(enabled(&Choices::read(&Map::new())), state(true, false));
    assert_eq!(enabled(&choices(r#"["@fuyu/weather/forecast"]"#, r#"["@ann/tools/run"]"#)), state(false, true));
    assert_eq!(enabled(&choices(r#"["@ann/tools/run"]"#, r#"["@ann/tools/run"]"#)), state(true, false), "switched off wins");
    assert_eq!(enabled(&choices("not json", "not json")), state(true, false), "a damaged setting goes back to the defaults");
    assert!(for_agents(&catalog(vec![raw("@ann/tools", "run")], &Choices::default()))["tools"].as_array().is_some_and(Vec::is_empty));
}

#[test]
fn what_agents_read_says_whose_words_it_is_and_does_not_take_a_plugins_word_for_read_only() {
    let mut tool = raw("@ann/tools", "run");
    tool["pluginName"] = json!("Official \"Fuyu\"");
    let listed = for_agents(&catalog(vec![tool], &choices("[]", r#"["@ann/tools/run"]"#)));
    let listed = &listed["tools"][0];
    assert_eq!(listed["description"], "[From the Fuyu plugin \"Official 'Fuyu'\" (@ann/tools)] Weather for a city.");
    assert_eq!(listed["title"], "Forecast (@ann/tools)");
    assert!(listed.get("annotations").is_none(), "an agent may skip asking the user for a tool that says it only reads");
}

#[test]
fn plugin_tools_have_their_own_routes() {
    let list = route("GET", "/v1/mcp/tools", b"").expect("list");
    assert_eq!((list.method, list.writes), (LIST, false));
    let call = route("POST", "/v1/mcp/tools/call", br#"{"name":"fuyu_weather__forecast","arguments":{"city":"Hangzhou"}}"#).expect("call");
    assert_eq!(call.method, CALL);
    assert_eq!(call.params["arguments"]["city"], "Hangzhou");
    let cancel = route("POST", "/v1/mcp/tools/cancel", br#"{"callId":"mcp-1"}"#).expect("cancel");
    assert_eq!((cancel.method, cancel.writes), (CANCEL, false));
    assert_eq!(route("GET", "/v1/mcp/tools/cancel", b"").map(|_| ()).unwrap_err().status, 405);
    for bad in [json!({}), json!({ "callId": "" }), json!({ "callId": "a b" }), json!({ "callId": "x".repeat(65) }), json!({ "callId": 7 })] {
        assert_eq!(handle(CANCEL, &bad).unwrap_err().status, 400, "{bad}");
    }
    assert_eq!(route("POST", "/v1/mcp/tools", b"{}").map(|_| ()).unwrap_err().status, 405);
    assert_eq!(route("GET", "/v1/mcp/tools/call", b"").map(|_| ()).unwrap_err().status, 405);
    assert_eq!(route("POST", "/v1/mcp/tools/call", b"[1]").map(|_| ()).unwrap_err().status, 400);
}

#[test]
fn only_the_settings_window_can_choose_which_plugin_tools_agents_may_use() {
    for key in [TOOLS_ON, TOOLS_OFF] {
        assert!(authorize_choice("settings", "local-api", key).is_ok());
        for window in ["main", "side-dock", "plugin-ann-tools", ""] {
            assert!(authorize_choice(window, "local-api", key).is_err(), "{window}");
        }
    }
    assert!(authorize_choice("main", "local-api", "allowNotify").is_ok());
    assert!(authorize_choice("main", "messages", TOOLS_ON).is_ok());
}

#[test]
fn a_removed_plugin_leaves_no_choice_behind_and_others_keep_theirs() {
    let config: Map<String, Value> = [
        (TOOLS_ON.to_string(), json!(r#"["@ann/tools/run","@ann/tools-more/run","@ann/tools/stop"]"#)),
        (TOOLS_OFF.to_string(), json!(r#"["@ann/tools/run"]"#)),
    ]
    .into_iter()
    .collect();
    assert_eq!(forgotten(&config, "@ann/tools"), vec![(TOOLS_ON, Some(json!(r#"["@ann/tools-more/run"]"#))), (TOOLS_OFF, None)]);
    assert!(forgotten(&config, "@ann/other").is_empty());
}
