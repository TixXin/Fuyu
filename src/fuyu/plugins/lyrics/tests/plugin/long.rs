use fuyu_plugin::fake::LOCALES;
use fuyu_plugin::view::{Node, TimedText};
use fuyu_plugin::{Point, Surface};
use fuyu_contracts_media::media::Song;
use lyrics::Outcome;
use lyrics::cache::path;
use lyrics::find::key_of;
use lyrics::format::{MAX_TEXT_BYTES, krc, lrc, qrc, ttml, yrc};
use lyrics::found::{Found, MOST_BYTES};
use lyrics::online::Query;
use serde_json::json;

use super::desk::{Desk, page, playing, song};
use super::samples::krc_download;

fn filled(head: &str, tail: &str, most: usize, line: impl Fn(u64) -> String) -> String {
    let mut text = head.to_owned();
    for n in 0.. {
        let next = line(n);
        if text.len() + next.len() + tail.len() > most {
            break;
        }
        text.push_str(&next);
    }
    text + tail
}

fn krc_text(bytes: usize) -> String {
    filled("", "", bytes, |n| {
        let words: String = (0..10).map(|w| format!("<{},100,0>字", w * 100)).collect();
        format!("[{},1000]{words}\n", n * 1_000)
    })
}

fn wire(found: &Found) -> usize {
    serde_json::to_string(found).unwrap().len()
}

fn shown(desk: &mut Desk, on: &Surface) -> TimedText {
    fn dig(node: Node) -> Option<TimedText> {
        match node {
            Node::TimedText(shown) => Some(*shown),
            Node::Stack(stack) => stack.children.into_iter().find_map(dig),
            _ => None,
        }
    }
    dig(desk.fake.render(on)).expect("the lyrics")
}

#[test]
fn a_full_megabyte_of_every_timed_format_loses_its_words_but_not_its_lines() {
    let line_ms = |n: u64| (n * 1_000, n * 1_000 + 1_000);
    let clock = |ms: u64| format!("{:02}:{:02}.{:03}", ms / 60_000, ms / 1_000 % 60, ms % 1_000);
    let qrc = filled("", "", MAX_TEXT_BYTES, |n| {
        let words: String = (0..10).map(|w| format!("字({},100)", line_ms(n).0 + w * 100)).collect();
        format!("[{},1000]{words}\n", line_ms(n).0)
    });
    let yrc = filled("", "", MAX_TEXT_BYTES, |n| {
        let words: String = (0..10).map(|w| format!("({},100,0)字", line_ms(n).0 + w * 100)).collect();
        format!("[{},1000]{words}\n", line_ms(n).0)
    });
    let ttml = filled("<tt><body><div>", "</div></body></tt>", MAX_TEXT_BYTES, |n| {
        let (from, until) = line_ms(n);
        let word = |w: u64| format!("<span begin=\"{}\" end=\"{}\">字</span>", clock(from + w * 100), clock(from + w * 100 + 100));
        format!("<p begin=\"{}\" end=\"{}\">{}</p>", clock(from), clock(until), (0..10).map(word).collect::<String>())
    });
    let found = [
        krc::read(&krc_text(MAX_TEXT_BYTES), ""),
        Found::of(qrc::lines(&qrc)),
        Found::of(yrc::lines(&yrc)),
        ttml::read(&ttml),
    ];
    for (at, found) in found.into_iter().enumerate() {
        let found = found.unwrap_or_else(|| panic!("format {at}"));
        assert!(found.lines.len() > 1_000 && found.lines.iter().all(|line| ["", "字字字字字字字字字字"].contains(&line.text.as_str())), "format {at}");
        assert!(wire(&found) <= MOST_BYTES, "format {at} takes {}", wire(&found));
        assert!(!found.has_words(), "format {at}");
    }
}

#[test]
fn what_is_kept_whole_fits_and_the_estimate_is_never_short() {
    let quoted = "[00:01.00]\\\"\u{1}\\\"\\\"<00:01.50>\t\"\"<00:02.00>\n".to_owned();
    for text in [krc_text(20_000), krc_text(200_000)] {
        let found = krc::read(&text, "").unwrap();
        assert!(found.has_words() && wire(&found) <= found.bytes());
    }
    let found = lrc::read(&quoted, "[00:01.00]\"\\\"").unwrap();
    assert!(wire(&found) <= found.bytes(), "{} {}", wire(&found), found.bytes());
}

#[test]
fn a_text_too_long_even_without_words_counts_as_not_found() {
    let text = filled("", "", 2 * MOST_BYTES, |n| format!("[{:02}:{:02}.00]{}\n", n / 60, n % 60, "很长".repeat(200)));
    assert_eq!(lrc::read(&text, ""), None);
}

#[test]
fn one_line_sung_a_hundred_thousand_times_does_not_grow_without_end() {
    let tags = "[00:01.00]".repeat(50_000);
    let found = lrc::lines(&format!("{tags}{}", "长".repeat(4_000)));
    assert!(found.len() < 1_000, "{}", found.len());
}

#[test]
fn many_lines_at_one_moment_are_not_all_put_below_each_other() {
    let text: String = (0..20_000).map(|n| format!("[00:00.00]line number {n}\n")).collect();
    let found = lrc::read(&text, "").unwrap();
    assert_eq!(found.lines.len(), 1);
    assert!(found.lines[0].translation.len() < 3_000);
}

#[test]
fn open_brackets_without_an_end_are_only_text() {
    let open = "(".repeat(200_000);
    for lines in [qrc::lines(&format!("[0,10]{open}")), yrc::lines(&format!("[0,10](0,5,0){open}"))] {
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text.len(), 200_000);
    }
}

fn lasting(seconds: u64) -> Song {
    Song { duration_ms: seconds * 1_000, ..song("渡口", "阿禾") }
}

fn kugou(seconds: u64, text: &str) -> Desk {
    let mut desk = Desk::with(&[], |_, _, _| {}, |fake| fake.setting("lyricsChinese", "on"));
    let song = json!({ "songname": "渡口", "singername": "阿禾", "duration": seconds, "hash": "aa" });
    desk.web.route("search/song", 200, json!({ "status": 1, "data": { "info": [song] } }));
    desk.web.route("lyrics.kugou.com/search", 200, json!({ "status": 200, "candidates": [{ "id": "1", "accesskey": "k" }] }));
    desk.web.route("lyrics.kugou.com/download", 200, json!({ "content": krc_download(text) }));
    desk.play(&playing(lasting(seconds), 600_500));
    desk
}

#[test]
fn a_very_long_song_takes_several_turns_and_reaches_the_page_and_the_others() {
    let mut desk = kugou(7_200, &krc_text(MAX_TEXT_BYTES));
    assert!(desk.rested() >= 2);
    let Outcome::Here(words) = &desk.fake.plugin().screen.outcome else { panic!("no lyrics") };
    let sent = serde_json::to_string(words).unwrap().len();
    assert!(sent <= MOST_BYTES, "{sent}");
    let whole = words.lines.len();
    assert!(whole > 5_000);
    for on in [page(), Surface::new(Point::Widget, lyrics::widget::WIDGET)] {
        let shown = shown(&mut desk, &on);
        assert!(shown.lines.len() < whole, "only the part around the voice is drawn");
        let (first, last) = (shown.lines[0].from, shown.lines.last().unwrap().from);
        assert!((100_000..500_000).contains(&first) && (900_000..3_000_000).contains(&last), "{first} {last}");
    }
    assert_eq!(desk.line().as_deref(), Some("字字字字字字字字字字"));
}

#[test]
fn words_kept_by_an_older_version_are_cut_when_read() {
    let mut desk = kugou(200, &krc_text(20_000));
    let query = Query { title: "渡口".into(), artist: "阿禾".into(), duration_ms: 200_000, ..Query::default() };
    let name = format!("data/test-plugin/{}", path(&key_of(&query, true, false)));
    let mut kept: serde_json::Value = serde_json::from_slice(&desk.fs.file(&name).unwrap()).unwrap();
    let lines = kept["found"]["lines"].as_array_mut().unwrap();
    let more: Vec<_> = lines.iter().cycle().take(2_500).cloned().collect();
    *lines = more;
    let kept = kept.to_string();
    assert!(kept.len() > MOST_BYTES, "{}", kept.len());
    desk.fs.put(&name, kept);
    desk.play(&playing(song("纸船", "阿禾"), 500));
    desk.rested();
    desk.web.forget();
    desk.play(&playing(song("渡口", "阿禾"), 500));
    desk.rested();
    assert!(desk.web.asked().is_empty());
    let Outcome::Here(words) = &desk.fake.plugin().screen.outcome else { panic!("no lyrics") };
    assert!(words.lines.len() == 2_500 && words.lines.iter().all(|line| line.words.is_empty()));
}

#[test]
fn a_time_longer_than_any_time_is_only_text() {
    let long = format!("({}5,5)", "0".repeat(60));
    let line = &qrc::lines(&format!("[0,10]a(0,5)b{long}"))[0];
    assert_eq!(line.text, format!("ab{long}"));
    let line = &yrc::lines(&format!("[0,10](0,5,0)a({}5,5,0)b", "0".repeat(60)))[0];
    assert!(line.text.contains("0000"), "{}", line.text);
}

#[test]
fn a_usual_song_is_read_at_once() {
    let mut desk = kugou(200, &krc_text(20_000));
    assert_eq!(desk.rested(), 0);
    let whole = shown(&mut desk, &page());
    assert!(whole.lines.iter().all(|line| line.words.len() == 10));
}

#[test]
fn every_state_reads_well_in_both_languages() {
    let widget = Surface::new(Point::Widget, lyrics::widget::WIDGET);
    for locale in LOCALES {
        let (title, artist) = if locale.starts_with("zh") { ("渡口", "阿禾") } else { ("Harbour", "Paper Kites") };
        let lines = if locale.starts_with("zh") { super::samples::LINES } else { "[00:10.00]The harbour sleeps\n[00:14.00]and nobody rows\n" };
        let mut desk = Desk::with(&[("lyricsAppleMusic", true.into())], |_, _, _| {}, |fake| fake.locale(locale).setting("lyricsChinese", "off"));
        let look = |desk: &mut Desk| {
            for surface in [page(), widget.clone()] {
                desk.fake.show(&surface);
                desk.fake.audit(&surface);
            }
        };
        look(&mut desk);
        desk.play(&playing(song(title, artist), 10_500));
        look(&mut desk);
        desk.web.route("lrclib.net", 404, "");
        desk.act(&lyrics::Act::Again, None);
        look(&mut desk);
        desk.web.route("lrclib.net", 200, json!({ "syncedLyrics": lines }));
        desk.act(&lyrics::Act::Again, None);
        look(&mut desk);
        assert_eq!(desk.line().as_deref(), lines.lines().next().map(|line| &line[10..]));
        desk.act(&lyrics::Act::Scope, Some("Player".into()));
        desk.act(&lyrics::Act::Shift(true), None);
        look(&mut desk);
        let mut counted = playing(song(title, artist), 10_500);
        counted.place.clock = fuyu_contracts_media::media::Clock::Counted;
        counted.player.as_mut().unwrap().app = "cloudmusic.exe".into();
        desk.play(&counted);
        look(&mut desk);
    }
}
