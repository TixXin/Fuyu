pub mod json_offer;
pub mod ledger;
pub mod open_with;
pub mod plan;
pub mod registry;
pub mod shell_open;
#[cfg(test)]
mod tests;

use crate::locale::Locale;

pub fn parse_enabled(raw: Option<&str>) -> bool {
    raw.and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .and_then(|value| value.get("enabled").and_then(serde_json::Value::as_bool))
        == Some(true)
}

pub fn menu_label_for(locale: Locale) -> &'static str {
    match locale {
        Locale::Chinese => "用浮屿处理…",
        Locale::English => "Handle with Fuyu…",
    }
}
