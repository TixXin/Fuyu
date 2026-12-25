use fuyu_contracts_media::media::{COVER_SECONDS, Song};

use crate::playing::Playing;

const AGAIN_MS: u64 = COVER_SECONDS as u64 * 1_000 / 4 * 3;

#[derive(Debug, Default)]
pub struct Cover {
    of: Option<(Song, String)>,
    asked_ms: u64,
    asks: u64,
    blob: Option<u64>,
}

impl Cover {
    pub fn blob(&self) -> Option<u64> {
        self.blob
    }

    pub fn follow(&mut self, playing: Option<&Playing>, now_ms: u64) -> Option<u64> {
        let Some(playing) = playing.filter(|playing| playing.cover) else {
            *self = Self { asks: self.asks + 1, ..Self::default() };
            return None;
        };
        let of = Some((playing.song.clone(), playing.player.id.clone()));
        if self.of == of && now_ms.saturating_sub(self.asked_ms) < AGAIN_MS {
            return None;
        }
        self.of = of;
        self.asked_ms = now_ms;
        self.asks += 1;
        Some(self.asks)
    }

    pub fn found(&mut self, ask: u64, blob: Option<u64>) {
        if ask == self.asks {
            self.blob = blob;
            if blob.is_none() {
                self.of = None;
            }
        }
    }
}
