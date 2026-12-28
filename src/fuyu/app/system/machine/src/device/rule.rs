use std::time::Duration;

use fuyu_system_machine::device::Cause;
#[cfg(any(windows, test))]
use fuyu_system_machine::device::PeripheralKind;

pub const ASLEEP_AFTER: Duration = Duration::from_secs(2);

#[cfg(any(windows, test))]
pub fn holds_device(start: Option<u64>, stop: Option<u64>) -> bool {
    start.is_some_and(|start| start > 0) && stop == Some(0)
}

#[cfg(any(windows, test))]
pub fn app_label(key: &str, packaged: bool) -> String {
    if !packaged {
        let file = key.rsplit(['#', '\\', '/']).next().unwrap_or(key);
        return file
            .rsplit_once('.')
            .map_or(file, |(stem, _)| stem)
            .to_string();
    }
    let name = key.rsplit_once('_').map_or(key, |(name, _)| name);
    name.split_once('.')
        .map_or(name, |(_, app)| app)
        .to_string()
}

#[cfg(any(windows, test))]
pub fn address_in(instance: &str) -> Option<String> {
    let mut depth = 0u32;
    let outside: String = instance
        .chars()
        .map(|c| match c {
            '{' => {
                depth += 1;
                '&'
            }
            '}' => {
                depth = depth.saturating_sub(1);
                '&'
            }
            _ if depth > 0 => '&',
            other => other,
        })
        .collect();
    outside
        .split(['\\', '&', '_', '#'])
        .rfind(|word| word.len() == 12 && word.chars().all(|c| c.is_ascii_hexdigit()))
        .filter(|word| word.chars().any(|c| c != '0'))
        .map(str::to_ascii_lowercase)
}

#[cfg(any(windows, test))]
pub fn kind_of_class(class: u32) -> PeripheralKind {
    const SOUND: u32 = 4;
    const INPUT: u32 = 5;
    let (major, minor) = ((class >> 8) & 0x1f, (class >> 2) & 0x3f);
    match (major, minor) {
        (SOUND, 1 | 2 | 6) => PeripheralKind::Headphones,
        (SOUND, 5) => PeripheralKind::Speaker,
        (INPUT, _) if minor & 0x10 != 0 => PeripheralKind::Keyboard,
        (INPUT, _) if minor & 0x20 != 0 => PeripheralKind::Mouse,
        (INPUT, _) if matches!(minor & 0x0f, 1 | 2) => PeripheralKind::Gamepad,
        _ => PeripheralKind::Other,
    }
}

#[cfg(any(windows, test))]
pub fn kind_of_appearance(category: u16, subcategory: u16) -> PeripheralKind {
    const INPUT: u16 = 15;
    const SPEAKER: u16 = 33;
    const WORN_AUDIO: u16 = 37;
    match (category, subcategory) {
        (INPUT, 1) => PeripheralKind::Keyboard,
        (INPUT, 2) => PeripheralKind::Mouse,
        (INPUT, 3 | 4) => PeripheralKind::Gamepad,
        (INPUT, 9) => PeripheralKind::Trackpad,
        (SPEAKER, _) => PeripheralKind::Speaker,
        (WORN_AUDIO, _) => PeripheralKind::Headphones,
        _ => PeripheralKind::Other,
    }
}

pub fn sorted(mut apps: Vec<String>) -> Vec<String> {
    apps.sort_by_cached_key(|app| (app.to_lowercase(), app.clone()));
    apps.dedup();
    apps
}

#[derive(Debug, Default)]
pub struct Toggle {
    last: Option<bool>,
}

impl Toggle {
    pub fn update(&mut self, on: bool, since_last_read: Duration) -> Option<(bool, Cause)> {
        let previous = self.last.replace(on)?;
        if previous == on {
            return None;
        }
        let cause = if since_last_read >= ASLEEP_AFTER {
            Cause::Wake
        } else {
            Cause::Key
        };
        Some((on, cause))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: Duration = Duration::from_millis(150);

    #[test]
    fn a_device_is_held_only_while_it_has_started_and_not_stopped() {
        assert!(holds_device(Some(1), Some(0)));
        assert!(!holds_device(Some(1), Some(2)));
        assert!(!holds_device(Some(0), Some(0)));
        assert!(!holds_device(None, Some(0)));
        assert!(!holds_device(Some(1), None));
    }

    #[test]
    fn program_names_come_out_of_the_registry_keys() {
        assert_eq!(app_label("C:#Program Files#Zoom#Zoom.exe", false), "Zoom");
        assert_eq!(
            app_label("Microsoft.WindowsCamera_8wekyb3d8bbwe", true),
            "WindowsCamera"
        );
        assert_eq!(app_label("Spotify_abc", true), "Spotify");
    }

    #[test]
    fn the_address_is_taken_from_an_instance_and_not_from_the_service_id() {
        let classic = r"BTHENUM\{0000111e-0000-1000-8000-00805f9b34fb}_LOCALMFG&0002\7&1a2b3c4d&0&AABBCCDDEEFF_C00000000";
        assert_eq!(address_in(classic).as_deref(), Some("aabbccddeeff"));
        let low = r"BTHLE\Dev_aabbccddeeff\8&2b&0&aabbccddeeff";
        assert_eq!(address_in(low).as_deref(), Some("aabbccddeeff"));
        let local = r"BTHENUM\{0000111e-0000-1000-8000-00805f9b34fb}\7&1a&0&000000000000_00000000";
        assert_eq!(address_in(local), None);
    }

    #[test]
    fn the_kind_comes_from_the_class_or_the_appearance() {
        let class = |major: u32, minor: u32| (major << 8) | (minor << 2);
        assert_eq!(kind_of_class(class(4, 6)), PeripheralKind::Headphones);
        assert_eq!(kind_of_class(class(5, 0x10)), PeripheralKind::Keyboard);
        assert_eq!(kind_of_class(class(5, 0x20)), PeripheralKind::Mouse);
        assert_eq!(kind_of_class(class(5, 2)), PeripheralKind::Gamepad);
        assert_eq!(kind_of_class(class(1, 0)), PeripheralKind::Other);
        assert_eq!(kind_of_appearance(15, 2), PeripheralKind::Mouse);
        assert_eq!(kind_of_appearance(0, 0), PeripheralKind::Other);
    }

    #[test]
    fn names_are_sorted_without_repeats() {
        let apps = ["zoom", "Chrome", "zoom", "chrome"]
            .map(String::from)
            .to_vec();
        assert_eq!(sorted(apps), ["Chrome", "chrome", "zoom"]);
    }

    #[test]
    fn the_first_reading_only_remembers_and_a_long_gap_means_sleep() {
        let mut key = Toggle::default();
        assert_eq!(key.update(true, TICK), None);
        assert_eq!(key.update(true, TICK), None);
        assert_eq!(key.update(false, TICK), Some((false, Cause::Key)));
        assert_eq!(
            key.update(true, Duration::from_secs(30)),
            Some((true, Cause::Wake))
        );
    }
}
