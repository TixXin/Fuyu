use std::{
    collections::BTreeSet,
    path::Path,
    time::{Duration, SystemTime},
};

use serde::Serialize;
use serde_json::{json, Value};

pub const EVENT: &str = "systemContext.changed";
pub const EVENTS: [&str; 7] = ["app", "idle", "lock", "sleep", "power", "network", "displays"];
const IDLE_AFTER_SECONDS: u32 = 60;
pub const TICK: Duration = Duration::from_secs(2);
const WAKE_GAP: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct ContextApp {
    pub name: String,
    pub id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct ContextIdle {
    pub idle: bool,
    pub seconds: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ContextPower {
    pub on_battery: Option<bool>,
    pub percent: Option<u8>,
    pub saver: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct ContextNetwork {
    pub online: bool,
    pub kind: Option<String>,
    pub metered: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct ContextPrimary {
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct ContextDisplays {
    pub count: u32,
    pub primary: Option<ContextPrimary>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct ContextSnapshot {
    pub app: Option<ContextApp>,
    pub idle: ContextIdle,
    pub locked: Option<bool>,
    pub power: ContextPower,
    pub network: ContextNetwork,
    pub displays: ContextDisplays,
}

pub fn app_from_path(path: &str) -> ContextApp {
    let file = Path::new(path).file_name().map(|name| name.to_string_lossy().into_owned());
    let name = Path::new(path).file_stem().map_or_else(|| path.to_owned(), |stem| stem.to_string_lossy().into_owned());
    ContextApp { name, id: file }
}

pub fn idle_of(seconds: u32) -> ContextIdle {
    ContextIdle { idle: seconds >= IDLE_AFTER_SECONDS, seconds }
}

pub fn changed<T: PartialEq + Clone>(seen: &mut Option<T>, now: T) -> Option<T> {
    let first = seen.is_none();
    if seen.as_ref() == Some(&now) {
        return None;
    }
    *seen = Some(now.clone());
    (!first).then_some(now)
}

pub fn woke(before: SystemTime, after: SystemTime) -> bool {
    after.duration_since(before).is_ok_and(|gap| gap > TICK + WAKE_GAP)
}

pub fn slept(before: SystemTime, after: SystemTime) -> Option<Value> {
    if !woke(before, after) {
        return None;
    }
    let since = before.duration_since(SystemTime::UNIX_EPOCH).ok().map(|gap| gap.as_millis() as u64);
    Some(json!({ "asleep": false, "since": since }))
}

pub fn wanted(events: Vec<String>) -> BTreeSet<String> {
    events.into_iter().filter(|event| EVENTS.contains(&event.as_str())).collect()
}

#[cfg(test)]
mod tests {
    use std::{
        path::Path,
        time::{Duration, SystemTime},
    };

    use super::{app_from_path, changed, idle_of, slept, wanted, woke};

    #[test]
    fn an_app_is_named_by_its_file_and_keeps_the_file_name_as_id() {
        let path = Path::new("Applications").join("Safari.app");
        let app = app_from_path(&path.to_string_lossy());
        assert_eq!(app.name, "Safari");
        assert_eq!(app.id.as_deref(), Some("Safari.app"));
    }

    #[test]
    fn a_minute_without_input_counts_as_idle() {
        assert!(!idle_of(59).idle);
        assert!(idle_of(60).idle);
        assert_eq!(idle_of(75).seconds, 75);
    }

    #[test]
    fn only_a_change_after_the_first_look_is_reported() {
        let mut seen = None;
        assert_eq!(changed(&mut seen, 1), None, "the first value only sets the baseline");
        assert_eq!(changed(&mut seen, 1), None);
        assert_eq!(changed(&mut seen, 2), Some(2));
        assert_eq!(seen, Some(2));
    }

    #[test]
    fn a_long_gap_between_two_ticks_means_the_computer_woke_up() {
        let before = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
        assert!(!woke(before, before + Duration::from_secs(3)));
        assert!(woke(before, before + Duration::from_secs(60)));
        assert!(!woke(before, before - Duration::from_secs(60)), "a clock set back is not a wake");
    }

    #[test]
    fn waking_up_says_when_the_computer_was_last_seen_awake() {
        let before = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
        assert_eq!(slept(before, before + Duration::from_secs(60)), Some(serde_json::json!({ "asleep": false, "since": 1_000_000 })));
        assert_eq!(slept(before, before + Duration::from_secs(3)), None);
    }

    #[test]
    fn only_known_events_are_watched() {
        let events = wanted(vec!["app".into(), "power".into(), "weather".into(), "app".into()]);
        assert_eq!(events.into_iter().collect::<Vec<_>>(), ["app", "power"]);
    }
}
