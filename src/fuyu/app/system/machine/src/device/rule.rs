use std::time::Duration;

use fuyu_system_machine::device::Cause;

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
