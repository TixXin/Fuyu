use fuyu_system_sound::media_session::Timeline;

use super::Reported;

pub(super) const JUMP_MS: f64 = 1_200.0;

fn usable(rate: f64) -> f64 {
    if rate.is_finite() && rate > 0.0 {
        rate
    } else {
        1.0
    }
}

pub(super) fn position(timeline: &Timeline, playing: bool, now: i64) -> f64 {
    let since = if playing {
        now.saturating_sub(timeline.at_ms).max(0) as f64
    } else {
        0.0
    };
    let position = timeline.position_ms as f64 + since * timeline.rate;
    if timeline.duration_ms > 0 {
        position.min(timeline.duration_ms as f64)
    } else {
        position
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct Clock {
    reported: Option<Reported>,
    shown: Option<Timeline>,
    playing: bool,
}

impl Clock {
    pub(super) fn hear(
        &mut self,
        reported: Option<Reported>,
        playing: bool,
        rate: f64,
        new_song: bool,
        now: i64,
    ) -> Option<Timeline> {
        self.shown = self.next(reported, playing, usable(rate), new_song, now);
        self.reported = reported;
        self.playing = playing;
        self.shown
    }

    fn next(
        &self,
        reported: Option<Reported>,
        playing: bool,
        rate: f64,
        new_song: bool,
        now: i64,
    ) -> Option<Timeline> {
        let reported = reported?;
        let stuck = self
            .reported
            .is_some_and(|before| before != reported && before.at_ms == reported.at_ms);
        let told = Timeline {
            position_ms: reported.position_ms,
            at_ms: reported
                .at_ms
                .filter(|at| !stuck && *at <= now)
                .unwrap_or(now),
            duration_ms: reported.duration_ms,
            rate,
        };
        let Some(shown) = self.shown else {
            return Some(told);
        };
        let expected = position(&shown, self.playing, now);
        let steady = playing == self.playing
            && shown.rate == rate
            && shown.duration_ms == reported.duration_ms;
        if self.reported == Some(reported) {
            return Some(if steady {
                shown
            } else {
                Timeline {
                    position_ms: expected.round() as u64,
                    at_ms: now,
                    ..told
                }
            });
        }
        let near = (position(&told, playing, now) - expected).abs() < JUMP_MS;
        Some(if steady && near && !new_song {
            shown
        } else {
            told
        })
    }
}
