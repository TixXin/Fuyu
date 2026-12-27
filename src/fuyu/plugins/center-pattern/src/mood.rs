use fuyu_contracts_agents::{Session, Status};

pub const DONE_HOLD_MS: u64 = 3_000;
const DAY_MS: i128 = 86_400_000;
const HOUR_MS: i128 = 3_600_000;
const MINUTE_MS: i128 = 60_000;

pub const PRIORITY_AGENT_WAITING: u32 = 100;
pub const PRIORITY_AGENT_RUNNING: u32 = 90;
pub const PRIORITY_AGENT_COMPACTING: u32 = 85;
pub const PRIORITY_AGENT_FAILED: u32 = 82;
pub const PRIORITY_AGENT_STALE: u32 = 78;
pub const PRIORITY_AGENT_DONE: u32 = 75;
pub const PRIORITY_FOCUS: u32 = 60;
pub const PRIORITY_MUSIC: u32 = 45;
pub const PRIORITY_PLUGIN_MAX: u32 = 40;
pub const PRIORITY_PLUGIN_DEFAULT: u32 = 30;
pub const PRIORITY_SLEEP: u32 = 10;
pub const PRIORITY_IDLE: u32 = 0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ExtendedMood {
    #[default]
    Idle,
    Running,
    Waiting,
    Failed,
    Done,
    Sleep,
    Stale,
    Compacting,
    Playing,
    Focus,
}

impl ExtendedMood {
    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "running" => Self::Running,
            "waiting" => Self::Waiting,
            "failed" => Self::Failed,
            "done" => Self::Done,
            "sleep" => Self::Sleep,
            "stale" => Self::Stale,
            "compacting" => Self::Compacting,
            "playing" => Self::Playing,
            "focus" => Self::Focus,
            _ => Self::Idle,
        }
    }

    pub const fn to_center(self) -> CenterMood {
        match self {
            Self::Idle => CenterMood::Idle,
            Self::Running | Self::Playing | Self::Focus => CenterMood::Running,
            Self::Waiting => CenterMood::Waiting,
            Self::Failed => CenterMood::Failed,
            Self::Done => CenterMood::Done,
            Self::Sleep => CenterMood::Sleep,
            Self::Stale => CenterMood::Stale,
            Self::Compacting => CenterMood::Compacting,
        }
    }

    pub const fn text_key(self) -> &'static str {
        match self {
            Self::Idle => "mood.idle",
            Self::Running => "mood.running",
            Self::Waiting => "mood.waiting",
            Self::Failed => "mood.failed",
            Self::Done => "mood.done",
            Self::Sleep => "mood.sleep",
            Self::Stale => "mood.stale",
            Self::Compacting => "mood.compacting",
            Self::Playing => "mood.playing",
            Self::Focus => "mood.focus",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CenterMood {
    #[default]
    Idle,
    Running,
    Waiting,
    Failed,
    Done,
    Sleep,
    Stale,
    Compacting,
}

impl CenterMood {
    pub const fn to_pet(self) -> PetMood {
        match self {
            Self::Idle | Self::Sleep => PetMood::Idle,
            Self::Running | Self::Compacting => PetMood::Running,
            Self::Waiting => PetMood::Waiting,
            Self::Failed | Self::Stale => PetMood::Failed,
            Self::Done => PetMood::Done,
        }
    }

    pub const fn text_key(self) -> &'static str {
        match self {
            Self::Idle => "mood.idle",
            Self::Running => "mood.running",
            Self::Waiting => "mood.waiting",
            Self::Failed => "mood.failed",
            Self::Done => "mood.done",
            Self::Sleep => "mood.sleep",
            Self::Stale => "mood.stale",
            Self::Compacting => "mood.compacting",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PetMood {
    #[default]
    Idle,
    Running,
    Waiting,
    Failed,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalKind {
    Agent,
    Focus,
    Music,
    Plugin,
    System,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentPhase {
    Idle,
    Running,
    Waiting,
    Failed,
    Stale,
    Completed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AgentActivity {
    pub phase: AgentPhase,
    pub updated_at: u64,
    pub compacting: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoodSignal {
    pub id: String,
    pub source: String,
    pub kind: SignalKind,
    pub mood: ExtendedMood,
    pub priority: Option<u32>,
    pub updated_at: u64,
    pub expires_at: Option<u64>,
}

pub fn activities_from_sessions(sessions: &[Session]) -> Vec<AgentActivity> {
    sessions
        .iter()
        .filter(|session| !session.ended)
        .map(|session| {
            let phase = if session.stale {
                AgentPhase::Stale
            } else {
                match session.status {
                    Status::Idle => AgentPhase::Idle,
                    Status::Working => AgentPhase::Running,
                    Status::Waiting => AgentPhase::Waiting,
                    Status::Done => AgentPhase::Completed,
                    Status::Failed => AgentPhase::Failed,
                    _ => AgentPhase::Idle,
                }
            };
            AgentActivity {
                phase,
                updated_at: session.updated_ms,
                compacting: false,
            }
        })
        .collect()
}

fn is_fresh_done(agent: AgentActivity, now_ms: u64) -> bool {
    now_ms >= agent.updated_at && now_ms - agent.updated_at < DONE_HOLD_MS
}

pub fn agent_signal(agents: &[AgentActivity], now_ms: u64) -> Option<MoodSignal> {
    let make = |mood, priority| MoodSignal {
        id: "builtin:agent".to_owned(),
        source: "agent".to_owned(),
        kind: SignalKind::Agent,
        mood,
        priority: Some(priority),
        updated_at: now_ms,
        expires_at: None,
    };
    if agents.iter().any(|agent| agent.phase == AgentPhase::Waiting) {
        return Some(make(ExtendedMood::Waiting, PRIORITY_AGENT_WAITING));
    }
    if agents.iter().any(|agent| agent.phase == AgentPhase::Running && !agent.compacting) {
        return Some(make(ExtendedMood::Running, PRIORITY_AGENT_RUNNING));
    }
    if agents.iter().any(|agent| agent.compacting) {
        return Some(make(ExtendedMood::Compacting, PRIORITY_AGENT_COMPACTING));
    }
    if agents.iter().any(|agent| agent.phase == AgentPhase::Failed) {
        return Some(make(ExtendedMood::Failed, PRIORITY_AGENT_FAILED));
    }
    if agents.iter().any(|agent| agent.phase == AgentPhase::Stale) {
        return Some(make(ExtendedMood::Stale, PRIORITY_AGENT_STALE));
    }
    if agents.iter().any(|agent| agent.phase == AgentPhase::Completed && is_fresh_done(*agent, now_ms)) {
        return Some(make(ExtendedMood::Done, PRIORITY_AGENT_DONE));
    }
    None
}

pub fn done_expires_at(agents: &[AgentActivity], now_ms: u64) -> Option<u64> {
    agents
        .iter()
        .filter(|agent| agent.phase == AgentPhase::Completed && is_fresh_done(**agent, now_ms))
        .map(|agent| agent.updated_at.saturating_add(DONE_HOLD_MS))
        .min()
}

pub const fn doze_hour(hour: u32) -> bool {
    hour >= 23 || hour < 6
}

pub fn local_hour(utc_ms: u64, utc_offset_min: i32) -> u32 {
    let local = i128::from(utc_ms) + i128::from(utc_offset_min) * MINUTE_MS;
    let in_day = local.rem_euclid(DAY_MS);
    (in_day / HOUR_MS) as u32
}

pub fn next_doze_change_utc(utc_ms: u64, utc_offset_min: i32) -> u64 {
    let offset = i128::from(utc_offset_min) * MINUTE_MS;
    let local = i128::from(utc_ms) + offset;
    let in_day = local.rem_euclid(DAY_MS);
    let day_start = local - in_day;
    let hour = (in_day / HOUR_MS) as u32;
    let target_local = if (6..23).contains(&hour) {
        day_start + 23 * HOUR_MS
    } else if hour >= 23 {
        day_start + DAY_MS + 6 * HOUR_MS
    } else {
        day_start + 6 * HOUR_MS
    };
    (target_local - offset).max(0) as u64
}

fn default_priority(kind: SignalKind, mood: ExtendedMood) -> u32 {
    if mood == ExtendedMood::Idle {
        return PRIORITY_IDLE;
    }
    if mood == ExtendedMood::Sleep {
        return PRIORITY_SLEEP;
    }
    match kind {
        SignalKind::Focus => PRIORITY_FOCUS,
        SignalKind::Music => PRIORITY_MUSIC,
        SignalKind::Plugin => PRIORITY_PLUGIN_DEFAULT,
        SignalKind::Agent => match mood {
            ExtendedMood::Waiting => PRIORITY_AGENT_WAITING,
            ExtendedMood::Running => PRIORITY_AGENT_RUNNING,
            ExtendedMood::Compacting => PRIORITY_AGENT_COMPACTING,
            ExtendedMood::Failed => PRIORITY_AGENT_FAILED,
            ExtendedMood::Stale => PRIORITY_AGENT_STALE,
            ExtendedMood::Done => PRIORITY_AGENT_DONE,
            _ => PRIORITY_IDLE,
        },
        SignalKind::System => PRIORITY_IDLE,
    }
}

pub fn effective_priority(signal: &MoodSignal) -> u32 {
    if signal.mood == ExtendedMood::Idle {
        return PRIORITY_IDLE;
    }
    let base = signal.priority.unwrap_or_else(|| default_priority(signal.kind, signal.mood));
    if signal.kind == SignalKind::Plugin {
        base.min(PRIORITY_PLUGIN_MAX)
    } else {
        base
    }
}

pub fn arbitrate(signals: &[MoodSignal], now_ms: u64, utc_offset_min: i32, doze: bool) -> ExtendedMood {
    let mut winner: Option<(ExtendedMood, u32, u64)> = None;
    for signal in signals {
        if signal.expires_at.is_some_and(|exp| exp <= now_ms) {
            continue;
        }
        if signal.mood == ExtendedMood::Idle {
            continue;
        }
        let priority = effective_priority(signal);
        let better = match winner {
            None => true,
            Some((_, best_p, best_at)) => priority > best_p || (priority == best_p && signal.updated_at > best_at),
        };
        if better {
            winner = Some((signal.mood, priority, signal.updated_at));
        }
    }
    if doze && doze_hour(local_hour(now_ms, utc_offset_min)) {
        let sleep_wins = match winner {
            None => true,
            Some((_, best_p, _)) => PRIORITY_SLEEP > best_p,
        };
        if sleep_wins {
            return ExtendedMood::Sleep;
        }
    }
    winner.map_or(ExtendedMood::Idle, |(mood, _, _)| mood)
}

pub fn next_expiry(signals: &[MoodSignal], now_ms: u64) -> Option<u64> {
    signals
        .iter()
        .filter_map(|signal| signal.expires_at.filter(|exp| *exp > now_ms))
        .min()
}

pub fn next_change_ms(
    agents: &[AgentActivity],
    signals: &[MoodSignal],
    now_ms: u64,
    utc_offset_min: i32,
    doze: bool,
) -> Option<u64> {
    let done = done_expires_at(agents, now_ms);
    let signal_exp = next_expiry(signals, now_ms);
    let doze_at = doze.then(|| next_doze_change_utc(now_ms, utc_offset_min));
    [done, signal_exp, doze_at].into_iter().flatten().min()
}
