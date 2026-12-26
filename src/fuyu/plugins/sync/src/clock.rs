use std::{fmt, str::FromStr};

use serde_json::{Value, json};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

const MS_WIDTH: usize = 15;
const COUNTER_WIDTH: usize = 6;
const MAX_COUNTER: u32 = 999_999;
pub const MAX_FORWARD_DRIFT_MS: u64 = 24 * 60 * 60 * 1000;
pub const TOMBSTONE_KEEP_MS: u64 = 90 * 24 * 60 * 60 * 1000;

pub fn is_valid_device_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte.is_ascii_lowercase())
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Hlc {
    pub ms: u64,
    pub counter: u32,
    pub device: String,
}

impl Hlc {
    pub fn from_millis(ms: u64, device: &str) -> Self {
        Self {
            ms,
            counter: 0,
            device: device.to_owned(),
        }
    }

    pub fn just_after(&self, device: &str) -> Self {
        let (ms, counter) = if self.counter >= MAX_COUNTER {
            (self.ms.saturating_add(1), 0)
        } else {
            (self.ms, self.counter + 1)
        };
        Self {
            ms,
            counter,
            device: device.to_owned(),
        }
    }
}

impl fmt::Display for Hlc {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:0MS_WIDTH$}-{:0COUNTER_WIDTH$}-{}",
            self.ms, self.counter, self.device
        )
    }
}

impl FromStr for Hlc {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let bad = || format!("\"{text}\" is not a sync timestamp.");
        let mut parts = text.splitn(3, '-');
        let (Some(ms), Some(counter), Some(device)) = (parts.next(), parts.next(), parts.next())
        else {
            return Err(bad());
        };
        let digits =
            |part: &str, width: usize| part.len() == width && part.bytes().all(|b| b.is_ascii_digit());
        if !digits(ms, MS_WIDTH) || !digits(counter, COUNTER_WIDTH) || !is_valid_device_id(device) {
            return Err(bad());
        }
        Ok(Self {
            ms: ms.parse().map_err(|_| bad())?,
            counter: counter.parse().map_err(|_| bad())?,
            device: device.to_owned(),
        })
    }
}

impl Serialize for Hlc {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Hlc {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Clock {
    pub last_ms: u64,
    pub counter: u32,
    pub device: String,
}

impl Clock {
    pub fn new(device: &str) -> Self {
        Self {
            last_ms: 0,
            counter: 0,
            device: device.to_owned(),
        }
    }

    pub fn set_device(&mut self, device: &str) {
        if self.device != device {
            self.device = device.to_owned();
        }
    }

    pub fn tick(&mut self, wall_ms: u64) -> Hlc {
        if wall_ms > self.last_ms {
            self.last_ms = wall_ms;
            self.counter = 0;
        } else if self.counter >= MAX_COUNTER {
            self.last_ms = self.last_ms.saturating_add(1);
            self.counter = 0;
        } else {
            self.counter += 1;
        }
        Hlc {
            ms: self.last_ms,
            counter: self.counter,
            device: self.device.clone(),
        }
    }

    pub fn observe(&mut self, seen: &Hlc, wall_ms: u64) {
        if seen.ms > wall_ms.saturating_add(MAX_FORWARD_DRIFT_MS) {
            return;
        }
        if seen.ms > self.last_ms {
            self.last_ms = seen.ms;
            self.counter = seen.counter;
        } else if seen.ms == self.last_ms {
            self.counter = self.counter.max(seen.counter);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tombstone {
    pub id: String,
    pub deleted_at: Hlc,
    pub device_id: String,
}

pub fn tombstones_in(value: Option<&Value>) -> Vec<Tombstone> {
    value
        .and_then(|value| serde_json::from_str(&value.to_string()).ok())
        .unwrap_or_default()
}

pub fn tombstones_value(stones: &[Tombstone]) -> Value {
    let stone = |stone: &Tombstone| {
        json!({"id": stone.id, "deletedAt": stone.deleted_at.to_string(), "deviceId": stone.device_id})
    };
    Value::Array(stones.iter().map(stone).collect())
}

impl Tombstone {
    pub fn new(id: &str, deleted_at: Hlc) -> Self {
        Self {
            id: id.to_owned(),
            device_id: deleted_at.device.clone(),
            deleted_at,
        }
    }
}

pub fn bury(tombstones: &mut Vec<Tombstone>, id: &str, deleted_at: Hlc) {
    tombstones.retain(|tombstone| tombstone.id != id);
    tombstones.push(Tombstone::new(id, deleted_at));
}

pub fn unbury(tombstones: &mut Vec<Tombstone>, id: &str) -> bool {
    let before = tombstones.len();
    tombstones.retain(|tombstone| tombstone.id != id);
    tombstones.len() != before
}

pub fn is_expired(tombstone: &Tombstone, now_ms: u64) -> bool {
    tombstone.deleted_at.ms.saturating_add(TOMBSTONE_KEEP_MS) < now_ms
}

pub fn prune_tombstones(tombstones: &mut Vec<Tombstone>, now_ms: u64) -> bool {
    let before = tombstones.len();
    tombstones.retain(|tombstone| !is_expired(tombstone, now_ms));
    tombstones.len() != before
}
