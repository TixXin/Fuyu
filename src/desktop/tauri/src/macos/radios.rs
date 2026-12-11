use std::{
    ffi::{c_int, c_void, CStr},
    process::Command,
};

const GET_POWER: &CStr = c"IOBluetoothPreferenceGetControllerPowerState";
const SET_POWER: &CStr = c"IOBluetoothPreferenceSetControllerPowerState";
const NETWORKSETUP: &str = "/usr/sbin/networksetup";
const NO_BLUETOOTH_ACCESS: &str = "Fuyu has no Bluetooth permission; allow it in System Settings > Privacy & Security > Bluetooth.";

fn symbol(name: &CStr) -> Option<*mut c_void> {
    let found = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
    (!found.is_null()).then_some(found)
}

pub(crate) fn bluetooth_on() -> Option<bool> {
    if !super::bluetooth_access::allowed() {
        return None;
    }
    let get = symbol(GET_POWER)?;
    let get = unsafe { std::mem::transmute::<*mut c_void, extern "C" fn() -> c_int>(get) };
    Some(get() != 0)
}

pub(crate) fn set_bluetooth(on: bool) -> Result<(), String> {
    if !super::bluetooth_access::allowed() {
        return Err(NO_BLUETOOTH_ACCESS.to_owned());
    }
    let set = symbol(SET_POWER).ok_or_else(|| "macOS does not let apps switch Bluetooth here.".to_owned())?;
    let set = unsafe { std::mem::transmute::<*mut c_void, extern "C" fn(c_int)>(set) };
    set(c_int::from(on));
    Ok(())
}

pub(crate) fn wifi_device_from(listing: &str) -> Option<String> {
    let mut lines = listing.lines().map(str::trim);
    while let Some(line) = lines.next() {
        let Some(port) = line.strip_prefix("Hardware Port:") else { continue };
        let port = port.trim();
        if port != "Wi-Fi" && port != "AirPort" {
            continue;
        }
        return lines.next().and_then(|next| next.strip_prefix("Device:")).map(|device| device.trim().to_owned()).filter(|device| !device.is_empty());
    }
    None
}

fn wifi_device() -> Option<String> {
    let output = Command::new(NETWORKSETUP).arg("-listallhardwareports").output().ok()?;
    wifi_device_from(&String::from_utf8_lossy(&output.stdout))
}

pub(crate) fn wifi_on() -> Option<bool> {
    let device = wifi_device()?;
    let output = Command::new(NETWORKSETUP).args(["-getairportpower", &device]).output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let state = text.trim().rsplit(':').next()?.trim().to_ascii_lowercase();
    match state.as_str() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

pub(crate) fn set_wifi(on: bool) -> Result<(), String> {
    let device = wifi_device().ok_or_else(|| "This Mac has no Wi-Fi.".to_owned())?;
    let status = Command::new(NETWORKSETUP)
        .args(["-setairportpower", &device, if on { "on" } else { "off" }])
        .status()
        .map_err(|error| format!("Could not run networksetup: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("networksetup could not switch Wi-Fi: {status}"))
    }
}
