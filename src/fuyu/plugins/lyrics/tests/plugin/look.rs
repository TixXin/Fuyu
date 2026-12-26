use std::sync::atomic::Ordering;

use fuyu_contracts_media::media::Now;
use fuyu_plugin::view::{SungLook, Tone, sung_look};
use serde_json::json;

use crate::desk::{Desk, playing, song};
use crate::page::timed;
use crate::samples::LINES;

fn tape(title: &str, cover: bool) -> Now {
    Now { cover, ..playing(song(title, "阿禾"), 11_000) }
}

fn seen(desk: &Desk) -> (SungLook, Tone) {
    let trail = desk.trail().unwrap();
    (trail.sung.unwrap().look, trail.tone)
}

fn asked(desk: &Desk) -> usize {
    desk.deck.covers.load(Ordering::Relaxed)
}

#[test]
fn the_look_of_the_line_is_chosen_in_the_settings() {
    let mut desk = Desk::lrclib(&[], LINES);
    desk.play(&tape("渡口", true));
    assert_eq!(seen(&desk), (sung_look().dim(45), Tone::Plain));
    desk.set("lyricsKaraokeColor", "custom");
    assert_eq!(seen(&desk), (sung_look().dim(45).color(0xff_8fab), Tone::Plain));
    desk.set("lyricsKaraokeCustomColor", "#3AE489");
    desk.set("lyricsKaraokeDim", 20);
    desk.set("lyricsKaraokeGlow", true);
    desk.set("lyricsKaraokeFollow", false);
    desk.set("lyricsCoverColor", true);
    let chosen = sung_look().color(0x3a_e489).glow(true).follow(false);
    assert_eq!(seen(&desk), (chosen.clone().dim(20), Tone::Plain), "a colour of the user's own wins over the cover");
    assert_eq!(timed(&mut desk).look, chosen, "the page keeps the usual brightness");
    assert_eq!(asked(&desk), 0);
    for wrong in ["red", "#12345", "#12345g", "#é1234"] {
        desk.set("lyricsKaraokeCustomColor", wrong);
        assert_eq!(seen(&desk).0.color, None, "{wrong}");
    }
    desk.set("lyricsKaraoke", false);
    assert_eq!(seen(&desk), (SungLook::default(), Tone::Plain));
}

#[test]
fn the_line_goes_to_the_middle_when_asked() {
    let mut desk = Desk::lrclib(&[], LINES);
    desk.play(&tape("渡口", false));
    assert!(!desk.trail().unwrap().center);
    desk.set("lyricsIslandCenter", true);
    assert!(desk.trail().unwrap().center);
}

#[test]
fn the_colour_of_the_cover_is_borrowed_once_for_a_song() {
    let mut desk = Desk::lrclib(&[("lyricsCoverColor", json!(true))], LINES);
    desk.deck.cover.store(7, Ordering::Relaxed);
    desk.play(&tape("渡口", true));
    assert_eq!(seen(&desk), (sung_look().dim(45).cover("blob:7"), Tone::Accent));
    assert_eq!(timed(&mut desk).look, sung_look().cover("blob:7"));
    desk.play(&Now { place: playing(song("渡口", "阿禾"), 15_000).place, ..tape("渡口", true) });
    assert_eq!(asked(&desk), 1);
    desk.deck.cover.store(8, Ordering::Relaxed);
    desk.play(&tape("纸船", true));
    assert_eq!((seen(&desk).0.cover.as_str(), asked(&desk)), ("blob:8", 2));
    desk.play(&tape("没有封面", false));
    assert_eq!((seen(&desk).0.cover.as_str(), seen(&desk).1, asked(&desk)), ("", Tone::Accent, 2));
    desk.set("lyricsCoverColor", false);
    desk.play(&tape("渡口", true));
    assert_eq!((seen(&desk), asked(&desk)), ((sung_look().dim(45), Tone::Plain), 2));
    desk.set("lyricsCoverColor", true);
    assert_eq!((seen(&desk).0.cover.as_str(), asked(&desk)), ("blob:8", 3));
}

#[test]
fn a_cover_is_asked_for_again_when_it_failed_or_the_loan_runs_out() {
    let mut desk = Desk::lrclib(&[("lyricsCoverColor", json!(true))], LINES);
    desk.play(&tape("渡口", true));
    assert_eq!((seen(&desk).0.cover.as_str(), asked(&desk)), ("", 1));
    desk.deck.cover.store(7, Ordering::Relaxed);
    desk.play(&tape("渡口", true));
    assert_eq!((seen(&desk).0.cover.as_str(), asked(&desk)), ("blob:7", 2));
    desk.fake.pass(46 * 60_000);
    let mut later = tape("渡口", true);
    later.place.at_ms += 46 * 60_000;
    desk.play(&later);
    assert_eq!(asked(&desk), 3);
}
