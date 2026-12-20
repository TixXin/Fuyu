use serde::Serialize;

#[cfg(debug_assertions)]
pub mod dev_override;
pub mod watch;

#[cfg(debug_assertions)]
pub fn set_dev_override(value: Option<(Vec<String>, Vec<String>)>) {
    dev_override::set(value);
    watch::wake_global();
}

#[cfg(debug_assertions)]
pub fn get_dev_override() -> Option<(Vec<String>, Vec<String>)> {
    dev_override::get()
}

pub const UNKNOWN_APP: &str = "";

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceUse {
    pub camera: Vec<String>,
    pub microphone: Vec<String>,
}

pub fn in_use(start: Option<u64>, stop: Option<u64>) -> bool {
    start.is_some_and(|start| start > 0) && stop == Some(0)
}

pub fn app_label(key: &str, packaged: bool) -> String {
    if !packaged {
        let file = key.rsplit(['#', '\\', '/']).next().unwrap_or(key);
        return file.rsplit_once('.').map_or(file, |(stem, _)| stem).to_string();
    }
    let name = key.rsplit_once('_').map_or(key, |(name, _)| name);
    name.split_once('.').map_or(name, |(_, app)| app).to_string()
}

pub fn sorted(mut apps: Vec<String>) -> Vec<String> {
    apps.sort_by_key(|app| app.to_lowercase());
    apps.dedup();
    apps
}

pub fn in_use_by_someone(in_use: bool) -> Vec<String> {
    if in_use {
        vec![UNKNOWN_APP.to_string()]
    } else {
        Vec::new()
    }
}

pub fn windows_privacy_page(device: &str) -> Option<&'static str> {
    match device {
        "camera" => Some("ms-settings:privacy-webcam"),
        "microphone" => Some("ms-settings:privacy-microphone"),
        _ => None,
    }
}

pub fn macos_privacy_page(device: &str) -> Option<&'static str> {
    match device {
        "camera" => Some("x-apple.systempreferences:com.apple.preference.security?Privacy_Camera"),
        "microphone" => Some("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"),
        _ => None,
    }
}

pub fn register(
    table: &mut crate::commands::CommandTable,
    read_device_use: impl Fn() -> DeviceUse + Send + Sync + 'static,
) -> Result<(), String> {
    table.register_typed("get_device_use", move |_: serde_json::Value, _| Ok(current(&read_device_use)))?;
    Ok(())
}

pub fn current(read_device_use: &dyn Fn() -> DeviceUse) -> DeviceUse {
    #[cfg(debug_assertions)]
    if let Some((camera, microphone)) = get_dev_override() {
        return DeviceUse { camera, microphone };
    }
    read_device_use()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_use_is_ongoing_while_it_has_started_and_not_stopped() {
        assert!(in_use(Some(133_000_000_000_000_000), Some(0)));
        assert!(!in_use(Some(133_000_000_000_000_000), Some(133_000_000_000_000_001)));
        assert!(!in_use(Some(0), Some(0)));
        assert!(!in_use(None, Some(0)));
        assert!(!in_use(Some(1), None));
    }

    #[test]
    fn keys_are_named_after_the_program_or_the_store_app() {
        assert_eq!(app_label(r"C:#Program Files#Zoom#bin#Zoom.exe", false), "Zoom");
        assert_eq!(app_label(r"C:#Users#a#AppData#Local#Discord#app-1.0#Discord.exe", false), "Discord");
        assert_eq!(app_label("Microsoft.WindowsCamera_8wekyb3d8bbwe", true), "WindowsCamera");
        assert_eq!(app_label("OpenAI.Codex_2p2nqsd0c76g0", true), "Codex");
        assert_eq!(app_label("SomeApp", true), "SomeApp");
    }

    #[test]
    fn apps_are_sorted_without_repeats_and_unknown_users_are_an_empty_name() {
        assert_eq!(sorted(vec!["zoom".into(), "FaceTime".into(), "zoom".into()]), ["FaceTime", "zoom"]);
        assert_eq!(in_use_by_someone(true), [""]);
        assert!(in_use_by_someone(false).is_empty());
        assert!(macos_privacy_page("camera").is_some_and(|page| page.ends_with("Privacy_Camera")));
        assert_eq!(macos_privacy_page("speaker"), None);
        assert_eq!(windows_privacy_page("camera"), Some("ms-settings:privacy-webcam"));
        assert_eq!(windows_privacy_page("speaker"), None);
    }
}
