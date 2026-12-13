use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BluetoothBatteryAccess {
    NotDetermined,
    Denied,
    Allowed,
    Unsupported,
}

pub const PRIVACY_PAGE: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Bluetooth";

#[cfg(target_os = "macos")]
fn from_platform(access: fuyu_platform::macos::bluetooth_access::Access) -> BluetoothBatteryAccess {
    use fuyu_platform::macos::bluetooth_access::Access;
    match access {
        Access::NotDetermined => BluetoothBatteryAccess::NotDetermined,
        Access::Denied => BluetoothBatteryAccess::Denied,
        Access::Allowed => BluetoothBatteryAccess::Allowed,
    }
}

#[cfg(target_os = "macos")]
pub fn access() -> BluetoothBatteryAccess {
    from_platform(fuyu_platform::macos::bluetooth_access::access())
}

#[cfg(target_os = "macos")]
pub fn request() -> BluetoothBatteryAccess {
    from_platform(fuyu_platform::macos::bluetooth_access::request())
}

#[cfg(not(target_os = "macos"))]
pub fn access() -> BluetoothBatteryAccess {
    BluetoothBatteryAccess::Unsupported
}

#[cfg(not(target_os = "macos"))]
pub fn request() -> BluetoothBatteryAccess {
    BluetoothBatteryAccess::Unsupported
}

pub fn register(table: &mut crate::commands::CommandTable) -> Result<(), String> {
    table.register_typed("get_bluetooth_battery_access", |_: serde_json::Value, _| Ok(access()))?;
    table.register_typed("request_bluetooth_battery_access", |_: serde_json::Value, _| Ok(request()))?;
    Ok(())
}
