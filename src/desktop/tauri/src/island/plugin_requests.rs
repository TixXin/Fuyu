use plugin_base::{host_service, ServeError};
use serde::Serialize;

use super::entry::{self, Reveal};

const METHOD: &str = "island.pluginRequest";
const REQUEST_EVENT: &str = "island-plugin-request";

#[derive(Debug, Clone, PartialEq, Serialize)]
struct PluginRequest {
    id: u32,
    action: String,
    plugin: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    page: Option<String>,
}

fn checked(id: u32, action: String, plugin: String, page: Option<String>) -> Result<PluginRequest, ServeError> {
    if !matches!(action.as_str(), "open" | "openBuiltin") {
        return Err(ServeError::bad_params(METHOD, format!("a plugin cannot open the island to {action}")));
    }
    if plugin.trim().is_empty() {
        return Err(ServeError::bad_params(METHOD, "plugin must not be empty"));
    }
    Ok(PluginRequest { id, action, plugin, page })
}

#[host_service("island.pluginRequest")]
fn plugin_request(id: u32, action: String, plugin: String, page: Option<String>) -> Result<(), ServeError> {
    let request = checked(id, action, plugin, page)?;
    let app = crate::kernel::shell::app_handle().ok_or_else(|| ServeError::new("not-ready", "Fuyu is still starting."))?;
    entry::open(app, Reveal::AsIs, REQUEST_EVENT, request).map_err(|message| ServeError::new("failed", message))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::checked;

    #[test]
    fn only_opening_a_page_brings_the_island_up_and_the_page_gets_the_request_as_the_host_sent_it() {
        let open = checked(7, "open".into(), "@fuyu/calculator".into(), Some("calculator".into())).unwrap();
        assert_eq!(serde_json::to_value(open).unwrap(), json!({ "id": 7, "action": "open", "plugin": "@fuyu/calculator", "page": "calculator" }));
        let first = checked(8, "open".into(), "@fuyu/calculator".into(), None).unwrap();
        assert_eq!(serde_json::to_value(first).unwrap(), json!({ "id": 8, "action": "open", "plugin": "@fuyu/calculator" }));
        for action in ["notify", "collapse", ""] {
            assert_eq!(checked(9, action.into(), "@fuyu/calculator".into(), None).unwrap_err().code, "bad-params");
        }
        assert_eq!(checked(9, "open".into(), " ".into(), None).unwrap_err().code, "bad-params");
    }
}
