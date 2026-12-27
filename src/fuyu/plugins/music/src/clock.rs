use fuyu_contracts_media::media::{Clock as From, Place};
use fuyu_system_sound::media_session::Timeline;

const BACKSTEP_MS: u64 = 1_500;
const SEEK_HOLD_MS: u64 = 2_000;
const SEEK_SLACK_MS: u64 = 1_500;

#[derive(Debug, Clone, Copy)]
struct Seek {
    to_ms: u64,
    at_ms: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Clock {
    song: Option<String>,
    told: Option<Timeline>,
    position_ms: u64,
    at_ms: u64,
    rate: f64,
    duration_ms: u64,
    playing: bool,
    from_start: bool,
    trust_next: bool,
    seek: Option<Seek>,
}

pub struct Heard<'a> {
    pub song: &'a str,
    pub timeline: Option<Timeline>,
    pub playing: bool,
    pub held: bool,
}

fn usable(rate: f64) -> f64 {
    if rate.is_finite() && rate > 0.0 { rate } else { 1.0 }
}

fn walk(from_ms: u64, gone_ms: u64, rate: f64, duration_ms: u64) -> u64 {
    let position = from_ms.saturating_add((gone_ms as f64 * rate).round() as u64);
    if duration_ms == 0 { position } else { position.min(duration_ms) }
}

fn told_now(told: &Timeline, playing: bool, now_ms: u64) -> u64 {
    let at = u64::try_from(told.at_ms).ok().filter(|at| *at > 0).unwrap_or(now_ms);
    let gone = if playing { now_ms.saturating_sub(at) } else { 0 };
    walk(told.position_ms, gone, usable(told.rate), told.duration_ms)
}

fn same(told: &Timeline, other: &Timeline) -> bool {
    (told.position_ms, told.at_ms, told.duration_ms) == (other.position_ms, other.at_ms, other.duration_ms)
}

impl Clock {
    fn walked(&self, now_ms: u64) -> u64 {
        let gone = if self.playing { now_ms.saturating_sub(self.at_ms) } else { 0 };
        walk(self.position_ms, gone, self.rate, self.duration_ms)
    }

    fn set(&mut self, position_ms: u64, now_ms: u64) {
        self.position_ms = position_ms;
        self.at_ms = now_ms;
    }

    pub fn counted(&self) -> bool {
        self.told.is_none()
    }

    pub fn hear(&mut self, heard: Heard<'_>, now_ms: u64) {
        let timeline = heard.timeline.filter(|told| told.duration_ms > 0 || told.position_ms > 0);
        if self.song.as_deref() != Some(heard.song) {
            let from_start = self.song.as_ref().is_some_and(|song| !song.is_empty());
            let position = timeline.map_or(0, |told| told_now(&told, heard.playing, now_ms));
            *self = Self {
                song: Some(heard.song.to_owned()),
                told: timeline,
                position_ms: position,
                at_ms: now_ms,
                rate: timeline.map_or(1.0, |told| usable(told.rate)),
                duration_ms: timeline.map_or(0, |told| told.duration_ms),
                playing: heard.playing,
                from_start,
                ..Self::default()
            };
            return;
        }
        let going = self.walked(now_ms);
        if self.playing != heard.playing {
            self.set(going, now_ms);
            self.playing = heard.playing;
        }
        if heard.held {
            return;
        }
        let Some(told) = timeline else { return };
        let rate = usable(told.rate);
        if rate != self.rate {
            self.set(going, now_ms);
            self.rate = rate;
        }
        let known = self.told.replace(told);
        if known.is_some_and(|known| same(&known, &told)) {
            return;
        }
        self.duration_ms = told.duration_ms;
        let fresh = told_now(&told, self.playing, now_ms);
        let trusted = std::mem::take(&mut self.trust_next) || known.is_none();
        let back = !trusted && fresh < going && going - fresh <= BACKSTEP_MS;
        self.set(if back { walk(going, 0, rate, self.duration_ms) } else { fresh }, now_ms);
    }

    pub fn seek(&mut self, to_ms: u64, now_ms: u64) {
        let to_ms = walk(to_ms, 0, 1.0, self.duration_ms);
        self.set(to_ms, now_ms);
        self.trust_next = true;
        self.seek = Some(Seek { to_ms, at_ms: now_ms });
    }

    pub fn unseek(&mut self, now_ms: u64) {
        self.seek = None;
        if let Some(told) = self.told {
            self.set(told_now(&told, self.playing, now_ms), now_ms);
        }
    }

    pub fn align(&mut self, position_ms: u64, now_ms: u64) {
        self.set(position_ms, now_ms);
        self.from_start = true;
    }

    fn held(&self, now_ms: u64) -> Option<(u64, u64)> {
        let seek = self.seek.filter(|seek| now_ms.saturating_sub(seek.at_ms) < SEEK_HOLD_MS)?;
        let gone = if self.playing { now_ms.saturating_sub(seek.at_ms) } else { 0 };
        let latest = walk(seek.to_ms, gone, self.rate, self.duration_ms);
        let told = self.walked(now_ms);
        let near = told + SEEK_SLACK_MS >= seek.to_ms && told <= latest + SEEK_SLACK_MS;
        (!near).then_some((seek.to_ms, seek.at_ms))
    }

    pub fn place(&self, now_ms: u64) -> Place {
        let (position_ms, at_ms) = self.held(now_ms).unwrap_or((self.position_ms, self.at_ms));
        Place::new()
            .with_position_ms(position_ms)
            .with_at_ms(i64::try_from(at_ms).unwrap_or(i64::MAX))
            .with_rate(if self.rate > 0.0 { self.rate } else { 1.0 })
            .with_clock(if self.counted() { From::Counted } else { From::Player })
            .with_from_start(self.from_start)
    }
}
