use fuyu_contracts_media::lyrics::Line;
use fuyu_contracts_media::media::{Clock, Now, Place, Player};
use lyrics::bar::{Bar, Known, SHORTEST_MS, at};
use lyrics::format::lrc;
use lyrics::offsets::{BROWSER_MS, Kept, LIMIT_MS, NATIVE_MS, is_browser, lead, player_key, rounded, song_key};
use lyrics::playing::{Playing, Reach};
use lyrics::sight::{self, Now as Sung, Sight};
use lyrics::wishes::{Intro, Look};

use crate::desk::{START, playing, song};
use crate::samples::LINES;

fn lines(text: &str) -> Vec<Line> {
    lrc::read(text, "").unwrap().lines
}

fn line(from_ms: u64, until_ms: Option<u64>, text: &str) -> Line {
    Line { from_ms, until_ms, text: text.into(), ..Line::default() }
}

#[test]
fn the_line_the_gaps_and_the_end_are_told_apart() {
    let song = [line(1_000, Some(2_000), "a"), line(3_000, Some(4_000), "b"), line(20_000, None, ""), line(30_000, None, "c")];
    let sight = |ms: i64| {
        let Sight { now, next } = sight::at(&song, ms);
        (now, next)
    };
    assert_eq!(sight(-500), (Sung::Before, Some(1_000)));
    assert_eq!(sight(999), (Sung::Before, Some(1_000)));
    assert_eq!(sight(1_000), (Sung::Line(0), Some(3_000)));
    assert_eq!(sight(2_999), (Sung::Line(0), Some(3_000)), "a short breath keeps the line");
    assert_eq!(sight(3_999), (Sung::Line(1), Some(4_000)));
    assert_eq!(sight(4_000), (Sung::Gap, Some(20_000)));
    assert_eq!(sight(20_000), (Sung::Gap, Some(30_000)));
    assert_eq!(sight(41_999), (Sung::Line(3), Some(42_000)));
    assert_eq!(sight(42_000), (Sung::Over, None));
    assert_eq!(sight::at(&[], 5), Sight { now: Sung::Before, next: None });
    assert_eq!(sight::at(&[line(0, None, "a"), line(9, None, "")], 10), Sight { now: Sung::Over, next: None });
}

fn look() -> Look {
    Look { on_island: true, lyrics_first: true, ..Look::default() }
}

fn tape(position_ms: u64) -> Playing {
    Playing::of(playing(song("渡口", "阿禾"), position_ms)).unwrap()
}

fn told(bar: &Bar) -> (Option<&str>, Option<u64>) {
    (bar.text.as_deref(), bar.wake_ms)
}

fn seen(playing: &Playing, lines: &[Line], look: Look, offset_ms: i64, now_ms: u64) -> Bar {
    at(Some(playing), Known::Lines(lines), &look, offset_ms, now_ms)
}

#[test]
fn the_bar_wakes_when_the_next_line_begins() {
    let lines = lines(LINES);
    assert_eq!(told(&seen(&tape(0), &lines, look(), 0, START)), (None, Some(10_015)));
    assert_eq!(told(&seen(&tape(0), &lines, look(), 0, START + 11_000)), (Some("灯塔数着夜里的船"), Some(3_015)));
    assert_eq!(seen(&tape(0), &lines, look(), 500, START + 10_400).text, None, "later by half a second");
    assert_eq!(told(&seen(&tape(0), &lines, look(), -500, START + 9_600)), (Some("灯塔数着夜里的船"), Some(3_915)));
    let mut fast = tape(0);
    fast.place.rate = 2.0;
    assert_eq!(seen(&fast, &lines, look(), 0, START).wake_ms, Some(5_015));
    fast.place.rate = f64::NAN;
    assert_eq!(seen(&fast, &lines, look(), 0, START).wake_ms, Some(10_015));
}

#[test]
fn the_bar_sleeps_while_nothing_moves() {
    let lines = lines(LINES);
    let mut paused = tape(11_000);
    paused.player.playing = false;
    assert_eq!(seen(&paused, &lines, look(), 0, START), Bar::default());
    assert_eq!(seen(&tape(11_000), &lines, Look { on_island: false, ..look() }, 0, START), Bar::default());
    assert_eq!(seen(&tape(100_000), &lines, look(), 0, START), Bar::default());
    assert_eq!(at(None, Known::NotYet, &look(), 0, START), Bar::default());
}

#[test]
fn quiet_parts_show_what_was_chosen() {
    let lines = lines(LINES);
    let text = |intro: Intro| seen(&tape(0), &lines, Look { intro, ..look() }, 0, START).text;
    assert_eq!(text(Intro::Todo), None);
    assert_eq!(text(Intro::Song).as_deref(), Some("渡口 - 阿禾"));
    assert_eq!(text(Intro::Note).as_deref(), Some("♪"));
}

#[test]
fn a_song_without_lyrics_shows_its_name_only_when_lyrics_come_first() {
    let bar = |known: Known<'_>, lyrics_first: bool| at(Some(&tape(0)), known, &Look { lyrics_first, ..look() }, 0, START);
    assert_eq!(bar(Known::None, true), Bar { text: Some("渡口 - 阿禾".into()), ..Bar::default() });
    assert_eq!(bar(Known::None, false), Bar::default());
    assert_eq!(bar(Known::NotYet, true), Bar::default());
}

#[test]
fn a_crowd_of_lines_never_wakes_the_bar_ten_times_a_second() {
    let crowd: Vec<Line> = (0..3_000).map(|n| line(n * 10, None, &format!("line {n}"))).collect();
    let (mut now, mut wakes, mut last) = (START, 0, String::new());
    while now < START + 30_000 {
        let bar = seen(&tape(0), &crowd, look(), 0, now);
        let millis = bar.wake_ms.unwrap();
        assert!(millis >= SHORTEST_MS);
        let text = bar.text.unwrap();
        assert_ne!(text, last);
        (last, now, wakes) = (text, now + millis, wakes + 1);
    }
    assert!(wakes < 300, "{wakes} in 30 seconds");
}

#[test]
fn a_song_whose_start_was_missed_shows_no_wrong_line() {
    let mut lost = tape(11_000);
    lost.place = Place { clock: Clock::Counted, from_start: false, ..lost.place };
    assert_eq!(seen(&lost, &lines(LINES), look(), 0, START), Bar::default());
    lost.place.from_start = true;
    assert!(seen(&lost, &lines(LINES), look(), 0, START).text.is_some());
}

#[test]
fn a_very_long_line_is_cut() {
    let long = [line(0, None, &"长".repeat(500))];
    let text = seen(&tape(0), &long, look(), 0, START).text.unwrap();
    assert_eq!(text.chars().count(), 121);
}

fn player(app: &str) -> Player {
    Player { app: app.into(), ..Player::default() }
}

#[test]
fn browsers_and_other_players_are_told_apart() {
    for app in [
        "chrome.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        "Microsoft.MicrosoftEdge_8wekyb3d8bbwe!MicrosoftEdge",
        "msedge.exe",
        "com.google.Chrome",
        "com.apple.Safari",
        "org.mozilla.firefox",
        "company.thebrowser.Browser",
        "app.zen-browser.zen",
        "QQBrowser.exe",
        "360chrome.exe",
        "Google Chrome",
    ] {
        assert!(is_browser(&player(app)), "{app}");
    }
    for app in [
        "Spotify.exe",
        "cloudmusic.exe",
        "QQMusic.exe",
        "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App",
        "com.apple.Music",
        "Doubao.exe",
        r"C:\Users\me\AppData\Local\Doubao\Application\app\Doubao.exe",
        r"C:\Users\me\AppData\Local\Wrapper\Application\app\chrome.exe",
    ] {
        assert!(!is_browser(&player(app)), "{app}");
    }
    assert!(is_browser(&Player { browser: true, ..player("unknown") }));
}

#[test]
fn lyrics_come_sooner_only_for_players_that_report_late() {
    assert_eq!((BROWSER_MS, NATIVE_MS), (-380, -280));
    assert_eq!(lead(&player("chrome.exe"), Clock::Player, true), BROWSER_MS);
    assert_eq!(lead(&player("Spotify.exe"), Clock::Player, true), NATIVE_MS);
    assert_eq!(lead(&player("Spotify.exe"), Clock::Player, false), 0);
    assert_eq!(lead(&player("chrome.exe"), Clock::Counted, true), 0);
    assert_eq!(lead(&player("  "), Clock::Player, true), 0);
}

#[test]
fn kept_offsets_are_rounded_bounded_and_dropped_at_zero() {
    assert_eq!([149, 150, -149, -151, 99_999, -99_999].map(rounded), [100, 200, -100, -200, LIMIT_MS, -LIMIT_MS]);
    let mut kept = Kept::default();
    for n in 1..=5 {
        kept.set(&format!("p{n}"), n * 100, 3);
    }
    assert_eq!(kept.all().into_iter().collect::<Vec<_>>(), [("p3", 300), ("p4", 400), ("p5", 500)]);
    kept.set("p3", 700, 3);
    kept.set("p6", 600, 3);
    kept.set("p5", 40, 3);
    kept.set("", 500, 3);
    assert_eq!(kept.all().into_iter().collect::<Vec<_>>(), [("p3", 700), ("p6", 600)]);
}

#[test]
fn offsets_are_kept_by_program_and_by_song() {
    assert_eq!(player_key(&player(" Spotify.EXE ")), "spotify.exe");
    assert_eq!(player_key(&Player { name: "Tape".into(), ..Player::default() }), "tape");
    let (mut one, other) = (song("渡口", "阿禾"), song("渡口", "小林"));
    let key = song_key(&one);
    assert_ne!(key, song_key(&other));
    one.duration_ms += 400;
    assert_eq!(key, song_key(&one));
    one.duration_ms += 60_000;
    assert_ne!(key, song_key(&one));
    assert_eq!(song_key(&song("", "阿禾")), "");
}

#[test]
fn a_line_is_reached_as_the_player_allows() {
    let reach = |clock: Clock, seek: bool| {
        let mut now = playing(song("a", "b"), 0);
        now.place.clock = clock;
        now.can.seek = seek;
        Playing::of(now).unwrap().reach()
    };
    assert_eq!(reach(Clock::Player, true), Reach::Seek);
    assert_eq!(reach(Clock::Player, false), Reach::Nothing);
    assert_eq!(reach(Clock::Counted, true), Reach::Align);
    assert_eq!(reach(Clock::Counted, false), Reach::Align);
    assert_eq!(Playing::of(Now::default()), None);
    assert_eq!(Playing::of(playing(song("  ", "b"), 0)), None);
}
