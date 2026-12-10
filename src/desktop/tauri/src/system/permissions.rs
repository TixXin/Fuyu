use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemPermission {
    kind: &'static str,
    granted: bool,
}

#[cfg(target_os = "macos")]
const PAGES: [(&str, &str); 3] = [
    ("accessibility", "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"),
    ("screenRecording", "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"),
    ("pasteboard", "x-apple.systempreferences:com.apple.preference.security?Privacy_Pasteboard"),
];

#[cfg(any(target_os = "macos", test))]
fn pasteboard_access_name(behavior: isize) -> &'static str {
    match behavior {
        1 => "ask",
        2 => "allow",
        3 => "deny",
        _ => "default",
    }
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn get_pasteboard_access(app: tauri::AppHandle) -> Option<&'static str> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(crate::macos::pasteboard::access_behavior());
    })
    .ok()?;
    let behavior = rx.recv_timeout(std::time::Duration::from_millis(500)).ok()??;
    Some(pasteboard_access_name(behavior))
}

#[cfg(not(target_os = "macos"))]
#[tauri::command]
pub async fn get_pasteboard_access() -> Option<&'static str> {
    None
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub fn get_system_permissions() -> Vec<SystemPermission> {
    vec![
        SystemPermission { kind: "accessibility", granted: crate::macos::accessibility::is_trusted() },
        SystemPermission { kind: "screenRecording", granted: crate::macos::screen_capture::has_access() },
    ]
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub fn open_system_permission(kind: String) -> Result<(), String> {
    let page = PAGES.iter().find(|(name, _)| *name == kind).map(|(_, page)| *page).ok_or_else(|| format!("Unknown permission {kind}."))?;
    tauri_plugin_opener::open_url(page, None::<&str>).map_err(|error| error.to_string())
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub fn request_system_permission(kind: String) -> Result<bool, String> {
    let granted = match kind.as_str() {
        "accessibility" => crate::macos::accessibility::ask_for_trust(),
        "screenRecording" => crate::macos::screen_capture::ask_for_access(),
        _ => return Err(format!("Unknown permission {kind}.")),
    };
    if !granted {
        open_system_permission(kind)?;
    }
    Ok(granted)
}

#[cfg(not(target_os = "macos"))]
#[tauri::command]
pub fn request_system_permission(kind: String) -> Result<bool, String> {
    Err(format!("There is no {kind} permission to ask for on this system."))
}

#[cfg(not(target_os = "macos"))]
#[tauri::command]
pub fn get_system_permissions() -> Vec<SystemPermission> {
    Vec::new()
}

#[cfg(not(target_os = "macos"))]
#[tauri::command]
pub fn open_system_permission(kind: String) -> Result<(), String> {
    Err(format!("There is no {kind} permission to open on this system."))
}

#[cfg(test)]
mod tests {
    use super::pasteboard_access_name;

    #[test]
    fn pasteboard_access_names_follow_the_appkit_values() {
        assert_eq!([0, 1, 2, 3, 9].map(pasteboard_access_name), ["default", "ask", "allow", "deny", "default"]);
    }
}
