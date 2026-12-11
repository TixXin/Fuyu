use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};

fn find(kind: RadioKind) -> Option<Radio> {
    let radios = Radio::GetRadiosAsync().ok()?.join().ok()?;
    radios.into_iter().find(|radio| radio.Kind().ok() == Some(kind))
}

fn state(kind: RadioKind) -> Option<bool> {
    find(kind).and_then(|radio| radio.State().ok()).map(|state| state == RadioState::On)
}

fn set(kind: RadioKind, on: bool, missing: &str) -> Result<(), String> {
    let access = Radio::RequestAccessAsync().and_then(|operation| operation.join()).map_err(|error| error.to_string())?;
    if access != RadioAccessStatus::Allowed {
        return Err("Windows does not let apps switch radios; allow it in Settings > Privacy & security > Radios.".to_owned());
    }
    let radio = find(kind).ok_or_else(|| missing.to_owned())?;
    let answer = radio
        .SetStateAsync(if on { RadioState::On } else { RadioState::Off })
        .and_then(|operation| operation.join())
        .map_err(|error| error.to_string())?;
    if answer == RadioAccessStatus::Allowed {
        Ok(())
    } else {
        Err("Windows refused to switch the radio.".to_owned())
    }
}

pub(crate) fn bluetooth_on() -> Option<bool> {
    state(RadioKind::Bluetooth)
}

pub(crate) fn set_bluetooth(on: bool) -> Result<(), String> {
    set(RadioKind::Bluetooth, on, "This computer has no Bluetooth radio.")
}

pub(crate) fn wifi_on() -> Option<bool> {
    state(RadioKind::WiFi)
}

pub(crate) fn set_wifi(on: bool) -> Result<(), String> {
    set(RadioKind::WiFi, on, "This computer has no Wi-Fi radio.")
}
