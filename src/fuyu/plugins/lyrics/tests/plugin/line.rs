use fuyu_contracts_media::media::{Clock, Now};
use fuyu_plugin::view::Level;
use lyrics::{Act, bar};

use crate::desk::{Desk, START, playing, song};
use crate::samples::LINES;

fn tape(position_ms: u64) -> Now {
    playing(song("渡口", "阿禾"), position_ms)
}

#[test]
fn the_closed_island_changes_the_line_when_it_is_sung() {
    let mut desk = Desk::lrclib(&[], LINES);
    desk.play(&tape(9_000));
    assert_eq!((desk.line(), desk.waits()), (None, vec![1_015]));
    desk.after(1_015);
    let trail = desk.trail().unwrap();
    assert_eq!((trail.text.as_str(), trail.name.as_str(), trail.level), ("灯塔数着夜里的船", "歌词：渡口 - 阿禾", Level::Active));
    assert_eq!(desk.waits(), [4_000]);
    desk.after(4_000);
    assert_eq!(desk.line().as_deref(), Some("潮水把脚印还给沙滩"));
    desk.after(4_000);
    desk.after(12_000);
    assert_eq!((desk.line(), desk.waits()), (None, vec![]), "the song is over");
}

#[test]
fn pausing_hides_the_line_and_stops_waiting() {
    let mut desk = Desk::lrclib(&[], LINES);
    desk.play(&tape(11_000));
    assert!(desk.line().is_some());
    let mut paused = tape(11_500);
    paused.player.as_mut().unwrap().playing = false;
    desk.play(&paused);
    assert_eq!((desk.line(), desk.waits()), (None, vec![]));
    desk.play(&tape(15_000));
    assert_eq!((desk.line().as_deref(), desk.waits()), (Some("潮水把脚印还给沙滩"), vec![3_015]));
}

#[test]
fn seeking_and_another_speed_are_followed() {
    let mut desk = Desk::lrclib(&[], LINES);
    desk.play(&tape(11_000));
    desk.play(&tape(17_000));
    assert_eq!((desk.line().as_deref(), desk.waits()), (Some("潮水把脚印还给沙滩"), vec![1_015]));
    let mut fast = tape(17_000);
    fast.place.rate = 2.0;
    desk.play(&fast);
    assert_eq!(desk.waits(), [515]);
    assert_eq!(desk.web.asked().len(), 1, "the song is looked for once");
}

#[test]
fn another_song_takes_the_old_line_away() {
    let mut desk = Desk::lrclib(&[], LINES);
    desk.play(&tape(11_000));
    desk.web.route("lrclib.net/api/get", 200, serde_json::json!({ "syncedLyrics": "[00:00.00]下一首\n" }));
    desk.play(&playing(song("纸船", "阿禾"), 0));
    let trail = desk.trail().unwrap();
    assert_eq!((trail.text.as_str(), trail.name.as_str()), ("下一首", "歌词：纸船 - 阿禾"));
    desk.play(&Now::default());
    assert_eq!((desk.line(), desk.waits()), (None, vec![]));
}

#[test]
fn the_settings_of_the_line_are_followed_at_once() {
    let mut desk = Desk::lrclib(&[], LINES);
    desk.play(&tape(11_000));
    desk.set("lyricsIslandPriority", "agent");
    assert_eq!(desk.trail().unwrap().level, Level::Ambient);
    desk.set("lyricsOffsetMs", 1_500);
    assert_eq!((desk.line(), desk.waits()), (None, vec![515]));
    desk.set("lyricsIntro", "song");
    assert_eq!(desk.line().as_deref(), Some("渡口 - 阿禾"));
    desk.set("lyricsIntro", "note");
    assert_eq!(desk.line().as_deref(), Some("♪"));
    desk.set("lyricsOnIsland", false);
    assert_eq!((desk.line(), desk.waits()), (None, vec![]));
    assert_eq!(desk.web.asked().len(), 1);
}

#[test]
fn the_automatic_lead_counts_on_the_closed_island() {
    let mut desk = Desk::lrclib(&[("lyricsAdaptiveLead", true.into())], LINES);
    desk.play(&tape(9_000));
    assert_eq!(desk.waits(), [735]);
    let mut browser = tape(9_000);
    browser.player.as_mut().unwrap().browser = true;
    desk.play(&browser);
    assert_eq!(desk.waits(), [635]);
    browser.place.clock = Clock::Counted;
    desk.play(&browser);
    assert_eq!(desk.waits(), [1_015]);
}

#[test]
fn a_restarted_plugin_begins_without_a_line() {
    let mut desk = Desk::lrclib(&[], LINES);
    assert_eq!(desk.trail(), None);
    desk.fake.pass(2_000);
    desk.play(&tape(9_000));
    assert_eq!(desk.line().as_deref(), Some("灯塔数着夜里的船"), "the place is counted from when it was read");
    assert_eq!(desk.fake.now(), START + 2_000);
    assert_eq!(bar::ID, "line");
}

#[test]
fn the_same_line_is_not_placed_again() {
    let mut desk = Desk::lrclib(&[], LINES);
    desk.play(&tape(11_000));
    let before = desk.trail();
    desk.play(&tape(11_100));
    assert_eq!(desk.trail(), before);
    desk.act(&Act::Shift(true), None);
    assert_eq!(desk.waits(), [3_415]);
}
