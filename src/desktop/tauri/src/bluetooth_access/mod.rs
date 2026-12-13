#[tauri::command]
pub fn get_bluetooth_battery_access() -> serde_json::Value {
    crate::kernel::system_table::call("get_bluetooth_battery_access")
}

#[tauri::command]
pub async fn request_bluetooth_battery_access() -> serde_json::Value {
    tauri::async_runtime::spawn_blocking(|| crate::kernel::system_table::call("request_bluetooth_battery_access"))
        .await
        .unwrap_or_else(|_| serde_json::json!("notDetermined"))
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub fn open_bluetooth_privacy_settings() -> Result<(), String> {
    tauri_plugin_opener::open_url(fuyu_kernel::bluetooth_access::PRIVACY_PAGE, None::<&str>).map_err(|error| error.to_string())
}

#[cfg(not(target_os = "macos"))]
#[tauri::command]
pub fn open_bluetooth_privacy_settings() -> Result<(), String> {
    Err("There is no Bluetooth privacy page to open on this system.".to_string())
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::bluetooth_access::get_bluetooth_battery_access,
            crate::bluetooth_access::request_bluetooth_battery_access,
            crate::bluetooth_access::open_bluetooth_privacy_settings,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
