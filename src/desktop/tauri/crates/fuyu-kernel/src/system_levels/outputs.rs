use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum AudioOutputKind {
    Bluetooth,
    Headphones,
    Headset,
    Speaker,
    Monitor,
    Usb,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct AudioOutputDevice {
    pub id: String,
    pub name: String,
    pub kind: AudioOutputKind,
    pub is_default: bool,
}

const WIN_FORM_SPEAKERS: u32 = 1;
const WIN_FORM_HEADPHONES: u32 = 3;
const WIN_FORM_HEADSET: u32 = 5;
const WIN_FORM_DIGITAL_DISPLAY: u32 = 9;

const MAC_TRANSPORT_BLUETOOTH: u32 = 0x626c_7565;
const MAC_TRANSPORT_BLUETOOTH_LE: u32 = 0x626c_6561;
const MAC_TRANSPORT_USB: u32 = 0x7573_6220;
const MAC_TRANSPORT_BUILT_IN: u32 = 0x626c_746e;
const MAC_TRANSPORT_HDMI: u32 = 0x6864_6d69;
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
    lower_name.contains("headphone") || lower_name.contains("earphone") || lower_name.contains("耳机")
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn classify_windows_output(
    form_factor: u32,
    enumerator: &str,
    name: &str,
) -> AudioOutputKind {
    let enum_upper = enumerator.to_ascii_uppercase();
    let lower_name = name.to_ascii_lowercase();
    if enum_upper.contains("BTH") || looks_like_bluetooth(&lower_name) {
        return AudioOutputKind::Bluetooth;
    }
    if form_factor == WIN_FORM_HEADSET || looks_like_headset(&lower_name) {
        return AudioOutputKind::Headset;
    }
    if form_factor == WIN_FORM_HEADPHONES || looks_like_headphones(&lower_name) {
        return AudioOutputKind::Headphones;
    }
    if form_factor == WIN_FORM_DIGITAL_DISPLAY || looks_like_monitor(&lower_name) {
        return AudioOutputKind::Monitor;
    }
    if enum_upper.contains("USB") {
        return AudioOutputKind::Usb;
    }
    if form_factor == WIN_FORM_SPEAKERS
        || lower_name.contains("speaker")
        || lower_name.contains("扬声器")
    {
        return AudioOutputKind::Speaker;
    }
    AudioOutputKind::Other
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn classify_macos_output(
    transport_code: u32,
    has_input: bool,
    name: &str,
) -> AudioOutputKind {
    let lower_name = name.to_ascii_lowercase();
    if transport_code == MAC_TRANSPORT_BLUETOOTH
        || transport_code == MAC_TRANSPORT_BLUETOOTH_LE
        || looks_like_bluetooth(&lower_name)
    {
        return AudioOutputKind::Bluetooth;
    }
    if transport_code == MAC_TRANSPORT_HDMI
        || transport_code == MAC_TRANSPORT_DISPLAYPORT
        || looks_like_monitor(&lower_name)
    {
        return AudioOutputKind::Monitor;
    }
    if transport_code == MAC_TRANSPORT_USB {
        if has_input || looks_like_headset(&lower_name) {
            return AudioOutputKind::Headset;
        }
        if looks_like_headphones(&lower_name) {
            return AudioOutputKind::Headphones;
        }
        return AudioOutputKind::Usb;
    }
    if transport_code == MAC_TRANSPORT_BUILT_IN {
        if looks_like_headphones(&lower_name) {
            return AudioOutputKind::Headphones;
        }
        return AudioOutputKind::Speaker;
    }
    if looks_like_headset(&lower_name) {
        return AudioOutputKind::Headset;
    }
    if looks_like_headphones(&lower_name) {
        return AudioOutputKind::Headphones;
    }
    if lower_name.contains("speaker") || lower_name.contains("扬声器") {
        return AudioOutputKind::Speaker;
    }
    AudioOutputKind::Other
}

pub fn sort_outputs(devices: &mut [AudioOutputDevice]) {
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
    fn windows_output_classification_covers_bluetooth_headset_monitor_usb_and_speaker() {
        assert_eq!(
            classify_windows_output(3, "BTHENUM", "WH-1000XM5 Stereo"),
            AudioOutputKind::Bluetooth
        );
        assert_eq!(
            classify_windows_output(5, "USB", "HyperX Cloud Headset"),
            AudioOutputKind::Headset
        );
        assert_eq!(
            classify_windows_output(3, "HDAUDIO", "Headphones (Realtek)"),
            AudioOutputKind::Headphones
        );
        assert_eq!(
            classify_windows_output(9, "HDAUDIO", "DELL U2723QE (NVIDIA High Definition Audio)"),
            AudioOutputKind::Monitor
        );
        assert_eq!(
            classify_windows_output(1, "USB", "USB Audio DAC"),
            AudioOutputKind::Usb
        );
        assert_eq!(
            classify_windows_output(1, "HDAUDIO", "扬声器 (Realtek(R) Audio)"),
            AudioOutputKind::Speaker
        );
    }

    #[test]
    fn macos_output_classification_covers_bluetooth_usb_hdmi_and_builtin() {
        assert_eq!(
            classify_macos_output(MAC_TRANSPORT_BLUETOOTH, false, "AirPods Pro"),
            AudioOutputKind::Bluetooth
        );
        assert_eq!(
            classify_macos_output(MAC_TRANSPORT_USB, true, "Logitech USB Headset"),
            AudioOutputKind::Headset
        );
        assert_eq!(
            classify_macos_output(MAC_TRANSPORT_USB, false, "USB DAC"),
            AudioOutputKind::Usb
        );
        assert_eq!(
            classify_macos_output(MAC_TRANSPORT_HDMI, false, "LG HDR 4K"),
            AudioOutputKind::Monitor
        );
        assert_eq!(
            classify_macos_output(MAC_TRANSPORT_BUILT_IN, false, "External Headphones"),
            AudioOutputKind::Headphones
        );
        assert_eq!(
            classify_macos_output(MAC_TRANSPORT_BUILT_IN, false, "MacBook Air Speakers"),
            AudioOutputKind::Speaker
        );
    }

    #[test]
    fn sort_outputs_places_default_device_first_then_alphabetical() {
        let mut list = vec![
            AudioOutputDevice { id: "2".into(), name: "Zulu Speaker".into(), kind: AudioOutputKind::Speaker, is_default: false },
            AudioOutputDevice { id: "1".into(), name: "Alpha Monitor".into(), kind: AudioOutputKind::Monitor, is_default: false },
            AudioOutputDevice { id: "3".into(), name: "Middle Pods".into(), kind: AudioOutputKind::Bluetooth, is_default: true },
        ];
        sort_outputs(&mut list);
        assert_eq!(list.iter().map(|item| item.id.as_str()).collect::<Vec<_>>(), vec!["3", "1", "2"]);
    }
}
