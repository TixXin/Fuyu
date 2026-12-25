use fuyu_contracts_media::media::Clock;
use fuyu_plugin::Env;
use fuyu_plugin::view::{SungLook, TimedFill, Tone, sung_look};
use serde_json::Value;

use crate::find::Wishes;
use crate::offsets::{self, Kept, player_key, song_key};
use crate::playing::Playing;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Intro {
    #[default]
    Todo,
    Song,
    Note,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub on_island: bool,
    pub lyrics_first: bool,
    pub intro: Intro,
    pub words: bool,
    pub even: bool,
    pub by_word: bool,
    pub accent: bool,
    pub color: Option<u32>,
    pub of_cover: bool,
    pub dim: u8,
    pub glow: bool,
    pub still: bool,
    pub center: bool,
}

fn chinese(env: &Env) -> bool {
    match env.setting::<Value>("lyricsChinese") {
        Value::Bool(on) => on,
        Value::String(choice) if choice == "on" => true,
        Value::String(choice) if choice == "off" => false,
        _ => env.locale().starts_with("zh"),
    }
}

pub fn wishes(env: &Env) -> Wishes {
    Wishes {
        folder: env.setting("lyricsFolder"),
        online: env.setting("lyricsOnline"),
        chinese: chinese(env),
        apple: env.setting("lyricsAppleMusic"),
        on_windows: env.system() == "windows",
    }
}

pub const DIM: (f64, f64) = (15.0, 80.0);

pub fn color_of(written: &str) -> Option<u32> {
    let digits = written.strip_prefix('#').filter(|digits| digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit()))?;
    u32::from_str_radix(digits, 16).ok()
}

pub fn look(env: &Env) -> Look {
    let choice = |key: &str| env.setting::<String>(key);
    let words = env.setting("lyricsKaraoke");
    let color = choice("lyricsKaraokeColor");
    let custom = color == "custom";
    Look {
        on_island: env.setting("lyricsOnIsland"),
        lyrics_first: choice("lyricsIslandPriority") != "agent",
        intro: match choice("lyricsIntro").as_str() {
            "song" => Intro::Song,
            "note" => Intro::Note,
            _ => Intro::Todo,
        },
        words,
        even: words && choice("lyricsKaraokeFallback") != "none",
        by_word: choice("lyricsKaraokeFill") == "word",
        accent: words && color == "accent",
        color: color_of(&choice("lyricsKaraokeCustomColor")).filter(|_| words && custom),
        of_cover: words && !custom && env.setting("lyricsCoverColor"),
        dim: if words { env.setting::<f64>("lyricsKaraokeDim").clamp(DIM.0, DIM.1).round() as u8 } else { 0 },
        glow: words && env.setting("lyricsKaraokeGlow"),
        still: words && !env.setting::<bool>("lyricsKaraokeFollow"),
        center: env.setting("lyricsIslandCenter"),
    }
}

impl Look {
    pub fn fill(&self) -> TimedFill {
        match (self.words, self.by_word) {
            (false, _) => TimedFill::Whole,
            (true, true) => TimedFill::Words,
            (true, false) => TimedFill::Smooth,
        }
    }

    pub fn tone(&self) -> Tone {
        if self.accent || self.of_cover { Tone::Accent } else { Tone::Plain }
    }

    pub fn sung(&self, cover: Option<u64>) -> SungLook {
        let cover = cover.filter(|_| self.of_cover).map(|blob| format!("blob:{blob}")).unwrap_or_default();
        SungLook { color: self.color, ..sung_look().cover(cover).glow(self.glow).follow(!self.still) }
    }
}

pub fn offset_ms(env: &Env, playing: &Playing, players: &Kept, songs: &Kept) -> i64 {
    let clock = if playing.is_counted() { Clock::Counted } else { Clock::Player };
    offsets::global(env.setting("lyricsOffsetMs"))
        + offsets::lead(&playing.player, clock, env.setting("lyricsAdaptiveLead"))
        + players.get(&player_key(&playing.player))
        + songs.get(&song_key(&playing.song))
}
