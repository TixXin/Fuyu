use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    #[default]
    Idle,
    Countdown,
    Recording,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub phase: Phase,
    pub countdown: u32,
    pub paused: bool,
    pub elapsed_ms: u64,
    pub since_ms: u64,
    pub microphone_missing: bool,
}

impl State {
    pub fn counting(seconds: u32) -> Self {
        Self { phase: Phase::Countdown, countdown: seconds, ..Self::default() }
    }

    pub fn recording(now_ms: u64, microphone_missing: bool) -> Self {
        Self { phase: Phase::Recording, since_ms: now_ms, microphone_missing, ..Self::default() }
    }

    pub fn paused(&self, paused: bool, now_ms: u64) -> Self {
        if self.phase != Phase::Recording || self.paused == paused {
            return self.clone();
        }
        if paused {
            Self { paused, elapsed_ms: self.elapsed_ms + now_ms.saturating_sub(self.since_ms), ..self.clone() }
        } else {
            Self { paused, since_ms: now_ms, ..self.clone() }
        }
    }
}
