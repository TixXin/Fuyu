use fuyu_plugin::Env;
use serde::{Deserialize, Serialize};

pub const DEFAULT_SEDENTARY_INTERVAL: u32 = 45;
pub const DEFAULT_IDLE_RESET: u32 = 5;
pub const DEFAULT_SEDENTARY_SNOOZE: u32 = 10;
pub const DEFAULT_WATER_INTERVAL: u32 = 60;
pub const DEFAULT_WATER_GOAL: u32 = 8;
pub const DEFAULT_WATER_CUP_ML: u32 = 250;
pub const DEFAULT_WATER_SNOOZE: u32 = 10;
pub const DEFAULT_EYE_INTERVAL: u32 = 20;
pub const DEFAULT_EYE_REST_SECONDS: u32 = 20;
pub const DEFAULT_EYE_SNOOZE: u32 = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AwayBehavior {
    #[default]
    Reset,
    Pause,
}

impl AwayBehavior {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "pause" => Self::Pause,
            _ => Self::Reset,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BarMetric {
    #[default]
    Next,
    Water,
    Sedentary,
}

impl BarMetric {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "water" => Self::Water,
            "sedentary" => Self::Sedentary,
            _ => Self::Next,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub sedentary_enabled: bool,
    pub sedentary_interval_minutes: u32,
    pub idle_reset_minutes: u32,
    pub sedentary_snooze_minutes: u32,
    pub away_behavior: AwayBehavior,
    pub water_enabled: bool,
    pub water_interval_minutes: u32,
    pub water_goal_cups: u32,
    pub water_cup_ml: u32,
    pub water_snooze_minutes: u32,
    pub water_quiet_after_goal: bool,
    pub eye_enabled: bool,
    pub eye_interval_minutes: u32,
    pub eye_rest_seconds: u32,
    pub eye_snooze_minutes: u32,
    pub pause_on_quiet: bool,
    pub sound: bool,
    pub show_in_bar: bool,
    pub bar_metric: BarMetric,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            sedentary_enabled: true,
            sedentary_interval_minutes: DEFAULT_SEDENTARY_INTERVAL,
            idle_reset_minutes: DEFAULT_IDLE_RESET,
            sedentary_snooze_minutes: DEFAULT_SEDENTARY_SNOOZE,
            away_behavior: AwayBehavior::Reset,
            water_enabled: true,
            water_interval_minutes: DEFAULT_WATER_INTERVAL,
            water_goal_cups: DEFAULT_WATER_GOAL,
            water_cup_ml: DEFAULT_WATER_CUP_ML,
            water_snooze_minutes: DEFAULT_WATER_SNOOZE,
            water_quiet_after_goal: true,
            eye_enabled: true,
            eye_interval_minutes: DEFAULT_EYE_INTERVAL,
            eye_rest_seconds: DEFAULT_EYE_REST_SECONDS,
            eye_snooze_minutes: DEFAULT_EYE_SNOOZE,
            pause_on_quiet: true,
            sound: false,
            show_in_bar: false,
            bar_metric: BarMetric::Next,
        }
    }
}

fn read_number(env: &Env, key: &str, min: u32, max: u32, fallback: u32) -> u32 {
    let raw: Option<f64> = env.setting(key);
    match raw {
        Some(n) if n.is_finite() => (n.round() as i64).clamp(i64::from(min), i64::from(max)) as u32,
        _ => fallback,
    }
}

fn read_bool(env: &Env, key: &str, fallback: bool) -> bool {
    let raw: Option<bool> = env.setting(key);
    raw.unwrap_or(fallback)
}

impl Config {
    pub fn from_env(env: &Env) -> Self {
        let away: String = env.setting("awayBehavior");
        let metric: String = env.setting("barMetric");
        Self {
            sedentary_enabled: read_bool(env, "sedentaryEnabled", true),
            sedentary_interval_minutes: read_number(env, "sedentaryIntervalMinutes", 10, 180, DEFAULT_SEDENTARY_INTERVAL),
            idle_reset_minutes: read_number(env, "idleResetMinutes", 1, 60, DEFAULT_IDLE_RESET),
            sedentary_snooze_minutes: read_number(env, "sedentarySnoozeMinutes", 1, 60, DEFAULT_SEDENTARY_SNOOZE),
            away_behavior: AwayBehavior::parse(&away),
            water_enabled: read_bool(env, "waterEnabled", true),
            water_interval_minutes: read_number(env, "waterIntervalMinutes", 15, 240, DEFAULT_WATER_INTERVAL),
            water_goal_cups: read_number(env, "waterGoalCups", 1, 20, DEFAULT_WATER_GOAL),
            water_cup_ml: read_number(env, "waterCupMl", 100, 600, DEFAULT_WATER_CUP_ML),
            water_snooze_minutes: read_number(env, "waterSnoozeMinutes", 1, 60, DEFAULT_WATER_SNOOZE),
            water_quiet_after_goal: read_bool(env, "waterQuietAfterGoal", true),
            eye_enabled: read_bool(env, "eyeEnabled", true),
            eye_interval_minutes: read_number(env, "eyeIntervalMinutes", 5, 120, DEFAULT_EYE_INTERVAL),
            eye_rest_seconds: read_number(env, "eyeRestSeconds", 10, 300, DEFAULT_EYE_REST_SECONDS),
            eye_snooze_minutes: read_number(env, "eyeSnoozeMinutes", 1, 30, DEFAULT_EYE_SNOOZE),
            pause_on_quiet: read_bool(env, "pauseOnQuiet", true),
            sound: read_bool(env, "sound", false),
            show_in_bar: read_bool(env, "showInBar", false),
            bar_metric: BarMetric::parse(&metric),
        }
    }

    pub fn sedentary_interval_ms(&self) -> u64 {
        u64::from(self.sedentary_interval_minutes) * 60_000
    }

    pub fn idle_reset_ms(&self) -> u64 {
        u64::from(self.idle_reset_minutes) * 60_000
    }

    pub fn sedentary_snooze_ms(&self) -> u64 {
        u64::from(self.sedentary_snooze_minutes) * 60_000
    }

    pub fn water_interval_ms(&self) -> u64 {
        u64::from(self.water_interval_minutes) * 60_000
    }

    pub fn water_snooze_ms(&self) -> u64 {
        u64::from(self.water_snooze_minutes) * 60_000
    }

    pub fn eye_interval_ms(&self) -> u64 {
        u64::from(self.eye_interval_minutes) * 60_000
    }

    pub fn eye_rest_ms(&self) -> u64 {
        u64::from(self.eye_rest_seconds) * 1_000
    }

    pub fn eye_snooze_ms(&self) -> u64 {
        u64::from(self.eye_snooze_minutes) * 60_000
    }
}
