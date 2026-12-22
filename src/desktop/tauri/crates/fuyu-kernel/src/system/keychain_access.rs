use serde::{Deserialize, Serialize};

pub const PROGRESS_EVENT: &str = "keychain-access-progress";
const MAX_LABEL_CHARS: usize = 200;
const APP_IDENTIFIER: &str = "com.tixxin.fuyu";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeychainAccess {
    pub total: usize,
    pub needs_approval: usize,
    pub items: Vec<KeychainItem>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeychainItem {
    pub service: String,
    pub account: String,
    pub kind: &'static str,
    pub detail: Option<String>,
    pub label: String,
    pub needs_approval: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub index: usize,
    pub total: usize,
    pub kind: &'static str,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct KeychainLabel {
    pub service: String,
    pub account: String,
    pub label: String,
}

fn own_rest(service: &str, lane: Option<u32>) -> Option<&str> {
    let prefix = match lane {
        Some(lane) => format!("{APP_IDENTIFIER}.lane-{lane}."),
        None => format!("{APP_IDENTIFIER}."),
    };
    let rest = service.strip_prefix(&prefix)?;
    let foreign = lane.is_none() && (rest.starts_with("lane-") || rest.starts_with("verification."));
    (!rest.is_empty() && !foreign).then_some(rest)
}

pub fn is_own_service(service: &str, lane: Option<u32>) -> bool {
    own_rest(service, lane).is_some()
}

pub fn describe(service: &str, account: &str, lane: Option<u32>) -> (&'static str, Option<String>) {
    let rest = own_rest(service, lane).unwrap_or(service);
    let detail = Some(account.to_owned());
    match (rest, account) {
        ("translation", "custom-address" | "custom-key-origins") => ("translationAddress", None),
        ("translation", _) => ("translationKey", detail),
        ("calendar", _) => ("calendar", None),
        ("qq-mail", _) => ("mail", detail),
        ("bark", _) => ("phonePush", None),
        ("plan-usage", _) => ("planUsage", detail),
        ("relay-balance", _) => ("relayBalance", detail),
        ("apple-music", _) => ("appleMusic", None),
        ("network-proxy", _) => ("networkProxy", None),
        ("sync", "webdav-password") => ("syncWebdav", None),
        ("sync", "encryption-data-key") => ("syncEncryption", None),
        ("sync", "lan-identity") => ("syncLan", None),
        ("sync", _) => ("sync", None),
        _ => match rest.strip_prefix("plugin.") {
            Some(plugin) => match plugin.strip_suffix(".accounts") {
                Some(plugin) => ("pluginAccount", Some(plugin.to_owned())),
                None => ("plugin", Some(plugin.to_owned())),
            },
            None => ("other", Some(rest.to_owned())),
        },
    }
}

pub fn usable_label(label: &str) -> Option<String> {
    let label = label.trim();
    (!label.is_empty() && label.chars().count() <= MAX_LABEL_CHARS && !label.chars().any(char::is_control)).then(|| label.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{describe, is_own_service, usable_label};

    #[test]
    fn only_this_builds_keychain_services_count_as_its_own() {
        for own in ["com.tixxin.fuyu.translation", "com.tixxin.fuyu.plugin.@fuyu/mobile-bridge", "com.tixxin.fuyu.qq-mail"] {
            assert!(is_own_service(own, None), "{own}");
        }
        for other in [
            "com.tixxin.fuyu",
            "com.tixxin.fuyu.",
            "com.tixxin.fuyu.lane-1.calendar",
            "com.tixxin.fuyu.verification.run1.bark",
            "com.tixxin.fuyuu.bark",
            "Claude Code-credentials",
        ] {
            assert!(!is_own_service(other, None), "{other}");
        }
        assert!(is_own_service("com.tixxin.fuyu.lane-1.calendar", Some(1)));
        assert!(!is_own_service("com.tixxin.fuyu.lane-2.calendar", Some(1)));
        assert!(!is_own_service("com.tixxin.fuyu.translation", Some(1)));
    }

    #[test]
    fn each_item_says_what_it_is_for_and_whose_it_is() {
        let of = |service: &str, account: &str| describe(service, account, None);
        assert_eq!(of("com.tixxin.fuyu.translation", "custom-address"), ("translationAddress", None));
        assert_eq!(of("com.tixxin.fuyu.translation", "custom-key-origins"), ("translationAddress", None));
        assert_eq!(of("com.tixxin.fuyu.translation", "deepseek"), ("translationKey", Some("deepseek".into())));
        assert_eq!(of("com.tixxin.fuyu.qq-mail", "me@qq.com"), ("mail", Some("me@qq.com".into())));
        assert_eq!(of("com.tixxin.fuyu.calendar", "source-1"), ("calendar", None));
        assert_eq!(of("com.tixxin.fuyu.sync", "encryption-data-key"), ("syncEncryption", None));
        assert_eq!(of("com.tixxin.fuyu.plugin.@fuyu/mobile-bridge", "identity"), ("plugin", Some("@fuyu/mobile-bridge".into())));
        assert_eq!(of("com.tixxin.fuyu.plugin.dev.github.accounts", "github"), ("pluginAccount", Some("dev.github".into())));
        assert_eq!(of("com.tixxin.fuyu.something-new", "x"), ("other", Some("something-new".into())));
        assert_eq!(describe("com.tixxin.fuyu.lane-3.bark", "device-key", Some(3)), ("phonePush", None));
    }

    #[test]
    fn labels_must_be_short_single_line_text() {
        assert_eq!(usable_label("  浮屿 · 翻译  ").as_deref(), Some("浮屿 · 翻译"));
        assert_eq!(usable_label("   "), None);
        assert_eq!(usable_label("a\nb"), None);
        assert_eq!(usable_label(&"x".repeat(201)), None);
    }
}
