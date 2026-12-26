use lyrics::Act;
use lyrics::find::{Site, key_of, order};
use lyrics::online::Query;
use serde_json::json;

use crate::desk::{Desk, playing, song};
use crate::samples::LINES;

fn query(title: &str, track: Option<&str>) -> Query {
    Query { title: title.into(), artist: "x".into(), track: track.map(Into::into), ..Query::default() }
}

#[test]
fn chinese_songs_ask_the_chinese_sources_first() {
    use Site::{Apple, Kugou, Lrclib, Netease, Qq};
    let (han, other) = (query("渡口", None), query("Harbour", None));
    assert_eq!(order(&han, true, false), [Kugou, Qq, Netease, Lrclib]);
    assert_eq!(order(&other, true, false), [Lrclib, Kugou, Qq, Netease]);
    assert_eq!(order(&query("Harbour", Some("NCM-1")), true, false), [Netease, Kugou, Qq, Lrclib]);
    assert_eq!(order(&query("渡口", Some("NCM-1")), false, false), [Lrclib]);
    assert_eq!(order(&han, true, true)[0], Apple);
}

#[test]
fn answers_of_different_settings_are_kept_apart() {
    let (plain, tracked) = (query("渡口", None), query("渡口", Some("NCM-1")));
    let keys = [
        key_of(&plain, false, false),
        key_of(&plain, true, false),
        key_of(&plain, false, true),
        key_of(&plain, true, true),
        key_of(&tracked, true, false),
        key_of(&query("渡口 (Live)", None), false, false),
    ];
    for (at, key) in keys.iter().enumerate() {
        assert!(!keys[..at].contains(key), "{key}");
    }
    assert_eq!(key_of(&tracked, false, false), keys[0]);
}

const TIMED: &str = "[10000,2000](10000,2000,0)逐字的歌词\n";

fn chinese(desk: &Desk, netease: &serde_json::Value) {
    let hash = json!({ "status": 1, "data": { "info": [{ "hash": "h", "songname": "渡口", "singername": "阿禾", "duration": 200 }] } });
    desk.web.route("mobilecdn.kugou.com", 200, hash);
    desk.web.route("lyrics.kugou.com", 200, json!({ "candidates": [] }));
    desk.web.route(
        "c.y.qq.com",
        200,
        json!({ "code": 0, "data": { "song": { "itemlist": [{ "mid": "m", "name": "渡口", "singer": "阿禾" }] } } }),
    );
    desk.web.route("u.y.qq.com", 200, json!({ "req": { "code": 0, "data": { "lyric": "[00:10.00]逐行的歌词\n", "trans": "" } } }));
    desk.web.route(
        "cloudsearch",
        200,
        json!({ "code": 200, "result": { "songs": [{ "id": 9, "name": "渡口", "ar": [{ "name": "阿禾" }], "dt": 200_000 }] } }),
    );
    desk.web.route("song/lyric/v1", 200, netease);
    desk.web.route("githubusercontent", 404, "");
    desk.web.route("lrclib.net/api/get", 200, json!({ "syncedLyrics": LINES }));
}

#[test]
fn timed_words_win_and_the_first_timed_lines_are_kept_for_later() {
    let mut desk = Desk::new(&[]);
    chinese(&desk, &json!({ "code": 200, "yrc": { "lyric": TIMED } }));
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    assert_eq!(desk.line().as_deref(), Some("逐字的歌词"));
    assert!(desk.texts().contains("来源：网易云音乐"));
    let mut lines_only = Desk::new(&[]);
    chinese(&lines_only, &json!({ "code": 200 }));
    lines_only.play(&playing(song("渡口", "阿禾"), 10_500));
    assert_eq!(lines_only.line().as_deref(), Some("逐行的歌词"));
    assert!(lines_only.texts().contains("来源：QQ 音乐"));
}

#[test]
fn a_pure_music_mark_ends_the_search() {
    let mut desk = Desk::new(&[]);
    chinese(&desk, &json!({ "code": 200, "pureMusic": true }));
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    assert_eq!(desk.line().as_deref(), Some("逐行的歌词"), "timed lines found before it are better");
    assert!(!desk.web.hosts().contains(&"lrclib.net".to_owned()));
    let mut silent = Desk::new(&[]);
    chinese(&silent, &json!({ "code": 200, "pureMusic": true }));
    silent.web.route("u.y.qq.com", 200, json!({ "req": { "code": 0, "data": { "lyric": "", "trans": "" } } }));
    silent.play(&playing(song("渡口", "阿禾"), 500));
    assert_eq!(silent.line().as_deref(), Some("纯音乐，请欣赏"));
    silent.play(&playing(song("渡口", "阿禾"), 150_000));
    assert_eq!(silent.line().as_deref(), Some("纯音乐，请欣赏"));
    assert!(!silent.web.hosts().contains(&"lrclib.net".to_owned()));
}

#[test]
fn a_mark_found_by_the_title_alone_does_not_count() {
    let mut desk = Desk::new(&[]);
    let search =
        json!({ "code": 200, "result": { "songs": [{ "id": 9, "name": "半生半醉半愚昧", "ar": [{ "name": "别人" }], "dt": 200_000 }] } });
    for quiet in ["kugou.com", "qq.com"] {
        desk.web.route(quiet, 200, json!({}));
    }
    desk.web.route("cloudsearch", 200, search);
    desk.web.route("song/lyric/v1", 200, json!({ "code": 200, "pureMusic": true }));
    desk.web.route("githubusercontent", 404, "");
    desk.web.route("lrclib.net", 404, "");
    desk.play(&playing(song("半生半醉半愚昧", "泽桐"), 500));
    assert!(desk.web.asked().iter().any(|request| request.url.contains("song/lyric/v1?id=9")));
    assert!(desk.texts().contains("没有找到歌词"));
}

#[test]
fn a_failed_look_is_tried_again_after_5_and_15_seconds() {
    let mut desk = Desk::new(&[("lyricsChinese", "off".into())]);
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    assert!(desk.texts().contains("过几秒会自动再查"));
    assert_eq!((desk.line(), desk.waits()), (None, vec![5_000]));
    desk.after(5_000);
    assert!(desk.texts().contains("过几秒会自动再查"));
    assert_eq!(desk.waits(), [15_000]);
    desk.after(15_000);
    assert!(desk.waits().is_empty());
    assert!(desk.texts().contains("可能是网络不通"));
    assert_eq!(desk.line().as_deref(), Some("渡口 - 阿禾"));
    assert_eq!(desk.fs.file(&cache_file(&desk)), None, "nothing is kept of a failure");
    desk.web.route("lrclib.net/api/get", 200, json!({ "syncedLyrics": "[00:25.00]终于来了\n" }));
    desk.fake.click(&crate::desk::page(), "重新查找");
    assert_eq!(desk.line().as_deref(), Some("终于来了"));
}

fn cache_file(_: &Desk) -> String {
    let query = Query { title: "渡口".into(), artist: "阿禾".into(), duration_ms: 200_000, ..Query::default() };
    format!("data/test-plugin/{}", lyrics::cache::path(&key_of(&query, false, false)))
}

#[test]
fn a_retry_that_works_shows_the_lyrics() {
    let mut desk = Desk::new(&[("lyricsChinese", "off".into())]);
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    desk.web.route("lrclib.net/api/get", 200, json!({ "syncedLyrics": LINES }));
    desk.after(5_000);
    assert_eq!(desk.line().as_deref(), Some("潮水把脚印还给沙滩"));
    assert!(desk.fs.file(&cache_file(&desk)).is_some());
}

#[test]
fn another_song_cancels_the_retry() {
    let mut desk = Desk::new(&[("lyricsChinese", "off".into())]);
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    desk.web.route("lrclib.net", 404, "");
    desk.play(&playing(song("纸船", "阿禾"), 0));
    assert!(desk.waits().is_empty());
    assert!(desk.texts().contains("没有找到歌词"));
}

#[test]
fn a_slow_answer_for_the_song_before_is_dropped() {
    let mut desk = Desk::new(&[("lyricsChinese", "off".into())]);
    desk.act(&Act::Again, None);
    assert!(desk.web.asked().is_empty(), "nothing plays, nothing is looked for");
    desk.web.route("lrclib.net/api/get", 200, json!({ "syncedLyrics": LINES }));
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    let mut longer = song("渡口", "阿禾");
    longer.duration_ms = 300_000;
    desk.web.route("lrclib.net/api/get", 200, json!({ "syncedLyrics": "[00:00.00]另一版\n" }));
    desk.play(&playing(longer, 10_500));
    assert_eq!(desk.line().as_deref(), Some("另一版"));
}

#[test]
fn a_length_that_comes_late_keeps_the_lines_until_better_ones_are_found() {
    let mut desk = Desk::new(&[("lyricsChinese", "off".into())]);
    desk.web.route(
        "lrclib.net/api/search",
        200,
        json!([{ "trackName": "渡口", "artistName": "阿禾", "duration": 200.0, "syncedLyrics": LINES }]),
    );
    let mut unmeasured = song("渡口", "阿禾");
    unmeasured.duration_ms = 0;
    desk.play(&playing(unmeasured, 10_500));
    assert_eq!(desk.line().as_deref(), Some("灯塔数着夜里的船"));
    desk.web.route("lrclib.net/api/search", 500, "");
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    assert_eq!((desk.line().as_deref(), desk.waits()), (Some("灯塔数着夜里的船"), vec![5_000, 3_515]), "the look failed");
    desk.web.route("lrclib.net/api/get", 200, json!({ "syncedLyrics": "[00:10.00]另一版\n" }));
    desk.after(5_000);
    assert_eq!(desk.line().as_deref(), Some("另一版"));
}

#[test]
fn looking_again_by_hand_asks_anew_but_never_loses_what_was_kept() {
    let mut desk = Desk::lrclib(&[], LINES);
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    desk.web.route("lrclib.net/api/get", 200, json!({ "syncedLyrics": "[00:10.00]改好的一版\n" }));
    desk.fake.click(&crate::desk::page(), "重新查找");
    assert_eq!(desk.line().as_deref(), Some("改好的一版"));
    desk.web.route("lrclib.net/api/get", 500, "");
    desk.fake.click(&crate::desk::page(), "重新查找");
    assert_eq!((desk.line().as_deref(), desk.waits().len()), (Some("改好的一版"), 1));
}

#[test]
fn nothing_goes_online_when_the_user_said_no() {
    let mut desk = Desk::new(&[("lyricsOnline", false.into()), ("lyricsAppleMusic", true.into())]);
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    assert!(desk.web.asked().is_empty());
    assert!(desk.texts().contains("还没有歌词来源"));
    desk.web.route("lrclib.net/api/get", 200, json!({ "syncedLyrics": LINES }));
    desk.set("lyricsOnline", true);
    assert!(desk.line().is_some());
}

#[test]
fn chinese_sources_follow_the_language_and_the_old_switch() {
    let asks = |value: Option<serde_json::Value>, locale: &str| {
        let settings: Vec<_> = value.map(|value| ("lyricsChinese", value)).into_iter().collect();
        let mut desk = Desk::with(&settings, |_, _, _| {}, |fake| fake.locale(locale));
        desk.play(&playing(song("渡口", "阿禾"), 0));
        desk.web.hosts().contains(&"mobilecdn.kugou.com".to_owned())
    };
    assert!(asks(None, "zh-CN") && !asks(None, "en"));
    assert!(asks(Some("on".into()), "en") && !asks(Some("off".into()), "zh-CN"));
    assert!(asks(Some(true.into()), "en") && !asks(Some(false.into()), "zh-CN"));
}
