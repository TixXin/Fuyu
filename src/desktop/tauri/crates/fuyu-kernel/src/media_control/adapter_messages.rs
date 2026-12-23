use serde_json::{Map, Value};

use super::timeline_clock::{Published, MAX_BACKSTEP_MS};

#[derive(Debug, Clone, Default)]
pub(super) struct Snapshot {
    pub(super) info: Map<String, Value>,
    pub(super) received_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Change {
    Track,
    Playback,
    Artwork,
    Position,
    Other,
}

pub(super) fn merge(current: &mut Map<String, Value>, line: &str) -> Option<Change> {
    let message: Value = serde_json::from_str(line).ok()?;
    if message.get("type").and_then(Value::as_str) != Some("data") {
        return None;
    }
    let payload = message.get("payload")?.as_object()?;
    let before = current.clone();
    if message.get("diff").and_then(Value::as_bool) != Some(true) {
        current.clear();
    }
    for (key, value) in payload {
        if value.is_null() {
            current.remove(key);
        } else {
            current.insert(key.clone(), value.clone());
        }
    }
    let differs = |keys: &[&str]| keys.iter().any(|key| before.get(*key) != current.get(*key));
    Some(if differs(&["title", "artist", "album", "bundleIdentifier"]) {
        Change::Track
    } else if differs(&["playing", "playbackRate"]) {
        Change::Playback
    } else if differs(&["artworkData"]) {
        Change::Artwork
    } else {
        Change::Other
    })
}

fn position_now(snapshot: &Snapshot, now_ms: i64) -> i64 {
    let info = &snapshot.info;
    let running = info.get("playing").and_then(Value::as_bool) == Some(true) && number(info, "playbackRate") != Some(0.0);
    published(info, snapshot.received_ms).projected(running, now_ms)
}

pub(super) fn receive(snapshot: &mut Snapshot, line: &str, now_ms: i64) -> Option<Change> {
    let elapsed = |info: &Map<String, Value>| (info.get("elapsedTime").cloned(), info.get("elapsedTimeMicros").cloned());
    let before = elapsed(&snapshot.info);
    let expected = position_now(snapshot, now_ms);
    let change = merge(&mut snapshot.info, line)?;
    if change == Change::Track || before != elapsed(&snapshot.info) || snapshot.received_ms == 0 {
        snapshot.received_ms = now_ms;
    }
    if change == Change::Other && (position_now(snapshot, now_ms) - expected).abs() > MAX_BACKSTEP_MS {
        return Some(Change::Position);
    }
    Some(change)
}

pub(super) fn text(info: &Map<String, Value>, key: &str) -> Option<String> {
    info.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

pub(super) fn number(info: &Map<String, Value>, key: &str) -> Option<f64> {
    info.get(key).and_then(Value::as_f64).filter(|value| value.is_finite())
}

pub(super) fn millis(info: &Map<String, Value>, key: &str) -> Option<i64> {
    number(info, &format!("{key}Micros"))
        .map(|micros| micros / 1000.0)
        .or_else(|| number(info, key).map(|seconds| seconds * 1000.0))
        .map(|ms| ms.max(0.0) as i64)
}

fn timestamp_ms(info: &Map<String, Value>) -> Option<i64> {
    if let Some(micros) = number(info, "timestampEpochMicros") {
        return Some((micros / 1000.0) as i64);
    }
    let stamp = text(info, "timestamp")?;
    chrono::DateTime::parse_from_rfc3339(&stamp)
        .ok()
        .map(|time| time.timestamp_millis())
}

pub(super) fn published(info: &Map<String, Value>, fallback_ms: i64) -> Published {
    Published {
        position_ms: millis(info, "elapsedTime").unwrap_or(0),
        updated_ms: Some(timestamp_ms(info).unwrap_or(fallback_ms)),
        rate: number(info, "playbackRate").unwrap_or(1.0),
        duration_ms: millis(info, "duration").unwrap_or(0),
    }
}

#[cfg(test)]
mod tests {
    use super::{merge, published, receive, Change, Snapshot};
    use crate::media_control::timeline_clock::TimelineClock;
    use serde_json::{json, Map};

    #[test]
    fn full_payloads_replace_and_diffs_patch_the_state() {
        let mut info = Map::new();
        let full = r#"{"type":"data","diff":false,"payload":{"title":"A","artist":"X","playing":true,"elapsedTime":1}}"#;
        assert_eq!(merge(&mut info, full), Some(Change::Track));
        assert_eq!(merge(&mut info, r#"{"type":"data","diff":true,"payload":{"playing":false}}"#), Some(Change::Playback));
        assert_eq!(merge(&mut info, r#"{"type":"data","diff":true,"payload":{"elapsedTime":5}}"#), Some(Change::Other));
        assert_eq!(merge(&mut info, r#"{"type":"data","diff":true,"payload":{"artworkData":"AAAA","artworkMimeType":"image/jpeg"}}"#), Some(Change::Artwork));
        assert_eq!(merge(&mut info, r#"{"type":"data","diff":true,"payload":{"artworkData":"AAAA","elapsedTime":6}}"#), Some(Change::Other));
        assert_eq!(merge(&mut info, r#"{"type":"data","diff":true,"payload":{"title":"B","artworkData":"BBBB"}}"#), Some(Change::Track));
        assert_eq!(merge(&mut info, r#"{"type":"data","diff":true,"payload":{"artist":null}}"#), Some(Change::Track));
        assert!(!info.contains_key("artist"));
        assert_eq!(merge(&mut info, r#"{"type":"data","diff":false,"payload":{}}"#), Some(Change::Track));
        assert!(info.is_empty());
        assert_eq!(merge(&mut info, "not json"), None);
    }

    #[test]
    fn the_adapter_payload_becomes_a_published_timeline() {
        let info = json!({ "elapsedTime": 10.0, "playbackRate": 1.0, "duration": 200.0, "timestamp": "2026-11-13T17:52:33Z" });
        let timeline = published(info.as_object().unwrap(), 0);
        assert_eq!(timeline.position_ms, 10_000);
        assert_eq!(timeline.updated_ms, Some(1_794_592_353_000));
        assert_eq!(timeline.duration_ms, 200_000);
        let bare = json!({ "elapsedTime": 3.5 });
        let timeline = published(bare.as_object().unwrap(), 42);
        assert_eq!((timeline.position_ms, timeline.updated_ms, timeline.duration_ms), (3_500, Some(42), 0));
        let micros = json!({ "elapsedTimeMicros": 1_155_193, "durationMicros": 223_640_000, "timestampEpochMicros": 1_796_898_126_934_738_i64, "playbackRate": 0 });
        let timeline = published(micros.as_object().unwrap(), 0);
        assert_eq!((timeline.position_ms, timeline.updated_ms, timeline.duration_ms), (1_155, Some(1_796_898_126_934), 223_640));
    }

    #[test]
    fn a_diff_that_only_changes_the_speed_does_not_move_the_old_time() {
        let mut info = serde_json::Map::new();
        let mut clock = TimelineClock::default();
        let start = 1_794_592_353_000_i64;
        let full = r#"{"type":"data","diff":false,"payload":{"title":"A","playing":true,"playbackRate":1,"elapsedTime":10,"duration":600,"timestamp":"2026-11-13T17:52:33Z"}}"#;
        merge(&mut info, full);
        assert_eq!(clock.sample("app", "a", published(&info, start), true, start + 20_000), 30_000);
        merge(&mut info, r#"{"type":"data","diff":true,"payload":{"playbackRate":2}}"#);
        assert_eq!(clock.sample("app", "a", published(&info, start + 21_000), true, start + 21_000), 31_000);
        assert_eq!(clock.sample("app", "a", published(&info, start + 21_000), true, start + 22_000), 33_000);
    }

    #[test]
    fn without_a_timestamp_a_speed_change_keeps_the_time_the_position_arrived() {
        let mut snapshot = Snapshot::default();
        let mut clock = TimelineClock::default();
        let start = 1_794_592_353_000_i64;
        let full = r#"{"type":"data","diff":false,"payload":{"title":"A","playing":true,"playbackRate":1,"elapsedTime":10,"duration":600}}"#;
        receive(&mut snapshot, full, start);
        let mut sample = |snapshot: &Snapshot, at: i64| clock.sample("app", "a", published(&snapshot.info, snapshot.received_ms), true, at);
        assert_eq!(sample(&snapshot, start + 20_000), 30_000);
        receive(&mut snapshot, r#"{"type":"data","diff":true,"payload":{"playbackRate":2}}"#, start + 21_000);
        assert_eq!(sample(&snapshot, start + 21_000), 31_000);
        assert_eq!(sample(&snapshot, start + 22_000), 33_000);
        receive(&mut snapshot, r#"{"type":"data","diff":true,"payload":{"elapsedTime":100}}"#, start + 23_000);
        assert_eq!(sample(&snapshot, start + 24_000), 102_000);
    }

    #[test]
    fn a_seek_in_the_player_is_reported_and_normal_playback_is_not() {
        let start = 1_794_592_353_000_i64;
        let mut snapshot = Snapshot::default();
        let mut at = |line: String, after_ms: i64| receive(&mut snapshot, &line, start + after_ms);
        let diff = |payload: String| format!(r#"{{"type":"data","diff":true,"payload":{payload}}}"#);
        let position = |seconds: f64, after_ms: i64| diff(format!(r#"{{"elapsedTime":{seconds},"timestampEpochMicros":{}}}"#, (start + after_ms) * 1000));
        let full = format!(r#"{{"type":"data","diff":false,"payload":{{"title":"A","playing":true,"playbackRate":1,"elapsedTime":10,"duration":600,"timestampEpochMicros":{}}}}}"#, start * 1000);
        at(full, 0);
        assert_eq!(at(position(15.0, 5_000), 5_000), Some(Change::Other));
        assert_eq!(at(position(20.9, 10_000), 10_200), Some(Change::Other));
        assert_ne!(at(position(90.0, 11_000), 11_000), Some(Change::Other));
        assert_ne!(at(position(5.0, 12_000), 12_000), Some(Change::Other));
        assert_ne!(at(position(0.0, 40_000), 40_000), Some(Change::Other));
        at(diff(r#"{"playing":false}"#.to_string()), 41_000);
        assert_eq!(at(position(1.0, 42_000), 42_000), Some(Change::Other));
        assert_ne!(at(position(300.0, 43_000), 43_000), Some(Change::Other));
        assert_eq!(at(diff(r#"{"prohibitsSkip":true}"#.to_string()), 90_000), Some(Change::Other));
    }

    #[test]
    fn a_seek_without_a_timestamp_is_measured_from_when_the_position_arrived() {
        let mut snapshot = Snapshot::default();
        let full = r#"{"type":"data","diff":false,"payload":{"title":"A","playing":true,"playbackRate":2,"elapsedTime":10,"duration":600}}"#;
        receive(&mut snapshot, full, 1_000);
        let diff = |seconds: u32| format!(r#"{{"type":"data","diff":true,"payload":{{"elapsedTime":{seconds}}}}}"#);
        assert_eq!(receive(&mut snapshot, &diff(20), 6_000), Some(Change::Other));
        assert_ne!(receive(&mut snapshot, &diff(5), 16_000), Some(Change::Other));
        assert_ne!(receive(&mut snapshot, &diff(200), 17_000), Some(Change::Other));
    }
}
