use crate::user_error::UserError;
use serde::{Deserialize, Serialize};

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const PROGRESS_EVENT: &str = "keychain-access-progress";
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const MAX_LABEL_CHARS: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub struct KeychainAccess {
    total: usize,
    needs_approval: usize,
    items: Vec<KeychainItem>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub struct KeychainItem {
    service: String,
    account: String,
    kind: &'static str,
    detail: Option<String>,
    label: String,
    needs_approval: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
struct Progress {
    index: usize,
    total: usize,
    kind: &'static str,
    detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub struct KeychainLabel {
    service: String,
    account: String,
    label: String,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn own_rest(service: &str, lane: Option<u32>) -> Option<&str> {
    let prefix = match lane {
        Some(lane) => format!("{}.", crate::dev_lane::identifier(lane)),
        None => format!("{}.", crate::rename_migration::NEW_IDENTIFIER),
    };
    let rest = service.strip_prefix(&prefix)?;
    let foreign = lane.is_none() && (rest.starts_with("lane-") || rest.starts_with("verification."));
    (!rest.is_empty() && !foreign).then_some(rest)
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn is_own_service(service: &str, lane: Option<u32>) -> bool {
    own_rest(service, lane).is_some()
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn describe(service: &str, account: &str, lane: Option<u32>) -> (&'static str, Option<String>) {
    let rest = own_rest(service, lane).unwrap_or(service);
    let detail = Some(account.to_owned());
    match (rest, account) {
        ("translation", "custom-address") => ("translationAddress", None),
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

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn usable_label(label: &str) -> Option<String> {
    let label = label.trim();
    (!label.is_empty() && label.chars().count() <= MAX_LABEL_CHARS && !label.chars().any(char::is_control)).then(|| label.to_owned())
}

#[cfg(target_os = "macos")]
mod store {
    use super::{describe, is_own_service, usable_label, KeychainAccess, KeychainItem, KeychainLabel, Progress, PROGRESS_EVENT};
    use crate::macos::keychain::{self, Access, GenericPassword};
    use crate::user_error::{credential, UserError};
    use tauri::{AppHandle, Emitter};

    fn own_items() -> Result<Vec<GenericPassword>, UserError> {
        let lane = crate::dev_lane::lane();
        keychain::generic_passwords(|service| is_own_service(service, lane)).map_err(credential::read)
    }

    fn waiting(items: &[GenericPassword]) -> Vec<bool> {
        keychain::access_without_prompts(items)
            .into_iter()
            .map(|access| access == Ok(Access::NeedsApproval))
            .collect()
    }

    fn summary(items: Vec<GenericPassword>) -> KeychainAccess {
        let lane = crate::dev_lane::lane();
        let flags = waiting(&items);
        let items: Vec<KeychainItem> = items
            .into_iter()
            .zip(flags)
            .map(|(item, needs_approval)| {
                let (kind, detail) = describe(&item.service, &item.account, lane);
                KeychainItem { service: item.service, account: item.account, kind, detail, label: item.label, needs_approval }
            })
            .collect();
        KeychainAccess { total: items.len(), needs_approval: items.iter().filter(|item| item.needs_approval).count(), items }
    }

    pub(super) fn status() -> Result<Option<KeychainAccess>, UserError> {
        Ok(Some(summary(own_items()?)))
    }

    fn relabel(items: &[GenericPassword], labels: &[KeychainLabel]) {
        let changes: Vec<(GenericPassword, String)> = items
            .iter()
            .filter_map(|item| {
                let wanted = labels.iter().find(|label| label.service == item.service && label.account == item.account)?;
                let label = usable_label(&wanted.label)?;
                (label != item.label).then(|| (item.clone(), label))
            })
            .collect();
        if !changes.is_empty() {
            let _ = keychain::relabel_without_prompts(&changes);
        }
    }

    pub(super) fn label(labels: Vec<KeychainLabel>) -> Result<Option<KeychainAccess>, UserError> {
        relabel(&own_items()?, &labels);
        status()
    }

    pub(super) fn approve(app: AppHandle, labels: Vec<KeychainLabel>) -> Result<Option<KeychainAccess>, UserError> {
        let items = own_items()?;
        let lane = crate::dev_lane::lane();
        let pending: Vec<&GenericPassword> = items.iter().zip(waiting(&items)).filter(|(_, waits)| *waits).map(|(item, _)| item).collect();
        for (index, item) in pending.iter().enumerate() {
            let (kind, detail) = describe(&item.service, &item.account, lane);
            let progress = Progress { index: index + 1, total: pending.len(), kind, detail };
            let _ = app.emit_to(crate::settings_window::WINDOW_LABEL, PROGRESS_EVENT, progress);
            if matches!(keychain::ask_for_access(item), Err(status) if keychain::is_user_cancel(status)) {
                break;
            }
        }
        relabel(&items, &labels);
        status()
    }
}

#[cfg(not(target_os = "macos"))]
mod store {
    use super::{KeychainAccess, KeychainLabel};
    use crate::user_error::UserError;
    use tauri::AppHandle;

    pub(super) fn status() -> Result<Option<KeychainAccess>, UserError> {
        Ok(None)
    }

    pub(super) fn label(_labels: Vec<KeychainLabel>) -> Result<Option<KeychainAccess>, UserError> {
        Ok(None)
    }

    pub(super) fn approve(_app: AppHandle, _labels: Vec<KeychainLabel>) -> Result<Option<KeychainAccess>, UserError> {
        Ok(None)
    }
}

fn joined(result: Result<Result<Option<KeychainAccess>, UserError>, tauri::Error>) -> Result<Option<KeychainAccess>, UserError> {
    result.map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn get_keychain_access() -> Result<Option<KeychainAccess>, UserError> {
    joined(tauri::async_runtime::spawn_blocking(store::status).await)
}

#[tauri::command]
pub async fn label_keychain_items(labels: Vec<KeychainLabel>) -> Result<Option<KeychainAccess>, UserError> {
    joined(tauri::async_runtime::spawn_blocking(move || store::label(labels)).await)
}

#[tauri::command]
pub async fn approve_keychain_access(app: tauri::AppHandle, labels: Vec<KeychainLabel>) -> Result<Option<KeychainAccess>, UserError> {
    joined(tauri::async_runtime::spawn_blocking(move || store::approve(app, labels)).await)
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
