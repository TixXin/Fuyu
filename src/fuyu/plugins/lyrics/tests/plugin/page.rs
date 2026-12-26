use fuyu_contracts_media::media::Clock;
use fuyu_plugin::Node;
use fuyu_plugin::Plugin;
use fuyu_plugin::fake::assert_texts;
use fuyu_plugin::view::{Action, Playhead, TimedFill, TimedText, Tone};
use fuyu_system_machine::secrets::{Get, Secrets};
use lyrics::{Act, Lyrics};
use serde_json::json;

use crate::desk::{Desk, START, page, playing, song};
use crate::samples::LINES;

const TIMED: &str = "[00:10.00]<00:10.00>灯塔<00:11.00>数着<00:12.00>\n[00:14.00]潮水\n[00:10.00]the lighthouse\n";

pub fn timed(desk: &mut Desk) -> TimedText {
    fn within(node: &Node) -> Option<TimedText> {
        match node {
            Node::TimedText(timed) => Some(TimedText::clone(timed)),
            Node::Stack(stack) => stack.children.iter().find_map(within),
            _ => None,
        }
    }
    let node = desk.fake.render(&page());
    within(&node).expect("lyrics on the page")
}

fn open(settings: crate::desk::Settings<'_>) -> Desk {
    let mut desk = Desk::lrclib(settings, TIMED);
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    desk
}

#[test]
fn both_languages_have_the_same_texts() {
    assert_texts(Lyrics::TEXT);
}

#[test]
fn an_empty_page_says_so_in_both_languages() {
    assert!(Desk::new(&[]).texts().contains("没有在放的歌"));
    let mut english = Desk::with(&[], |_, _, _| {}, |fake| fake.locale("en"));
    assert!(english.texts().contains("Nothing is playing"));
}

#[test]
fn the_whole_song_is_handed_over_once() {
    let mut desk = open(&[]);
    let shown = timed(&mut desk);
    assert_eq!(shown.lines.len(), 2);
    assert_eq!((shown.lines[0].from, shown.lines[0].words.len(), shown.lines[0].translation.as_str()), (10_000, 2, "the lighthouse"));
    assert_eq!(shown.playhead, Playhead::Walking { millis: 10_500, at: START, rate: 1.0 });
    assert_eq!((shown.offset, shown.fill, shown.even, shown.tone, shown.untranslated), (0, TimedFill::Smooth, true, Tone::Plain, false));
    let mut paused = playing(song("渡口", "阿禾"), 11_000);
    paused.player.as_mut().unwrap().playing = false;
    desk.play(&paused);
    assert_eq!(timed(&mut desk).playhead, Playhead::At(11_000));
}

#[test]
fn the_look_follows_the_settings() {
    let mut desk = open(&[]);
    desk.set("lyricsKaraokeFill", "word");
    desk.set("lyricsKaraokeColor", "accent");
    desk.set("lyricsKaraokeFallback", "none");
    desk.set("lyricsIntro", "song");
    let shown = timed(&mut desk);
    assert_eq!((shown.fill, shown.tone, shown.even, shown.lead.as_str()), (TimedFill::Words, Tone::Accent, false, "渡口 - 阿禾"));
    desk.set("lyricsKaraoke", false);
    let shown = timed(&mut desk);
    assert_eq!((shown.fill, shown.even), (TimedFill::Whole, false));
    assert!(shown.lines.iter().all(|line| line.words.is_empty()));
}

#[test]
fn picking_a_line_goes_to_it_with_the_offset_added() {
    let mut desk = open(&[("lyricsOffsetMs", 300.into())]);
    desk.act(&Act::Pick, Some(14_000.into()));
    let seek = desk.deck.seeks.lock().unwrap()[0].clone();
    assert_eq!((seek.player.as_deref(), seek.position_ms), (Some("p1"), 14_300));
    desk.set("lyricsOffsetMs", -3_000);
    desk.act(&Act::Pick, Some(1_000.into()));
    assert_eq!(desk.deck.seeks.lock().unwrap()[1].position_ms, 0);
    assert!(desk.deck.aligns.lock().unwrap().is_empty());
}

#[test]
fn picking_aligns_a_player_that_does_not_tell_its_position() {
    let mut desk = open(&[]);
    let mut now = playing(song("渡口", "阿禾"), 10_500);
    now.place.clock = Clock::Counted;
    now.can.seek = false;
    desk.play(&now);
    assert!(desk.texts().contains("这个播放器不报进度"));
    now.place.from_start = false;
    desk.play(&now);
    assert!(desk.texts().contains("没赶上这首歌的开头"));
    desk.act(&Act::Pick, Some(14_000.into()));
    assert_eq!(desk.deck.aligns.lock().unwrap()[0].position_ms, 14_000);
    assert!(desk.deck.seeks.lock().unwrap().is_empty());
}

#[test]
fn a_player_that_began_to_tell_its_position_is_sent_there_instead() {
    let mut desk = open(&[("lyricsAdaptiveLead", true.into())]);
    let mut now = playing(song("渡口", "阿禾"), 10_500);
    now.place.clock = Clock::Counted;
    desk.play(&now);
    desk.deck.tells.store(true, std::sync::atomic::Ordering::Relaxed);
    desk.act(&Act::Pick, Some(14_000.into()));
    assert_eq!(desk.deck.seeks.lock().unwrap()[0].position_ms, 13_720);
    assert!(!desk.texts().contains("没能跳到这一句"));
}

#[test]
fn lines_are_not_for_picking_when_the_player_cannot_seek() {
    let mut desk = open(&[]);
    assert_ne!(timed(&mut desk).on_pick, Action::default());
    let mut now = playing(song("渡口", "阿禾"), 10_500);
    now.can.seek = false;
    desk.play(&now);
    assert_eq!(timed(&mut desk).on_pick, Action::default());
    desk.act(&Act::Pick, Some(14_000.into()));
    assert!(desk.deck.seeks.lock().unwrap().is_empty());
}

#[test]
fn a_seek_that_fails_is_said() {
    let mut desk = open(&[]);
    desk.deck.stuck.store(true, std::sync::atomic::Ordering::Relaxed);
    desk.act(&Act::Pick, Some(14_000.into()));
    assert!(desk.texts().contains("没能跳到这一句"));
}

#[test]
fn one_song_or_one_player_is_adjusted_and_remembered() {
    let mut desk = open(&[]);
    desk.fake.click(&page(), "歌词推后 0.5 秒");
    assert_eq!(timed(&mut desk).offset, 500);
    assert!(desk.texts().contains("推后 0.5 秒"));
    desk.act(&Act::Scope, Some("Player".into()));
    assert!(desk.texts().contains("没有调整"));
    desk.fake.click(&page(), "歌词提前 0.5 秒");
    desk.fake.click(&page(), "歌词提前 0.5 秒");
    assert_eq!(timed(&mut desk).offset, -500);
    assert!(desk.texts().contains("提前 1 秒"));
    desk.play(&playing(song("纸船", "阿禾"), 10_500));
    assert_eq!(timed(&mut desk).offset, -1_000, "the player keeps its own");
    let saved = desk.fake.saved().unwrap().clone();
    let mut again = Desk::with(&[("lyricsChinese", "off".into())], |_, _, _| {}, |fake| fake.state(saved));
    again.web.route("lrclib.net/api/get", 200, json!({ "syncedLyrics": TIMED }));
    again.play(&playing(song("渡口", "阿禾"), 10_500));
    assert_eq!(timed(&mut again).offset, -500);
    again.fake.click(&page(), "恢复成不调整");
    assert_eq!(timed(&mut again).offset, 500);
}

#[test]
fn a_chinese_song_without_lyrics_points_to_the_chinese_sources() {
    let mut desk = Desk::new(&[("lyricsChinese", "off".into())]);
    desk.web.route("lrclib.net", 404, "");
    desk.play(&playing(song("渡口", "阿禾"), 0));
    assert!(desk.texts().contains("没查中文歌词来源"));
    desk.fake.click(&page(), "打开设置");
    assert_eq!(desk.island.settings_asked(), [""]);
    desk.play(&playing(song("Harbour", "Paper Kites"), 0));
    let texts = desk.texts();
    assert!(!texts.contains("没查中文歌词来源") && texts.contains("可以在设置里选一个歌词文件夹"));
    desk.set("lyricsFolder", "C:/lyrics");
    assert!(desk.texts().contains("可以把 .lrc 文件放进歌词文件夹"));
}

#[test]
fn netease_without_a_position_gets_a_note_about_inflink() {
    let mut desk = open(&[]);
    let mut now = playing(song("渡口", "阿禾"), 10_500);
    now.player.as_mut().unwrap().app = "cloudmusic.exe".into();
    desk.play(&now);
    assert!(!desk.texts().contains("InfLink"));
    now.place.clock = Clock::Counted;
    desk.play(&now);
    assert!(desk.texts().contains("InfLink-rs"));
}

fn kept(desk: &Desk) -> Option<String> {
    use std::task::{Context, Poll, Waker};
    let caller = fuyu_plugin::api::Caller::of(&std::sync::Arc::from("test-plugin"));
    let get = Get { name: "apple-music-token".into(), plugin: None };
    let mut asked = desk.secrets.get(caller, get);
    match asked.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(secret) => secret.ok().map(|secret| secret.value),
        Poll::Pending => panic!("the secrets wait"),
    }
}

#[test]
fn the_apple_token_goes_to_the_secrets_and_nowhere_else() {
    let mut desk = open(&[]);
    assert!(!desk.texts().contains("Apple Music 令牌"));
    desk.set("lyricsAppleMusic", true);
    desk.fake.fill(&page(), "token", "  made-up-token ");
    assert_eq!(kept(&desk).as_deref(), Some("made-up-token"));
    let texts = desk.texts();
    assert!(texts.contains("令牌已保存") && !texts.contains("made-up-token"));
    assert!(!desk.fake.saved().map(ToString::to_string).unwrap_or_default().contains("made-up-token"));
    desk.fake.fill(&page(), "token", "two words");
    assert_eq!(kept(&desk).as_deref(), Some("made-up-token"));
    assert!(desk.texts().contains("令牌没有保存"));
    desk.fake.fill(&page(), "forget", true);
    assert_eq!(kept(&desk), None);
    assert!(desk.texts().contains("令牌已清除"));
}

#[test]
fn a_huge_song_still_fits_on_the_page() {
    let line = |n: u64| {
        let words: String = (0..20).map(|w| format!("<{:02}:{:02}.{w:02}>啦啦啦", n / 60, n % 60)).collect();
        format!("[{:02}:{:02}.00]{words}\n", n / 60, n % 60)
    };
    let mut desk = Desk::lrclib(&[], &(0..600).map(line).collect::<String>());
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    desk.rested();
    let shown = timed(&mut desk);
    assert_eq!(shown.lines.len(), 600);
    assert!(shown.lines.iter().all(|line| line.words.is_empty()));
}

#[test]
fn pure_music_is_said_in_the_language_of_the_user() {
    let mut desk = Desk::with(&[("lyricsChinese", "on".into())], |_, _, _| {}, |fake| fake.locale("en"));
    let mut track = song("Harbour", "Paper Kites");
    track.track = Some("NCM-5".into());
    desk.web.route("githubusercontent", 404, "");
    desk.web.route("song/lyric/v1", 200, json!({ "code": 200, "pureMusic": true, "lrc": { "lyric": LINES } }));
    desk.play(&playing(track, 0));
    assert_eq!(desk.line().as_deref(), Some("Instrumental"));
}

#[test]
fn the_widget_walks_with_the_song_and_opens_the_page_when_there_is_nothing() {
    let widget = fuyu_plugin::Surface::new(fuyu_plugin::Point::Widget, lyrics::widget::WIDGET);
    let mut desk = Desk::lrclib(&[], LINES);
    desk.fake.show(&widget);
    let Node::Stack(empty) = desk.fake.render(&widget) else { panic!("no words") };
    assert_eq!(empty.name, "没有在放的歌");
    desk.fake.act(&widget, fuyu_plugin::api::UserAct { action: empty.on, ..Default::default() });
    assert_eq!(desk.island.asked(), [Some("main".to_owned())]);
    desk.play(&playing(song("渡口", "阿禾"), 11_000));
    let Node::TimedText(shown) = desk.fake.render(&widget) else { panic!("no lyrics") };
    assert_eq!((shown.lines.len(), shown.lines[0].text.as_str()), (3, "灯塔数着夜里的船"));
    assert!(shown.on_pick.is_empty(), "nothing is jumped to from the widget");
}

#[test]
fn what_is_kept_for_each_player_is_listed_and_can_be_forgotten_while_nothing_plays() {
    let mut desk = open(&[]);
    assert!(!desk.texts().contains("记住的播放器调整"));
    desk.act(&lyrics::Act::Scope, Some("Player".into()));
    desk.act(&lyrics::Act::Shift(true), None);
    let state = desk.fake.saved().cloned().expect("a state");
    let mut again = Desk::with(&[], |_, _, _| {}, |fake| fake.state(state));
    let texts = again.texts();
    assert!(texts.contains("记住的播放器调整") && texts.contains("tape"), "{texts}");
    again.fake.click(&page(), "把 tape 恢复成不调整");
    assert!(!again.texts().contains("记住的播放器调整"));
    assert_eq!(again.fake.plugin().players.get("tape.exe"), 0);
}

#[test]
fn a_remembered_player_is_named_by_its_program() {
    use lyrics::offsets::player_name;
    let names = ["c:\\apps\\tape.exe", "spotifyab.spotifymusic_zpdnekdrzrea0!spotify", "com.apple.music", ".exe"].map(player_name);
    assert_eq!(names, ["tape", "spotify", "com.apple.music", ".exe"]);
}
