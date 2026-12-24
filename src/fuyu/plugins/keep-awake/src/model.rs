use fuyu_contracts_agents::{Session, Status};
use fuyu_plugin::Env;
use serde::{Deserialize, Serialize};

const MINUTE_MS: u64 = 60_000;
const QUIET_MS: u64 = 120 * MINUTE_MS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Share {
    Agent,
    Manual,
    Phone,
}

impl Share {
    pub const ALL: [Self; 3] = [Self::Agent, Self::Manual, Self::Phone];

    pub fn reason(self) -> &'static str {
        match self {
            Self::Agent => "agent running",
            Self::Manual => "manual timer",
            Self::Phone => "phone connected",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Off,
    Half,
    Hour,
    Two,
    Always,
}

impl Preset {
    pub const ALL: [Self; 5] = [Self::Off, Self::Half, Self::Hour, Self::Two, Self::Always];

    pub fn id(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Half => "half",
            Self::Hour => "hour",
            Self::Two => "two",
            Self::Always => "always",
        }
    }

    pub fn find(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|preset| preset.id() == id)
    }

    pub fn millis(self) -> Option<u64> {
        match self {
            Self::Off | Self::Always => None,
            Self::Half => Some(30 * MINUTE_MS),
            Self::Hour => Some(60 * MINUTE_MS),
            Self::Two => Some(120 * MINUTE_MS),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Manual {
    pub until_ms: Option<u64>,
    pub since_ms: u64,
}

impl Manual {
    pub fn over(self, now_ms: u64) -> bool {
        self.until_ms.is_some_and(|until| until <= now_ms)
    }
}

pub fn busy(sessions: &[Session], now_ms: u64) -> bool {
    sessions.iter().any(|session| {
        let at_work = matches!(session.status, Status::Working | Status::Waiting);
        let left = session.ended || session.stale || now_ms.saturating_sub(session.updated_ms) >= QUIET_MS;
        at_work && !left
    })
}

pub fn minutes_left(until_ms: u64, now_ms: u64) -> u64 {
    until_ms.saturating_sub(now_ms).div_ceil(MINUTE_MS)
}

pub fn picked(manual: Option<Manual>, now_ms: u64) -> Preset {
    match manual {
        None => Preset::Off,
        Some(manual) if manual.over(now_ms) => Preset::Off,
        Some(Manual { until_ms: None, .. }) => Preset::Always,
        Some(Manual { until_ms: Some(until), .. }) => match minutes_left(until, now_ms) {
            ..=30 => Preset::Half,
            31..=60 => Preset::Hour,
            _ => Preset::Two,
        },
    }
}

pub fn left(env: &Env, until_ms: u64) -> String {
    let minutes = minutes_left(until_ms, env.now_ms());
    let (hours, rest) = (minutes / 60, minutes % 60);
    match (hours, rest) {
        (0, ..=1) => env.t("left.soon").to_owned(),
        (0, _) => env.tf("left.minutes", &[("minutes", &minutes)]),
        (_, 0) => env.tf("left.hours", &[("hours", &hours)]),
        _ => env.tf("left.both", &[("hours", &hours), ("minutes", &rest)]),
    }
}
