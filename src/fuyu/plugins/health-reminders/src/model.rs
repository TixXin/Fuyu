use serde::{Deserialize, Serialize};

use crate::settings::{AwayBehavior, Config};

pub const DAY_MS: u64 = 86_400_000;
pub const MIN_MS: u64 = 60_000;
pub const MAX_BREAKS: usize = 8;
pub const MAX_BREAK_NAME: usize = 40;
pub const MIN_BREAK_MINUTES: u32 = 1;
pub const MAX_BREAK_MINUTES: u32 = 480;
pub const BREAK_SNOOZE_MINUTES: u32 = 5;
pub const BREAK_SNOOZE_MS: u64 = (BREAK_SNOOZE_MINUTES as u64) * MIN_MS;
pub const MAX_CUPS: u32 = 99;

pub const TIMER_MIDNIGHT: &str = "midnight";
pub const TIMER_SEDENTARY: &str = "sedentary";
pub const TIMER_WATER: &str = "water";
pub const TIMER_EYE: &str = "eye";
pub const TIMER_EYE_REST: &str = "eye-rest";
pub const BREAK_PREFIX: &str = "break:";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CoreKind {
    Sedentary,
    Water,
    Eye,
}

impl CoreKind {
    pub const fn timer_id(self) -> &'static str {
        match self {
            Self::Sedentary => TIMER_SEDENTARY,
            Self::Water => TIMER_WATER,
            Self::Eye => TIMER_EYE,
        }
    }

    pub const fn icon(self) -> &'static str {
        match self {
            Self::Sedentary => "person-standing",
            Self::Water => "glass-water",
            Self::Eye => "eye",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BreakIcon {
    Stand,
    Eye,
    Water,
    Stretch,
    Coffee,
    #[default]
    Bell,
}

impl BreakIcon {
    pub const ALL: [Self; 6] = [
        Self::Stand,
        Self::Eye,
        Self::Water,
        Self::Stretch,
        Self::Coffee,
        Self::Bell,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Stand => "stand",
            Self::Eye => "eye",
            Self::Water => "water",
            Self::Stretch => "stretch",
            Self::Coffee => "coffee",
            Self::Bell => "bell",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "stand" => Some(Self::Stand),
            "eye" => Some(Self::Eye),
            "water" => Some(Self::Water),
            "stretch" => Some(Self::Stretch),
            "coffee" => Some(Self::Coffee),
            "bell" => Some(Self::Bell),
            _ => None,
        }
    }

    pub const fn lucide(self) -> &'static str {
        match self {
            Self::Stand => "person-standing",
            Self::Eye => "eye",
            Self::Water => "glass-water",
            Self::Stretch => "activity",
            Self::Coffee => "coffee",
            Self::Bell => "bell",
        }
    }

    pub const fn label_key(self) -> &'static str {
        match self {
            Self::Stand => "breaks.iconStand",
            Self::Eye => "breaks.iconEye",
            Self::Water => "breaks.iconWater",
            Self::Stretch => "breaks.iconStretch",
            Self::Coffee => "breaks.iconCoffee",
            Self::Bell => "breaks.iconBell",
        }
    }

    pub const fn default_name_key(self) -> &'static str {
        match self {
            Self::Stand => "breaks.defaultStand",
            Self::Eye => "breaks.defaultEye",
            Self::Water => "breaks.defaultWater",
            Self::Stretch => "breaks.defaultStretch",
            Self::Coffee => "breaks.defaultCoffee",
            Self::Bell => "breaks.defaultBell",
        }
    }

    pub const fn prompt_key(self) -> &'static str {
        match self {
            Self::Stand => "breaks.promptStand",
            Self::Eye => "breaks.promptEye",
            Self::Water => "breaks.promptWater",
            Self::Stretch => "breaks.promptStretch",
            Self::Coffee => "breaks.promptCoffee",
            Self::Bell => "breaks.promptBell",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tracker {
    pub elapsed_ms: u64,
    pub running_since: Option<u64>,
    pub due_at: Option<u64>,
    pub snoozed_until: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckOutcome {
    Nothing,
    BecameDue,
    OverdueBy(u64),
}

impl Tracker {
    pub fn reset(&mut self) {
        self.elapsed_ms = 0;
        self.running_since = None;
        self.due_at = None;
        self.snoozed_until = None;
    }

    pub fn is_due(&self) -> bool {
        self.due_at.is_some()
    }

    pub fn is_snoozed(&self) -> bool {
        self.snoozed_until.is_some()
    }

    pub fn live_elapsed(&self, now: u64, interval_ms: u64) -> u64 {
        if self.due_at.is_some() || self.snoozed_until.is_some() {
            return interval_ms;
        }
        let extra = self.running_since.map_or(0, |since| now.saturating_sub(since));
        self.elapsed_ms.saturating_add(extra).min(interval_ms)
    }

    pub fn remaining(&self, now: u64, interval_ms: u64) -> u64 {
        if self.due_at.is_some() {
            return 0;
        }
        if let Some(until) = self.snoozed_until {
            return until.saturating_sub(now);
        }
        interval_ms.saturating_sub(self.live_elapsed(now, interval_ms))
    }

    pub fn deadline(&self, interval_ms: u64) -> Option<u64> {
        if self.due_at.is_some() {
            return None;
        }
        if let Some(until) = self.snoozed_until {
            return Some(until);
        }
        let since = self.running_since?;
        Some(since.saturating_add(interval_ms.saturating_sub(self.elapsed_ms)))
    }

    pub fn span(&self, interval_ms: u64, snooze_ms: u64) -> Option<(u64, u64)> {
        if self.due_at.is_some() {
            return None;
        }
        if let Some(until) = self.snoozed_until {
            return Some((until.saturating_sub(snooze_ms), until));
        }
        let since = self.running_since?;
        let from = since.saturating_sub(self.elapsed_ms);
        Some((from, from.saturating_add(interval_ms)))
    }

    pub fn pause(&mut self, now: u64, interval_ms: u64) {
        if let Some(since) = self.running_since.take() {
            let extra = now.saturating_sub(since);
            self.elapsed_ms = self.elapsed_ms.saturating_add(extra).min(interval_ms);
        }
    }

    pub fn resume(&mut self, now: u64) {
        if self.due_at.is_none() && self.snoozed_until.is_none() && self.running_since.is_none() {
            self.running_since = Some(now);
        }
    }

    pub fn mark_due(&mut self, now: u64, interval_ms: u64) {
        self.elapsed_ms = interval_ms;
        self.running_since = None;
        self.due_at = Some(now);
        self.snoozed_until = None;
    }

    pub fn snooze(&mut self, now: u64, interval_ms: u64, snooze_ms: u64) {
        self.elapsed_ms = interval_ms;
        self.running_since = None;
        self.due_at = None;
        self.snoozed_until = Some(now.saturating_add(snooze_ms));
    }

    pub fn clamp_clock_back(&mut self, now: u64) {
        if let Some(since) = self.running_since
            && now < since
        {
            self.running_since = Some(now);
        }
    }

    pub fn reconcile(&mut self, now: u64, interval_ms: u64) -> CheckOutcome {
        if self.due_at.is_some() {
            return CheckOutcome::Nothing;
        }
        if let Some(until) = self.snoozed_until {
            if now >= until {
                let overdue = now.saturating_sub(until);
                return if overdue == 0 {
                    CheckOutcome::BecameDue
                } else {
                    CheckOutcome::OverdueBy(overdue)
                };
            }
            return CheckOutcome::Nothing;
        }
        self.clamp_clock_back(now);
        if let Some(since) = self.running_since {
            let total = self.elapsed_ms.saturating_add(now.saturating_sub(since));
            if total >= interval_ms {
                let overdue = total.saturating_sub(interval_ms);
                return if overdue == 0 {
                    CheckOutcome::BecameDue
                } else {
                    CheckOutcome::OverdueBy(overdue)
                };
            }
        }
        CheckOutcome::Nothing
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BreakItem {
    pub id: String,
    pub name: String,
    pub icon: BreakIcon,
    pub minutes: u32,
    pub enabled: bool,
    pub slot: Tracker,
}

impl Default for BreakItem {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            icon: BreakIcon::Bell,
            minutes: 30,
            enabled: true,
            slot: Tracker::default(),
        }
    }
}

impl BreakItem {
    pub fn timer_id(&self) -> String {
        format!("{BREAK_PREFIX}{}", self.id)
    }

    pub fn interval_ms(&self) -> u64 {
        u64::from(self.minutes.clamp(MIN_BREAK_MINUTES, MAX_BREAK_MINUTES)) * MIN_MS
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Core(CoreKind),
    Break(String),
}

impl Target {
    pub fn timer_id(&self) -> String {
        match self {
            Self::Core(kind) => kind.timer_id().to_owned(),
            Self::Break(id) => format!("{BREAK_PREFIX}{id}"),
        }
    }

    pub fn parse_timer_id(id: &str) -> Option<Self> {
        match id {
            TIMER_SEDENTARY => Some(Self::Core(CoreKind::Sedentary)),
            TIMER_WATER => Some(Self::Core(CoreKind::Water)),
            TIMER_EYE => Some(Self::Core(CoreKind::Eye)),
            _ => id.strip_prefix(BREAK_PREFIX).filter(|s| !s.is_empty()).map(|s| Self::Break(s.to_owned())),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseReason {
    Manual,
    Locked,
    Sleeping,
}

pub fn local_ms(now_ms: u64, utc_offset_minutes: i32) -> u64 {
    now_ms.saturating_add_signed(i64::from(utc_offset_minutes) * 60_000)
}

pub fn local_day(now_ms: u64, utc_offset_minutes: i32) -> u64 {
    local_ms(now_ms, utc_offset_minutes) / DAY_MS
}

pub fn next_midnight_ms(now_ms: u64, utc_offset_minutes: i32) -> u64 {
    let local = local_ms(now_ms, utc_offset_minutes);
    let left = DAY_MS - (local % DAY_MS);
    now_ms.saturating_add(left.max(1_000))
}

pub fn date_key_from_day(days_since_epoch: u64) -> String {
    let z = days_since_epoch as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}")
}

pub fn parse_date_to_day(text: &str) -> Option<u64> {
    let mut parts = text.trim().split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m_adj = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * m_adj + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days).ok()
}

pub fn clean_break_name(raw: &str) -> String {
    raw.trim().chars().take(MAX_BREAK_NAME).collect()
}

pub fn parse_break_minutes(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let value: u32 = trimmed.parse().ok()?;
    (MIN_BREAK_MINUTES..=MAX_BREAK_MINUTES).contains(&value).then_some(value)
}

pub fn is_water_goal_met(cups: u32, cfg: &Config) -> bool {
    cfg.water_goal_cups > 0 && cups >= cfg.water_goal_cups
}

pub fn is_water_active(cups: u32, cfg: &Config) -> bool {
    cfg.water_enabled && !(cfg.water_quiet_after_goal && is_water_goal_met(cups, cfg))
}

pub fn should_reset_on_away(cfg: &Config) -> bool {
    cfg.away_behavior == AwayBehavior::Reset
}
