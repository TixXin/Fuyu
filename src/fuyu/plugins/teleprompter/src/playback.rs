use fuyu_plugin::view::Playhead;

use crate::model::{ScriptTimeline, clamp_progress};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Playback {
    pub playing: bool,
    pub position_ms: u64,
    pub started_at_ms: u64,
    pub countdown_until_ms: Option<u64>,
    pub ended: bool,
    pub hover_paused: bool,
    pub has_started: bool,
}

impl Playback {
    pub fn is_counting_down(&self) -> bool {
        self.playing && self.countdown_until_ms.is_some()
    }

    pub fn is_walking(&self, total_ms: u64) -> bool {
        self.playing && self.countdown_until_ms.is_none() && !self.hover_paused && total_ms > 0
    }

    pub fn current_position_ms(&self, now_ms: u64, total_ms: u64, looping: bool) -> u64 {
        if total_ms == 0 {
            return 0;
        }
        if !self.is_walking(total_ms) {
            return self.position_ms.min(total_ms);
        }
        let elapsed = now_ms.saturating_sub(self.started_at_ms);
        let pos = self.position_ms.saturating_add(elapsed);
        if pos >= total_ms {
            if looping { pos % total_ms } else { total_ms }
        } else {
            pos
        }
    }

    pub fn progress(&self, now_ms: u64, total_ms: u64, looping: bool) -> f64 {
        if total_ms == 0 {
            return 0.0;
        }
        clamp_progress(self.current_position_ms(now_ms, total_ms, looping) as f64 / total_ms as f64)
    }

    pub fn playhead(&self, now_ms: u64, total_ms: u64, looping: bool) -> Playhead {
        let pos = self.current_position_ms(now_ms, total_ms, looping);
        if self.is_walking(total_ms) && (looping || pos < total_ms) {
            Playhead::Walking { millis: pos, at: now_ms, rate: 1.0 }
        } else {
            Playhead::At(pos)
        }
    }

    pub fn remaining_ms(&self, now_ms: u64, total_ms: u64, looping: bool) -> u64 {
        if total_ms == 0 {
            return 0;
        }
        let pos = self.current_position_ms(now_ms, total_ms, looping);
        total_ms.saturating_sub(pos)
    }

    pub fn start(&mut self, now_ms: u64, total_ms: u64, countdown_sec: u8, looping: bool) -> StartResult {
        let cur_progress = self.progress(now_ms, total_ms, looping);
        if self.ended || cur_progress >= 0.999 {
            self.position_ms = 0;
            self.ended = false;
        }
        self.playing = true;
        self.hover_paused = false;
        self.has_started = true;
        if countdown_sec > 0 {
            let delay = u64::from(countdown_sec) * 1_000;
            self.countdown_until_ms = Some(now_ms.saturating_add(delay));
            StartResult::Countdown(delay)
        } else {
            self.countdown_until_ms = None;
            self.started_at_ms = now_ms;
            if total_ms == 0 {
                StartResult::Static
            } else {
                StartResult::Walking(total_ms.saturating_sub(self.position_ms).max(1))
            }
        }
    }

    pub fn finish_countdown(&mut self, now_ms: u64, total_ms: u64) -> Option<u64> {
        if !self.playing || self.countdown_until_ms.is_none() {
            return None;
        }
        self.countdown_until_ms = None;
        self.started_at_ms = now_ms;
        if total_ms == 0 {
            None
        } else {
            Some(total_ms.saturating_sub(self.position_ms).max(1))
        }
    }

    pub fn pause(&mut self, now_ms: u64, total_ms: u64, looping: bool) {
        if self.is_walking(total_ms) {
            self.position_ms = self.current_position_ms(now_ms, total_ms, looping);
        }
        self.playing = false;
        self.countdown_until_ms = None;
        self.hover_paused = false;
    }

    pub fn reset(&mut self) {
        self.playing = false;
        self.position_ms = 0;
        self.started_at_ms = 0;
        self.countdown_until_ms = None;
        self.ended = false;
        self.hover_paused = false;
    }

    pub fn reach_end(&mut self, now_ms: u64, total_ms: u64, looping: bool) -> Option<u64> {
        if !self.playing || self.countdown_until_ms.is_some() {
            return None;
        }
        if looping && total_ms > 0 {
            self.position_ms = 0;
            self.started_at_ms = now_ms;
            self.ended = false;
            Some(total_ms)
        } else {
            self.playing = false;
            self.position_ms = total_ms;
            self.ended = total_ms > 0;
            None
        }
    }

    pub fn seek(&mut self, target_ms: u64, now_ms: u64, total_ms: u64, looping: bool) -> Option<u64> {
        let clamped = target_ms.min(total_ms);
        self.position_ms = clamped;
        self.has_started = true;
        if self.is_walking(total_ms) {
            self.started_at_ms = now_ms;
            self.ended = false;
            if clamped >= total_ms {
                return self.reach_end(now_ms, total_ms, looping);
            }
            return Some(total_ms.saturating_sub(clamped).max(1));
        }
        self.ended = !self.playing && total_ms > 0 && clamped >= total_ms;
        None
    }

    pub fn rescale(&mut self, prev_progress: f64, now_ms: u64, new_total_ms: u64, looping: bool) -> Option<u64> {
        let next_pos = if new_total_ms == 0 {
            0
        } else {
            (clamp_progress(prev_progress) * new_total_ms as f64).round() as u64
        };
        self.position_ms = next_pos.min(new_total_ms);
        if self.is_walking(new_total_ms) {
            self.started_at_ms = now_ms;
            if self.position_ms >= new_total_ms {
                return self.reach_end(now_ms, new_total_ms, looping);
            }
            return Some(new_total_ms.saturating_sub(self.position_ms).max(1));
        }
        None
    }

    pub fn nudge_target(&self, timeline: &ScriptTimeline, now_ms: u64, looping: bool, delta: i8) -> u64 {
        if timeline.lines.is_empty() || timeline.total_ms == 0 {
            return 0;
        }
        let pos = self.current_position_ms(now_ms, timeline.total_ms, looping);
        let idx = timeline
            .lines
            .iter()
            .rposition(|line| line.from_ms <= pos)
            .unwrap_or(0);
        let next_idx = if delta >= 0 {
            (idx + 1).min(timeline.lines.len() - 1)
        } else {
            idx.saturating_sub(1)
        };
        timeline.lines[next_idx].from_ms
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartResult {
    Countdown(u64),
    Walking(u64),
    Static,
}
