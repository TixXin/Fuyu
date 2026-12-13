pub use fuyu_kernel::bluetooth_access::BluetoothBatteryAccess;

#[cfg(target_os = "macos")]
#[tauri::command]
pub fn get_bluetooth_battery_access() -> BluetoothBatteryAccess {
    fuyu_kernel::bluetooth_access::access()
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub async fn request_bluetooth_battery_access() -> BluetoothBatteryAccess {
    tauri::async_runtime::spawn_blocking(fuyu_kernel::bluetooth_access::request)
        .await
        .unwrap_or(BluetoothBatteryAccess::NotDetermined)
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub fn open_bluetooth_privacy_settings() -> Result<(), String> {
    tauri_plugin_opener::open_url(fuyu_kernel::bluetooth_access::PRIVACY_PAGE, None::<&str>).map_err(|error| error.to_string())
}

#[cfg(not(target_os = "macos"))]
#[tauri::command]
pub fn get_bluetooth_battery_access() -> BluetoothBatteryAccess {
    BluetoothBatteryAccess::Unsupported
}

#[cfg(not(target_os = "macos"))]
#[tauri::command]
pub async fn request_bluetooth_battery_access() -> BluetoothBatteryAccess {
    BluetoothBatteryAccess::Unsupported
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
