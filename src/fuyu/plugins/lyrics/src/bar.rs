use fuyu_contracts_media::lyrics::Line;
use fuyu_plugin::view::{IconSource, Level, Trail};

use crate::playing::Playing;
use crate::sight::{self, Now};
use crate::wishes::{Intro, Look};

pub const ID: &str = "line";
pub const SHORTEST_MS: u64 = 120;

const LATE_MS: u64 = 15;
const MAX_CHARS: usize = 120;
const NOTE: &str = "♪";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Known<'a> {
    Lines(&'a [Line]),
    None,
    NotYet,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bar {
    pub text: Option<String>,
    pub wake_ms: Option<u64>,
}

pub fn intro(playing: &Playing, look: &Look) -> Option<String> {
    match look.intro {
        Intro::Todo => None,
        Intro::Song => Some(playing.name()),
        Intro::Note => Some(NOTE.to_owned()),
    }
}

pub fn at(playing: Option<&Playing>, known: Known<'_>, look: &Look, offset_ms: i64, now_ms: u64) -> Bar {
    let Some(playing) = playing.filter(|playing| playing.player.playing && look.on_island) else { return Bar::default() };
    let lines = match known {
        Known::Lines(lines) => lines,
        Known::None if look.lyrics_first => return Bar { text: Some(clipped(&playing.name())), wake_ms: None },
        Known::None | Known::NotYet => return Bar::default(),
    };
    let quiet = || intro(playing, look).map(|text| clipped(&text));
    if playing.is_lost() {
        return Bar { text: quiet(), wake_ms: None };
    }
    let place = playing.position_ms(now_ms) - offset_ms;
    let sight = sight::at(lines, place);
    let text = match sight.now {
        Now::Line(index) => Some(clipped(&lines[index].text)),
        Now::Before | Now::Gap | Now::Over => quiet(),
    };
    let wait = |next: u64| (playing.wait_ms(place, i64::try_from(next).unwrap_or(i64::MAX)) + LATE_MS).max(SHORTEST_MS);
    Bar { text, wake_ms: sight.next.map(wait) }
}

fn clipped(text: &str) -> String {
    match text.char_indices().nth(MAX_CHARS) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

pub fn trail(text: &str, name: String, look: &Look) -> Trail {
    let level = if look.lyrics_first { Level::Active } else { Level::Ambient };
    Trail { icon: Some(IconSource::Name("music".into())), text: text.to_owned(), name, level, ..Trail::default() }
}
