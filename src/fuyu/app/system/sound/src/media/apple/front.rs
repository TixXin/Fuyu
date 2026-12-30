use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_system_sound::media_session::{Can, MAX_ARTWORK, Playback, Repeat, Track};
use serde_json::{Map, Value};

use super::super::{Playing, Reported, Signal, Song};

const LONGEST_ARTWORK: usize = (MAX_ARTWORK as usize).div_ceil(3) * 4;
const ARTWORK: &str = "artworkData";
const WHO: [&str; 3] = [
    "bundleIdentifier",
    "parentApplicationBundleIdentifier",
    "processIdentifier",
];
const SONG: [&str; 4] = ["title", "artist", "album", ARTWORK];
const PLACE: [&str; 2] = ["elapsedTime", "elapsedTimeMicros"];

#[derive(Debug, Clone, Default)]
pub(super) struct Front {
    info: Map<String, Value>,
    received_ms: i64,
    pub(super) key: u64,
}

impl Front {
    pub(super) fn once(answer: &str) -> Self {
        let info = match serde_json::from_str(answer.trim()) {
            Ok(Value::Object(info)) => info,
            _ => Map::new(),
        };
        Self {
            info,
            ..Self::default()
        }
    }

    pub(super) fn hear(
        &mut self,
        line: &str,
        now: i64,
        next_key: impl FnOnce() -> u64,
    ) -> Option<Signal> {
        let Value::Object(mut message) = serde_json::from_str(line).ok()? else {
            return None;
        };
        if message.get("type").and_then(Value::as_str) != Some("data") {
            return None;
        }
        let partial = message.get("diff").and_then(Value::as_bool) == Some(true);
        let Some(Value::Object(payload)) = message.remove("payload") else {
            return None;
        };
        let was_there = self.is_there();
        let changed = self.merge(payload, partial);
        let among = |keys: &[&str]| changed.iter().any(|one| keys.contains(&one.as_str()));
        if self.received_ms == 0 || among(&PLACE) || among(&SONG[..3]) {
            self.received_ms = now;
        }
        if self.key == 0 || among(&WHO) || was_there != self.is_there() {
            self.key = next_key();
            Some(Signal::Sessions)
        } else if !self.is_there() {
            None
        } else if among(&SONG) {
            Some(Signal::Song(self.key))
        } else {
            (!changed.is_empty()).then_some(Signal::Playing(self.key))
        }
    }

    fn merge(&mut self, payload: Map<String, Value>, partial: bool) -> Vec<String> {
        let mut changed = Vec::new();
        if !partial {
            self.info.retain(|key, _| {
                let kept = payload.contains_key(key);
                if !kept {
                    changed.push(key.clone());
                }
                kept
            });
        }
        for (key, value) in payload {
            let dropped = value.is_null()
                || (key == ARTWORK
                    && value
                        .as_str()
                        .is_none_or(|data| data.len() > LONGEST_ARTWORK));
            if dropped {
                if self.info.remove(&key).is_some() {
                    changed.push(key);
                }
            } else if self.info.get(&key) != Some(&value) {
                self.info.insert(key.clone(), value);
                changed.push(key);
            }
        }
        changed
    }

    pub(super) fn is_there(&self) -> bool {
        !self.str("title").is_empty() && self.number("processIdentifier") != Some(own_process())
    }

    pub(super) fn is_known(&self) -> bool {
        self.is_there() && !self.app().is_empty()
    }

    pub(super) fn app(&self) -> String {
        let parent = self.text("parentApplicationBundleIdentifier");
        if parent.is_empty() {
            self.text("bundleIdentifier")
        } else {
            parent
        }
    }

    pub(super) fn bundle_id(&self) -> String {
        self.text("bundleIdentifier")
    }

    pub(super) fn pid(&self) -> Option<i32> {
        self.number("processIdentifier")
            .filter(|pid| *pid > 0.0 && *pid <= f64::from(i32::MAX))
            .map(|pid| pid as i32)
    }

    pub(super) fn reports_playing(&self) -> bool {
        self.flag("playing") && self.number("playbackRate") != Some(0.0)
    }

    pub(super) fn song(&self) -> Song {
        Song {
            track: Track::new()
                .with_title(self.text("title"))
                .with_artist(self.text("artist"))
                .with_album(self.text("album"))
                .with_id(None),
            artwork: !self.str(ARTWORK).is_empty(),
        }
    }

    pub(super) fn picture(&self) -> Option<Vec<u8>> {
        let data = self.info.get(ARTWORK)?.as_str()?;
        STANDARD
            .decode(data.trim())
            .or_else(|_| STANDARD.decode(data.split_whitespace().collect::<String>()))
            .ok()
    }

    pub(super) fn playing(&self, force_playing: bool) -> Playing {
        let rate = self.number("playbackRate");
        let moves = force_playing || self.reports_playing();
        let duration_ms = self.ms("duration");
        let position_ms = self.ms("elapsedTime");
        let shuffle = self.number("shuffleMode");
        let repeat = self.number("repeatMode");
        let known = !self.app().is_empty();
        Playing {
            playback: if moves {
                Playback::Playing
            } else {
                Playback::Paused
            },
            can: Can::new()
                .with_play_pause(known)
                .with_next(known && !self.flag("prohibitsSkip"))
                .with_previous(known)
                .with_seek(known && duration_ms > 0)
                .with_shuffle(known && shuffle.is_some())
                .with_repeat(known && repeat.is_some()),
            shuffle: shuffle.map(|mode| mode > 1.0),
            repeat: repeat.and_then(|mode| match mode as i64 {
                1 => Some(Repeat::Off),
                2 => Some(Repeat::One),
                3 => Some(Repeat::All),
                _ => None,
            }),
            rate: match rate {
                Some(rate) if rate > 0.0 => rate,
                _ => 1.0,
            },
            timeline: (duration_ms > 0 || position_ms > 0).then(|| Reported {
                position_ms,
                duration_ms,
                at_ms: Some(
                    self.number("timestampEpochMicros")
                        .filter(|micros| *micros > 0.0)
                        .map_or(self.received_ms, |micros| (micros / 1000.0) as i64),
                ),
            }),
        }
    }

    fn str(&self, key: &str) -> &str {
        let text = self.info.get(key).and_then(Value::as_str);
        text.unwrap_or_default().trim()
    }

    fn text(&self, key: &str) -> String {
        self.str(key).to_owned()
    }

    fn flag(&self, key: &str) -> bool {
        self.info.get(key).and_then(Value::as_bool) == Some(true)
    }

    fn number(&self, key: &str) -> Option<f64> {
        self.info.get(key).and_then(Value::as_f64)
    }

    fn ms(&self, key: &str) -> u64 {
        self.number(&format!("{key}Micros"))
            .map(|micros| micros / 1000.0)
            .or_else(|| self.number(key).map(|seconds| seconds * 1000.0))
            .map_or(0, |ms| ms.max(0.0) as u64)
    }
}

fn own_process() -> f64 {
    f64::from(std::process::id())
}
