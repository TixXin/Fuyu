use std::sync::{Arc, Weak};

use app_kernel::{Kernel, SettingsSnapshot};
use fuyu_api::{Failure, Manifest, PointEntry, Setting, SettingKind};
use fuyu_contracts_island::{EdgeWindow, OpenInstance};
use serde_json::Value;

use super::super::{At, reconcile};

#[derive(Clone, PartialEq)]
pub(in super::super) struct Declaration {
    pub(super) window: EdgeWindow,
    preference: Option<Preference>,
}

#[derive(Clone)]
struct Preference {
    owner: Weak<Manifest>,
    keys: Vec<String>,
}

impl PartialEq for Preference {
    fn eq(&self, other: &Self) -> bool {
        self.owner.ptr_eq(&other.owner) && self.keys == other.keys
    }
}

fn bad_key() -> Failure {
    Failure::new(Failure::BAD_PARAMS, "贴边窗需要本插件的选屏设置 / Expected a local text, select or choice setting for the edge window")
}

fn bad_display() -> Failure {
    Failure::new(Failure::BAD_PARAMS, "选屏设置需要 primary 或本机屏幕编号 / Expected primary or a screen/v1 display ID for this platform")
}

fn setting<'a>(manifest: &'a Manifest, key: &str) -> Result<&'a Setting, Failure> {
    let mut matches = manifest.settings.iter().filter(|field| field.key == key);
    let field = matches.next().ok_or_else(bad_key)?;
    if matches.next().is_some() || key.is_empty() || key.contains(|c: char| c.is_control() || c.is_whitespace())
        || !matches!(field.kind, SettingKind::Text | SettingKind::Select | SettingKind::Choice)
        || field.extra.contains_key("secret_id") || field.extra.contains_key("item_fields")
        || !field.details().is_ok_and(|d| d.id_key.is_empty() && d.unique_by.is_empty() && !d.multiple)
        || !field.default.is_null() && !field.default.is_string()
    {
        return Err(bad_key());
    }
    Ok(field)
}

fn display(value: &Value, windows: bool) -> Result<Option<String>, Failure> {
    let id = value.as_str().ok_or_else(bad_display)?;
    if id == "primary" {
        return Ok(None);
    }
    let id = id.to_ascii_uppercase();
    let number = if windows { id.strip_prefix(r"\\.\DISPLAY").ok_or_else(bad_display)? } else { &id };
    if number.starts_with('0') || !number.bytes().all(|b| b.is_ascii_digit()) || number.parse::<u32>().is_err() {
        return Err(bad_display());
    }
    Ok(Some(id))
}

impl Declaration {
    pub(in super::super) fn read(point: &PointEntry, at: &At, manifest: &Arc<Manifest>) -> Result<Option<Self>, Failure> {
        let Some(mut window) = EdgeWindow::of(point)? else { return Ok(None) };
        if window.display.as_deref() == Some("primary") {
            window.display = None;
        }
        let key = |value: &Value| {
            let key = value.as_str().ok_or_else(bad_key)?;
            setting(manifest, key)?;
            Ok::<_, Failure>(key.to_owned())
        };
        let mut keys = Vec::new();
        if let Some(map) = point.extra.get("screen_setting_by_instance") {
            let map = map.as_object().ok_or_else(|| Failure::new(
                Failure::BAD_PARAMS, "实例选屏需要键值表 / screen_setting_by_instance must map instance names to setting keys",
            ))?;
            for (name, value) in map {
                let request = OpenInstance { window: point.id.clone(), instance: Some(name.clone()), at: None };
                request.validate()?;
                let local = key(value)?;
                if request.id() == at.surface.id {
                    keys.push(local);
                }
            }
        }
        if let Some(shared) = point.extra.get("screen_setting") {
            keys.push(key(shared)?);
        }
        let preference = (!keys.is_empty()).then(|| Preference { owner: Arc::downgrade(manifest), keys });
        Ok(Some(Self { window, preference }))
    }

    pub(super) fn dynamic(&self) -> bool {
        self.preference.is_some()
    }

    pub(super) fn current(&self, kernel: &Kernel, plugin: &str) -> bool {
        self.preference.as_ref().is_none_or(|choice| {
            kernel.plugins().into_iter().find(|one| one.id.as_ref() == plugin)
                .and_then(|one| one.manifest).is_some_and(|manifest| choice.owner.ptr_eq(&Arc::downgrade(&manifest)))
        })
    }

    pub(super) async fn resolve(&self, kernel: &Kernel, plugin: &str) -> Result<Option<String>, Failure> {
        let Some(choice) = &self.preference else { return Ok(self.window.display.clone()) };
        let snapshot = kernel.settings_snapshot(plugin).await.map_err(|_| Failure::new(
            Failure::NOT_READY, "暂时读不到选屏设置 / Could not read edge screen settings",
        ))?;
        self.selected(choice, &snapshot)
    }

    fn selected(&self, choice: &Preference, snapshot: &SettingsSnapshot) -> Result<Option<String>, Failure> {
        let manifest = choice.owner.upgrade().filter(|owner| snapshot.matches_manifest(owner)).ok_or_else(reconcile::closed)?;
        for key in &choice.keys {
            let value = snapshot.values().get(key).ok_or_else(bad_key)?;
            if value.is_null() && !snapshot.is_set(key) {
                continue;
            }
            if !setting(&manifest, key)?.accepts(value) {
                return Err(bad_display());
            }
            return display(value, cfg!(windows));
        }
        Ok(self.window.display.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fuyu_api::{Point, Words};
    use serde_json::json;

    #[test]
    fn only_platform_ids_or_explicit_primary_are_selections() {
        assert_eq!(display(&json!("primary"), true), Ok(None));
        assert_eq!(display(&json!(r"\\.\display12"), true), Ok(Some(r"\\.\DISPLAY12".into())));
        assert_eq!(display(&json!("4294967295"), false), Ok(Some("4294967295".into())));
        for value in [json!("12"), json!(r"\\.\DISPLAY0"), json!(r"\\.\DISPLAY01"), json!(r"\\.\DISPLAY4294967296")] {
            assert!(display(&value, true).unwrap_err().is(Failure::BAD_PARAMS));
        }
        for value in [json!(r"\\.\DISPLAY1"), json!("0"), json!("02"), json!("+1"), json!("4294967296")] {
            assert!(display(&value, false).unwrap_err().is(Failure::BAD_PARAMS));
        }
        for windows in [true, false] {
            for value in [json!(""), json!("primary "), json!(" 1"), json!("1\n"), json!(1), json!(null), json!(["primary"])] {
                assert!(display(&value, windows).unwrap_err().is(Failure::BAD_PARAMS));
            }
        }
    }

    #[test]
    fn the_whole_map_must_name_real_local_fields_and_short_instances() {
        let setting = |key: &str, kind| Setting::new(key.into(), kind, Words::default());
        let manifest = Arc::new(Manifest::new("@a/bar".into(), "1.0.0".into(), "MIT".into(), Words::default(), Words::default(), "i.svg".into())
            .with_settings(vec![
                setting("shared", SettingKind::Text),
                setting("monitor", SettingKind::Select),
                setting("flag", SettingKind::Toggle),
                setting("bad key", SettingKind::Text),
                setting("private", SettingKind::Password),
                setting("protected", SettingKind::Text).with_extra([("secret_id".into(), json!("x"))].into()),
            ]));
        let at = At::new(&manifest.id, Point::Window, "bar#one");
        let read = |shared: Value, by_instance: Value| {
            let point = serde_json::from_value(json!({
                "kind":"plugin-window/v1", "id":"bar", "title":{"zh":"条", "en":"Bar"}, "window":"small",
                "edge":{"side":"bottom","thickness":48}, "screen_setting":shared, "screen_setting_by_instance":by_instance
            })).unwrap();
            Declaration::read(&point, &at, &manifest)
        };
        assert!(read(json!("shared"), json!({"one":"monitor","a-2_b":"shared"})).is_ok());
        for key in [json!(0), json!(""), json!("bad key"), json!("flag"), json!("missing"), json!("private"), json!("protected")] {
            assert!(read(key.clone(), json!({})).is_err_and(|why| why.is(Failure::BAD_PARAMS)));
            assert!(read(json!("shared"), json!({"two":key})).is_err_and(|why| why.is(Failure::BAD_PARAMS)));
        }
        for map in [json!(null), json!([]), json!({"":"shared"}), json!({"bar#one":"shared"}), json!({"a.b":"shared"}),
            json!({"two":"@b/other#monitor"}), json!({("a".repeat(65)):"shared"})]
        {
            assert!(read(json!("shared"), map).is_err_and(|why| why.is(Failure::BAD_PARAMS)));
        }
    }
}
