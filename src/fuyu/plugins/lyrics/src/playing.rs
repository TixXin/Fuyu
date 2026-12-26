use fuyu_contracts_media::media::{Clock, Now, Place, Player, Song};
use fuyu_plugin::view::Playhead;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Seek,
    Align,
    Nothing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Playing {
    pub player: Player,
    pub song: Song,
    pub place: Place,
    pub can_seek: bool,
    pub cover: bool,
}

impl Playing {
    pub fn of(now: Now) -> Option<Self> {
        let song = now.song.filter(|song| !song.title.trim().is_empty())?;
        Some(Self { player: now.player?, song, place: now.place, can_seek: now.can.seek, cover: now.cover })
    }

    pub fn rate(&self) -> f64 {
        if self.place.rate.is_finite() && self.place.rate > 0.0 { self.place.rate } else { 1.0 }
    }

    pub fn position_ms(&self, now_ms: u64) -> i64 {
        let place = Place { rate: self.rate(), ..self.place };
        let now_ms = i64::try_from(now_ms).unwrap_or(i64::MAX);
        i64::try_from(place.at(now_ms, self.player.playing, self.song.duration_ms)).unwrap_or(i64::MAX)
    }

    pub fn playhead(&self, now_ms: u64) -> Playhead {
        if self.player.playing {
            Playhead::Walking { millis: self.place.position_ms, at: u64::try_from(self.place.at_ms).unwrap_or(0), rate: self.rate() }
        } else {
            Playhead::At(u64::try_from(self.position_ms(now_ms)).unwrap_or(0))
        }
    }

    pub fn playhead_after(&self, offset_ms: i64) -> Playhead {
        let place = i64::try_from(self.place.position_ms).unwrap_or(i64::MAX).saturating_sub(offset_ms);
        let at = u64::try_from(self.place.at_ms).unwrap_or(0);
        let rate = self.rate();
        match u64::try_from(place) {
            Ok(millis) => Playhead::Walking { millis, at, rate },
            Err(_) => Playhead::Walking { millis: 0, at: at + (place.unsigned_abs() as f64 / rate).round() as u64, rate },
        }
    }

    pub fn telling(&self) -> Self {
        Self { place: Place { clock: Clock::Player, ..self.place }, ..self.clone() }
    }

    pub fn is_counted(&self) -> bool {
        self.place.clock == Clock::Counted
    }

    pub fn is_lost(&self) -> bool {
        self.is_counted() && !self.place.from_start
    }

    pub fn reach(&self) -> Reach {
        match self.place.clock {
            Clock::Counted => Reach::Align,
            Clock::Player if self.can_seek => Reach::Seek,
            Clock::Player => Reach::Nothing,
        }
    }

    pub fn name(&self) -> String {
        let (title, artist) = (self.song.title.trim(), self.song.artist.trim());
        if artist.is_empty() { title.to_owned() } else { format!("{title} - {artist}") }
    }

    pub fn wait_ms(&self, from_ms: i64, until_ms: i64) -> u64 {
        ((until_ms - from_ms).max(0) as f64 / self.rate()).ceil() as u64
    }
}
