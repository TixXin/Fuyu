#[cfg(target_os = "macos")]
pub(super) mod mac;
#[cfg(windows)]
pub(super) mod win;

use fuyu_system_sound::audio::{Output, OutputKind};

#[cfg(any(windows, test))]
const WIN_FORM_SPEAKERS: u32 = 1;
#[cfg(any(windows, test))]
const WIN_FORM_HEADPHONES: u32 = 3;
#[cfg(any(windows, test))]
const WIN_FORM_HEADSET: u32 = 5;
#[cfg(any(windows, test))]
const WIN_FORM_DIGITAL_DISPLAY: u32 = 9;

#[cfg(any(target_os = "macos", test))]
const MAC_TRANSPORT_BLUETOOTH: u32 = 0x626c_7565;
#[cfg(any(target_os = "macos", test))]
const MAC_TRANSPORT_BLUETOOTH_LE: u32 = 0x626c_6561;
#[cfg(any(target_os = "macos", test))]
const MAC_TRANSPORT_USB: u32 = 0x7573_6220;
#[cfg(any(target_os = "macos", test))]
const MAC_TRANSPORT_BUILT_IN: u32 = 0x626c_746e;
#[cfg(any(target_os = "macos", test))]
const MAC_TRANSPORT_HDMI: u32 = 0x6864_6d69;
#[cfg(any(target_os = "macos", test))]
const MAC_TRANSPORT_DISPLAYPORT: u32 = 0x6470_7274;

fn looks_like_bluetooth(lower_name: &str) -> bool {
    lower_name.contains("bluetooth")
        || lower_name.contains("airpods")
        || lower_name.contains("buds")
        || lower_name.contains("wh-1000")
        || lower_name.contains("wf-1000")
}

fn looks_like_monitor(lower_name: &str) -> bool {
    lower_name.contains("hdmi")
        || lower_name.contains("displayport")
        || lower_name.contains("monitor")
        || lower_name.contains("display")
}

fn looks_like_headset(lower_name: &str) -> bool {
    lower_name.contains("headset") || lower_name.contains("耳麦")
}

fn looks_like_headphones(lower_name: &str) -> bool {
    lower_name.contains("headphone")
        || lower_name.contains("earphone")
        || lower_name.contains("耳机")
}

#[cfg(any(windows, test))]
pub(super) fn classify_windows(form_factor: u32, enumerator: &str, name: &str) -> OutputKind {
    let enum_upper = enumerator.to_ascii_uppercase();
    let lower_name = name.to_ascii_lowercase();
    if enum_upper.contains("BTH") || looks_like_bluetooth(&lower_name) {
        return OutputKind::Bluetooth;
    }
    if form_factor == WIN_FORM_HEADSET || looks_like_headset(&lower_name) {
        return OutputKind::Headset;
    }
    if form_factor == WIN_FORM_HEADPHONES || looks_like_headphones(&lower_name) {
        return OutputKind::Headphones;
    }
    if form_factor == WIN_FORM_DIGITAL_DISPLAY || looks_like_monitor(&lower_name) {
        return OutputKind::Monitor;
    }
    if enum_upper.contains("USB") {
        return OutputKind::Usb;
    }
    if form_factor == WIN_FORM_SPEAKERS
        || lower_name.contains("speaker")
        || lower_name.contains("扬声器")
    {
        return OutputKind::Speaker;
    }
    OutputKind::Other
}

#[cfg(any(target_os = "macos", test))]
pub(super) fn classify_macos(transport_code: u32, has_input: bool, name: &str) -> OutputKind {
    let lower_name = name.to_ascii_lowercase();
    if transport_code == MAC_TRANSPORT_BLUETOOTH
        || transport_code == MAC_TRANSPORT_BLUETOOTH_LE
        || looks_like_bluetooth(&lower_name)
    {
        return OutputKind::Bluetooth;
    }
    if transport_code == MAC_TRANSPORT_HDMI
        || transport_code == MAC_TRANSPORT_DISPLAYPORT
        || looks_like_monitor(&lower_name)
    {
        return OutputKind::Monitor;
    }
    if transport_code == MAC_TRANSPORT_USB {
        if has_input || looks_like_headset(&lower_name) {
            return OutputKind::Headset;
        }
        if looks_like_headphones(&lower_name) {
            return OutputKind::Headphones;
        }
        return OutputKind::Usb;
    }
    if transport_code == MAC_TRANSPORT_BUILT_IN {
        if looks_like_headset(&lower_name) {
            return OutputKind::Headset;
        }
        if looks_like_headphones(&lower_name) {
            return OutputKind::Headphones;
        }
        return OutputKind::Speaker;
    }
    if looks_like_headset(&lower_name) {
        return OutputKind::Headset;
    }
    if looks_like_headphones(&lower_name) {
        return OutputKind::Headphones;
    }
    if lower_name.contains("speaker") || lower_name.contains("扬声器") {
        return OutputKind::Speaker;
    }
    OutputKind::Other
}

pub(super) fn sort_outputs(devices: &mut [Output]) {
    devices.sort_by(|left, right| {
        right
            .is_default
            .cmp(&left.is_default)
            .then_with(|| left.name.to_ascii_lowercase().cmp(&right.name.to_ascii_lowercase()))
            .then_with(|| left.id.cmp(&right.id))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_classification_identifies_bluetooth_headset_headphones_monitor_usb_and_speaker() {
        assert_eq!(
            classify_windows(3, "BTHENUM", "WH-1000XM5 Stereo"),
            OutputKind::Bluetooth
        );
        assert_eq!(
            classify_windows(5, "USB", "HyperX Cloud Headset"),
            OutputKind::Headset
        );
        assert_eq!(
            classify_windows(3, "HDAUDIO", "Headphones (Realtek)"),
            OutputKind::Headphones
        );
        assert_eq!(
            classify_windows(9, "HDAUDIO", "DELL U2723QE (NVIDIA High Definition Audio)"),
            OutputKind::Monitor
        );
        assert_eq!(
            classify_windows(1, "USB", "USB Audio DAC"),
            OutputKind::Usb
        );
        assert_eq!(
            classify_windows(1, "HDAUDIO", "扬声器 (Realtek(R) Audio)"),
            OutputKind::Speaker
        );
        assert_eq!(classify_windows(0, "VIRTUAL", "Line 1"), OutputKind::Other);
    }

    #[test]
    fn macos_classification_identifies_bluetooth_usb_hdmi_and_builtin_outputs() {
        assert_eq!(
            classify_macos(MAC_TRANSPORT_BLUETOOTH, false, "AirPods Pro"),
            OutputKind::Bluetooth
        );
        assert_eq!(
            classify_macos(MAC_TRANSPORT_BLUETOOTH_LE, false, "LE Buds"),
            OutputKind::Bluetooth
        );
        assert_eq!(
            classify_macos(MAC_TRANSPORT_USB, true, "Logitech USB Audio"),
            OutputKind::Headset
        );
        assert_eq!(
            classify_macos(MAC_TRANSPORT_USB, false, "USB DAC"),
            OutputKind::Usb
        );
        assert_eq!(
            classify_macos(MAC_TRANSPORT_HDMI, false, "LG HDR 4K"),
            OutputKind::Monitor
        );
        assert_eq!(
            classify_macos(MAC_TRANSPORT_BUILT_IN, false, "External Headset"),
            OutputKind::Headset
        );
        assert_eq!(
            classify_macos(MAC_TRANSPORT_BUILT_IN, false, "External Headphones"),
            OutputKind::Headphones
        );
        assert_eq!(
            classify_macos(MAC_TRANSPORT_BUILT_IN, false, "MacBook Pro Speakers"),
            OutputKind::Speaker
        );
    }

    #[test]
    fn sort_outputs_places_default_first_then_case_insensitive_name_then_id() {
        let mut list = vec![
            Output::new("2".into(), "Zulu Speaker".into(), OutputKind::Speaker, false),
            Output::new("b".into(), "alpha".into(), OutputKind::Usb, false),
            Output::new("a".into(), "Alpha".into(), OutputKind::Monitor, false),
            Output::new("3".into(), "Middle Pods".into(), OutputKind::Bluetooth, true),
        ];
        sort_outputs(&mut list);
        let ids: Vec<&str> = list.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(ids, ["3", "a", "b", "2"]);
    }
}
