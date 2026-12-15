use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    settings::DESKTOP_WIDGETS_KEY,
    settings_file::{self, Commit, SettingChange, Switches},
};

use super::system_control_grants::valid_plugin_id;

pub const GRANTS_FILE_NAME: &str = "desktop-widgets-plugin-grants.json";
pub const GRANTS_CHANGED_EVENT: &str = "desktop-widgets-plugin-grants-changed";
pub const SETTINGS_CHANGED_WINDOW_EVENT: &str = "desktop-widgets-settings-changed";
const GRANTS_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginDesktopWidgetGrant {
    pub plugin_id: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostDesktopWidgetGrantStatus {
    pub granted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostDesktopWidgetGrantClear {
    pub cleared: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HostDesktopWidgetsMutateResult {
    pub conflict: bool,
    pub current: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopWidgetsWriteOutcome {
    pub conflict: bool,
    pub current: Option<String>,
    pub previous: Option<Value>,
    pub written: Option<String>,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredFile {
    version: u32,
    grants: BTreeMap<String, i64>,
}

pub struct GrantStore {
    path: PathBuf,
    grants: BTreeMap<String, i64>,
}

impl GrantStore {
    pub fn load(path: PathBuf) -> Self {
        let grants = read_file(&path);
        Self { path, grants }
    }

    pub fn list(&self) -> Vec<PluginDesktopWidgetGrant> {
        self.grants
            .iter()
            .map(|(plugin_id, updated_at)| PluginDesktopWidgetGrant {
                plugin_id: plugin_id.clone(),
                updated_at: *updated_at,
            })
            .collect()
    }

    pub fn is_granted(&self, plugin_id: &str) -> bool {
        self.grants.contains_key(plugin_id)
    }

    pub fn set(
        &mut self,
        plugin_id: &str,
        granted: bool,
        now_ms: i64,
    ) -> Result<Option<PluginDesktopWidgetGrant>, String> {
        let trimmed = plugin_id.trim();
        if !valid_plugin_id(trimmed) {
            return Err("Invalid plugin id.".to_owned());
        }
        if granted {
            self.grants.insert(trimmed.to_owned(), now_ms);
        } else {
            self.grants.remove(trimmed);
        }
        self.save()?;
        Ok(self.grants.get(trimmed).map(|updated_at| PluginDesktopWidgetGrant {
            plugin_id: trimmed.to_owned(),
            updated_at: *updated_at,
        }))
    }

    pub fn clear(&mut self, plugin_id: &str) -> Result<bool, String> {
        let trimmed = plugin_id.trim();
        if self.grants.remove(trimmed).is_none() {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    fn save(&self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("Could not create grants directory: {error}"))?;
        }
        let file = StoredFile {
            version: GRANTS_VERSION,
            grants: self.grants.clone(),
        };
        let body = serde_json::to_vec_pretty(&file)
            .map_err(|error| format!("Could not encode desktop widget grants: {error}"))?;
        fuyu_base::fs_write::replace_file(&self.path, &body)
            .map_err(|error| format!("Could not write desktop widget grants: {error}"))
    }
}

pub fn is_desktop_widgets_window(label: &str) -> bool {
    label == "desktop-widgets" || label.starts_with("desktop-widgets-")
}

pub fn authorize_settings_window(label: &str) -> Result<(), String> {
    if label == "main" || label == "settings" || is_desktop_widgets_window(label) {
        return Ok(());
    }
    Err("This window is not allowed to access desktop widgets settings.".to_owned())
}

pub fn authorize_grant_window(label: &str, granting: bool) -> Result<(), String> {
    if label == "settings" {
        return Ok(());
    }
    if !granting && label == "main" {
        return Ok(());
    }
    Err("This window is not allowed to change plugin desktop widget grants.".to_owned())
}

pub fn authorize_read_window(label: &str) -> Result<(), String> {
    if label == "settings" || label == "main" {
        return Ok(());
    }
    Err("This window is not allowed to read plugin desktop widget grants.".to_owned())
}

pub fn confirm_add_text(locale: &str, name: &str) -> (String, String, String, String) {
    if locale.starts_with("zh") {
        (
            "放到桌面".to_owned(),
            format!(
                "插件「{name}」想在桌面画布上放一张组件卡片。\n\n允许后，该插件最多可以放置自己的 8 张卡片（不会挤动已有卡片），以后可在设置的插件详情里撤销。"
            ),
            "允许".to_owned(),
            "拒绝".to_owned(),
        )
    } else {
        (
            "Place on Desktop".to_owned(),
            format!(
                "The plugin \u{201c}{name}\u{201d} wants to place a widget card on your desktop canvas.\n\nIf you allow this, the plugin can place up to 8 of its own cards without moving existing ones. You can revoke this later in Settings > Plugins."
            ),
            "Allow".to_owned(),
            "Deny".to_owned(),
        )
    }
}

pub fn read_desktop_widgets_in(home: &Path) -> Result<Option<String>, String> {
    let _writing = settings_file::lock();
    if !home.join(settings_file::FILE_NAME).exists() {
        return Ok(None);
    }
    let keys = settings_file::store::current_keys(home)?.ok_or_else(settings_file::unreadable)?;
    Ok(keys.get(DESKTOP_WIDGETS_KEY).and_then(Value::as_str).map(str::to_owned))
}

pub fn mutate_desktop_widgets_unlocked(
    home: &Path,
    switches: Option<&Switches>,
    before: Option<String>,
    after: String,
    check_cas: bool,
) -> Result<DesktopWidgetsWriteOutcome, String> {
    if home.join(settings_file::FILE_NAME).exists() {
        let keys = settings_file::store::current_keys(home)?.ok_or_else(settings_file::unreadable)?;
        let current = keys.get(DESKTOP_WIDGETS_KEY).and_then(Value::as_str).map(str::to_owned);
        if check_cas && current != before {
            return Ok(DesktopWidgetsWriteOutcome {
                conflict: true,
                current,
                previous: None,
                written: None,
            });
        }
        let previous = current.as_ref().cloned().map(Value::String);
        let changes = [SettingChange {
            key: DESKTOP_WIDGETS_KEY.to_owned(),
            before: current,
            after: Some(after),
        }];
        let Commit { saved, written } = settings_file::store::commit(home, &changes, false, switches)?;
        let committed = saved
            .keys
            .as_ref()
            .and_then(|map| map.get(DESKTOP_WIDGETS_KEY).cloned());
        Ok(DesktopWidgetsWriteOutcome {
            conflict: false,
            current: committed,
            previous,
            written,
        })
    } else {
        if check_cas && before.is_some() {
            return Ok(DesktopWidgetsWriteOutcome {
                conflict: true,
                current: None,
                previous: None,
                written: None,
            });
        }
        let changes = [SettingChange {
            key: DESKTOP_WIDGETS_KEY.to_owned(),
            before: None,
            after: Some(after),
        }];
        let Commit { saved, written } = settings_file::store::commit(home, &changes, true, switches)?;
        let committed = saved
            .keys
            .as_ref()
            .and_then(|map| map.get(DESKTOP_WIDGETS_KEY).cloned());
        Ok(DesktopWidgetsWriteOutcome {
            conflict: false,
            current: committed,
            previous: None,
            written,
        })
    }
}

fn read_file(path: &PathBuf) -> BTreeMap<String, i64> {
    let Ok(raw) = fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    let Ok(parsed) = serde_json::from_str::<StoredFile>(&raw) else {
        return BTreeMap::new();
    };
    if parsed.version != GRANTS_VERSION {
        return BTreeMap::new();
    }
    parsed
        .grants
        .into_iter()
        .filter(|(id, _)| valid_plugin_id(id))
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn scratch(name: &str) -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "fuyu-dw-grants-{}-{}-{id}",
            std::process::id(),
            name
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn grant_store_persists_revokes_and_rejects_invalid_ids() {
        let dir = scratch("store");
        let path = dir.join(GRANTS_FILE_NAME);
        let mut store = GrantStore::load(path.clone());
        assert!(!store.is_granted("@fuyu/demo"));
        assert!(store.set("not a plugin id!", true, 100).is_err());

        let added = store.set("@fuyu/demo", true, 1234).unwrap();
        assert_eq!(
            added,
            Some(PluginDesktopWidgetGrant {
                plugin_id: "@fuyu/demo".to_owned(),
                updated_at: 1234,
            })
        );
        assert!(store.is_granted("@fuyu/demo"));

        let reloaded = GrantStore::load(path);
        assert!(reloaded.is_granted("@fuyu/demo"));
        assert_eq!(reloaded.list().len(), 1);

        assert!(store.clear("@fuyu/demo").unwrap());
        assert!(!store.is_granted("@fuyu/demo"));
        assert!(!store.clear("@fuyu/demo").unwrap());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn window_authorization_blocks_plugin_windows_and_limits_main_granting() {
        assert!(authorize_settings_window("main").is_ok());
        assert!(authorize_settings_window("settings").is_ok());
        assert!(authorize_settings_window("desktop-widgets").is_ok());
        assert!(authorize_settings_window("desktop-widgets-0").is_ok());
        assert!(authorize_settings_window("plugin-window-demo").is_err());
        assert!(authorize_settings_window("side-left").is_err());

        assert!(authorize_grant_window("settings", true).is_ok());
        assert!(authorize_grant_window("settings", false).is_ok());
        assert!(authorize_grant_window("main", false).is_ok());
        assert!(authorize_grant_window("main", true).is_err());
        assert!(authorize_grant_window("plugin-window-demo", false).is_err());

        assert!(authorize_read_window("settings").is_ok());
        assert!(authorize_read_window("main").is_ok());
        assert!(authorize_read_window("plugin-window-demo").is_err());
    }

    #[test]
    fn confirm_prompt_text_adapts_to_locale() {
        let (zh_title, zh_body, zh_ok, zh_no) = confirm_add_text("zh-CN", "示例组件");
        assert_eq!(zh_title, "放到桌面");
        assert!(zh_body.contains("示例组件"));
        assert_eq!((zh_ok.as_str(), zh_no.as_str()), ("允许", "拒绝"));

        let (en_title, en_body, en_ok, en_no) = confirm_add_text("en", "Demo Widget");
        assert_eq!(en_title, "Place on Desktop");
        assert!(en_body.contains("Demo Widget"));
        assert_eq!((en_ok.as_str(), en_no.as_str()), ("Allow", "Deny"));
    }

    #[test]
    fn headless_read_and_cas_mutate_bootstrap_and_detect_conflicts() {
        let dir = scratch("cas");
        assert_eq!(read_desktop_widgets_in(&dir).unwrap(), None);

        let conflict_missing = {
            let _guard = settings_file::lock();
            mutate_desktop_widgets_unlocked(
                &dir,
                None,
                Some(r#"{"enabled":true}"#.to_owned()),
                r#"{"enabled":false}"#.to_owned(),
                true,
            )
            .unwrap()
        };
        assert!(conflict_missing.conflict);
        assert_eq!(conflict_missing.current, None);
        assert!(!dir.join(settings_file::FILE_NAME).exists());

        let first = {
            let _guard = settings_file::lock();
            mutate_desktop_widgets_unlocked(
                &dir,
                None,
                None,
                r#"{"enabled":true,"widgets":[]}"#.to_owned(),
                true,
            )
            .unwrap()
        };
        assert!(!first.conflict);
        assert_eq!(first.current.as_deref(), Some(r#"{"enabled":true,"widgets":[]}"#));
        assert!(first.written.is_some());
        assert_eq!(
            read_desktop_widgets_in(&dir).unwrap().as_deref(),
            Some(r#"{"enabled":true,"widgets":[]}"#)
        );

        let stale = {
            let _guard = settings_file::lock();
            mutate_desktop_widgets_unlocked(
                &dir,
                None,
                None,
                r#"{"enabled":false,"widgets":[]}"#.to_owned(),
                true,
            )
            .unwrap()
        };
        assert!(stale.conflict);
        assert_eq!(stale.current.as_deref(), Some(r#"{"enabled":true,"widgets":[]}"#));

        let forced = {
            let _guard = settings_file::lock();
            mutate_desktop_widgets_unlocked(
                &dir,
                None,
                None,
                r#"{"enabled":false,"widgets":[]}"#.to_owned(),
                false,
            )
            .unwrap()
        };
        assert!(!forced.conflict);
        assert_eq!(forced.current.as_deref(), Some(r#"{"enabled":false,"widgets":[]}"#));
        let _ = fs::remove_dir_all(&dir);
    }
}
