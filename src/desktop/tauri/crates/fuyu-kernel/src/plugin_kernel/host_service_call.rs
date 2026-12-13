use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayCommandEntry {
    pub id: String,
    pub name: String,
}

pub fn localized_title(value: Option<&Value>, locale: &str, fallback: &str) -> String {
    let Some(value) = value else { return fallback.to_string() };
    if let Some(text) = value.as_str() {
        let trimmed = text.trim();
        return if trimmed.is_empty() { fallback.to_string() } else { trimmed.to_string() };
    }
    let Some(map) = value.as_object() else { return fallback.to_string() };
    for key in [locale, locale.split('-').next().unwrap_or(""), "zh-CN", "en"] {
        if key.is_empty() {
            continue;
        }
        if let Some(text) = map.get(key).and_then(Value::as_str).map(str::trim).filter(|text| !text.is_empty()) {
            return text.to_string();
        }
    }
    map.values()
        .filter_map(Value::as_str)
        .map(str::trim)
        .find(|text| !text.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| fallback.to_string())
}

pub fn parse_tray_commands(response: &Value, locale: &str) -> Vec<TrayCommandEntry> {
    let Some(items) = response.get("items").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut commands = Vec::new();
    for item in items {
        if item.get("active").and_then(Value::as_bool) != Some(true) {
            continue;
        }
        let has_tray_menu = item
            .get("menus")
            .and_then(Value::as_array)
            .is_some_and(|menus| menus.iter().any(|menu| menu.as_str() == Some("tray")));
        if !has_tray_menu {
            continue;
        }
        let (Some(plugin_id), Some(cmd_id)) = (
            item.get("pluginId").and_then(Value::as_str).filter(|value| !value.trim().is_empty()),
            item.get("id").and_then(Value::as_str).filter(|value| !value.trim().is_empty()),
        ) else {
            continue;
        };
        let name = localized_title(item.get("title"), locale, cmd_id);
        commands.push(TrayCommandEntry { id: format!("{plugin_id}\n{cmd_id}"), name });
    }
    commands
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{localized_title, parse_tray_commands};

    #[test]
    fn parses_active_tray_menu_commands_in_requested_locale() {
        let payload = json!({
            "items": [
                {
                    "pluginId": "@ann/weather",
                    "id": "refresh",
                    "title": { "zh-CN": "刷新天气", "en": "Refresh Weather" },
                    "active": true,
                    "menus": ["tray", "island"]
                },
                {
                    "pluginId": "@ann/off",
                    "id": "noop",
                    "title": "Disabled",
                    "active": false,
                    "menus": ["tray"]
                },
                {
                    "pluginId": "@ann/island-only",
                    "id": "open",
                    "title": "Island Only",
                    "active": true,
                    "menus": ["island"]
                }
            ]
        });
        let zh = parse_tray_commands(&payload, "zh-CN");
        assert_eq!(zh.len(), 1);
        assert_eq!(zh[0].id, "@ann/weather\nrefresh");
        assert_eq!(zh[0].name, "刷新天气");

        let en = parse_tray_commands(&payload, "en");
        assert_eq!(en[0].name, "Refresh Weather");
        assert_eq!(localized_title(None, "zh-CN", "fallback"), "fallback");
    }
}
