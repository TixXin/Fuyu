use fuyu_system_data::fs::{Entry, Kind};
use lyrics::cache::{MAX_KEPT, MISSING_MS, oldest, path};
use lyrics::find::key_of;
use lyrics::online::Query;
use serde_json::{Value, json};

use crate::desk::{Desk, START, playing, song};
use crate::samples::LINES;

fn file(title: &str) -> String {
    let query = Query { title: title.into(), artist: "阿禾".into(), duration_ms: 200_000, ..Query::default() };
    format!("data/test-plugin/{}", path(&key_of(&query, false, false)))
}

fn played(desk: &mut Desk, title: &str) {
    desk.play(&playing(song(title, "阿禾"), 10_500));
}

#[test]
fn found_lyrics_are_kept_and_read_without_the_network() {
    let mut desk = Desk::lrclib(&[], LINES);
    played(&mut desk, "渡口");
    let kept: Value = serde_json::from_slice(&desk.fs.file(&file("渡口")).unwrap()).unwrap();
    assert_eq!((&kept["fetchedAtMs"], &kept["found"]["source"]), (&json!(START), &json!("lrclib")));
    desk.web.forget();
    played(&mut desk, "纸船");
    played(&mut desk, "渡口");
    assert_eq!(desk.web.asked().len(), 1, "only the other song was asked for");
    assert_eq!(desk.line().as_deref(), Some("灯塔数着夜里的船"));
}

fn missing(fetched_at_ms: u64) -> bool {
    let mut desk = Desk::new(&[("lyricsChinese", "off".into())]);
    desk.web.route("lrclib.net", 404, "");
    played(&mut desk, "渡口");
    let mut kept: Value = serde_json::from_slice(&desk.fs.file(&file("渡口")).unwrap()).unwrap();
    assert_eq!(kept["found"], Value::Null);
    kept["fetchedAtMs"] = json!(fetched_at_ms);
    desk.fs.put(&file("渡口"), kept.to_string());
    played(&mut desk, "纸船");
    desk.web.forget();
    played(&mut desk, "渡口");
    assert!(desk.texts().contains("没有找到歌词"));
    let asked = !desk.web.asked().is_empty();
    desk.web.forget();
    desk.fake.click(&crate::desk::page(), "重新查找");
    assert!(!desk.web.asked().is_empty(), "looking again by hand asks at once");
    asked
}

#[test]
fn a_song_without_lyrics_is_not_asked_for_again_for_a_day() {
    assert!(!missing(START));
    assert!(!missing(START - MISSING_MS + 1));
    assert!(missing(START - MISSING_MS));
    assert!(missing(START + 60_000), "a clock that was ahead does not count");
}

#[test]
fn a_miss_is_not_kept_when_one_source_failed() {
    let mut desk = Desk::new(&[("lyricsChinese", "on".into())]);
    for quiet in ["kugou.com", "qq.com", "lrclib.net"] {
        desk.web.route(quiet, 404, "");
    }
    desk.web.route("lrclib.net/api/search", 200, json!([]));
    played(&mut desk, "渡口");
    let files = |desk: &Desk| {
        let query = Query { title: "渡口".into(), artist: "阿禾".into(), duration_ms: 200_000, ..Query::default() };
        desk.fs.file(&format!("data/test-plugin/{}", path(&key_of(&query, true, false))))
    };
    assert_eq!(files(&desk), None);
}

#[test]
fn a_damaged_or_foreign_cache_file_is_ignored() {
    for damage in ["{", "{\"version\":1,\"key\":\"other\",\"fetchedAtMs\":1,\"found\":null}", "{\"version\":0}"] {
        let mut desk = Desk::lrclib(&[], LINES);
        desk.fs.put(&file("渡口"), damage);
        played(&mut desk, "渡口");
        assert_eq!(desk.line().as_deref(), Some("灯塔数着夜里的船"));
    }
}

fn entry(name: &str, modified_ms: Option<i64>) -> Entry {
    Entry::new(name.into(), Kind::File, 1).with_modified_ms(modified_ms)
}

#[test]
fn the_oldest_files_go_first() {
    let entries = vec![entry("c", Some(3)), entry("a", Some(1)), entry("b", Some(2)), entry("d", None)];
    assert_eq!(oldest(entries.clone(), 2), ["d", "a"]);
    assert!(oldest(entries, MAX_KEPT).is_empty());
}

#[test]
fn at_most_2000_songs_are_kept() {
    let fill = |fs: &fuyu_system_data::fs::FakeFs| {
        for n in 0..MAX_KEPT {
            fs.put(&format!("data/test-plugin/lyrics-cache/0000{n:04}.json"), "{}");
        }
    };
    let mut desk = Desk::with(&[("lyricsChinese", "off".into())], |fs, _, _| fill(fs), |fake| fake);
    desk.web.route("lrclib.net/api/get", 200, json!({ "syncedLyrics": LINES }));
    played(&mut desk, "渡口");
    assert_eq!(desk.fs.file("data/test-plugin/lyrics-cache/00000000.json"), None);
    assert!(desk.fs.file("data/test-plugin/lyrics-cache/00000001.json").is_some());
}
