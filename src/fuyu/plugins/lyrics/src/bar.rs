use fuyu_contracts_media::lyrics::Line;
use fuyu_plugin::view::{IconSource, Level, Playhead, Sung, TimedFill, Tone, Trail};

use crate::page::timed_row;
use crate::playing::Playing;
use crate::sight::{self, Now};
use crate::wishes::{Intro, Look};

pub const ID: &str = "line";
pub const SHORTEST_MS: u64 = 120;

const LATE_MS: u64 = 15;
const MAX_CHARS: usize = 120;
const NOTE: &str = "♪";
const CLOSE_MS: f64 = 150.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Known<'a> {
    Lines(&'a [Line]),
    None,
    NotYet,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bar {
    pub text: Option<String>,
    pub sung: Option<Sung>,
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
        Known::None if look.lyrics_first => return Bar { text: Some(clipped(&playing.name())), ..Bar::default() },
        Known::None | Known::NotYet => return Bar::default(),
    };
    let quiet = || intro(playing, look).map(|text| clipped(&text));
    if playing.is_lost() {
        return Bar { text: quiet(), ..Bar::default() };
    }
    let place = playing.position_ms(now_ms) - offset_ms;
    let sight = sight::at(lines, place);
    let (text, sung) = match sight.now {
        Now::Line(index) => {
            let sung = sung(&lines[index], sight.next, playing.playhead_after(offset_ms), look);
            (Some(sung.line.text.clone()), Some(sung))
        }
        Now::Before | Now::Gap | Now::Over => (quiet(), None),
    };
    let wait = |next: u64| (playing.wait_ms(place, i64::try_from(next).unwrap_or(i64::MAX)) + LATE_MS).max(SHORTEST_MS);
    Bar { text, sung, wake_ms: sight.next.map(wait) }
}

fn about_ms(text: &str) -> u64 {
    600 + text.chars().map(|letter| if letter.is_ascii() { 90 } else { 330 }).sum::<u64>()
}

fn sung(line: &Line, next: Option<u64>, playhead: Playhead, look: &Look) -> Sung {
    let whole = timed_row(line, look.words);
    let text = clipped(&whole.text);
    let mut line = if text == whole.text { whole } else { whole.with_text(text).with_words(Vec::new()) };
    if line.until.is_none() {
        let about = line.from + about_ms(&line.text);
        line.until = Some(next.map_or(about, |next| next.min(about)));
    }
    let fill = if line.words.is_empty() && !look.even { TimedFill::Whole } else { look.fill() };
    Sung::new(line, playhead).with_fill(fill).with_look(Default::default())
}

fn clipped(text: &str) -> String {
    match text.char_indices().nth(MAX_CHARS) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

pub fn trail(text: String, sung: Option<Sung>, name: String, look: &Look, cover: Option<u64>) -> Trail {
    let level = if look.lyrics_first { Level::Active } else { Level::Ambient };
    let tone = if sung.is_some() { look.tone() } else { Tone::Plain };
    let sung = sung.map(|sung| sung.with_look(look.sung(cover).dim(look.dim)));
    Trail::new().with_icon(Some(IconSource::Name("music".into()))).with_text(text).with_sung(sung).with_name(name).with_level(level).with_tone(tone).with_center(look.center)
}

fn close(old: &Playhead, new: &Playhead, now_ms: u64) -> bool {
    let (Playhead::Walking { millis, at, rate, .. }, Playhead::Walking { millis: other, at: from, rate: speed, .. }) = (old, new) else {
        return old == new;
    };
    let place = |millis: u64, at: u64| millis as f64 + (now_ms as f64 - at as f64) * rate;
    rate == speed && (place(*millis, *at) - place(*other, *from)).abs() <= CLOSE_MS
}

pub fn is_same(old: &Trail, new: &Trail, now_ms: u64) -> bool {
    match (&old.sung, &new.sung) {
        (Some(was), Some(is)) if close(&was.playhead, &is.playhead, now_ms) => {
            let is = is.clone().with_playhead(was.playhead.clone());
            *old == new.clone().with_sung(Some(is))
        }
        _ => old == new,
    }
}
