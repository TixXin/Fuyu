use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use fuyu_contracts_media::lyrics::{Line, Word};
use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_system_data::fs::{FakeFs, KnownDirs};
use fuyu_system_data::text::{MAX_TEXTS, Spelling, Text, TextV1, Texts};
use lyrics::Outcome;
use lyrics::find::key_of;
use lyrics::online::Query;
use lyrics::simple::PATIENCE_MS;
use serde_json::{Value, json};

use crate::desk::{Desk, Settings, playing, song};
use crate::samples::{KRC, krc_file};

pub const WRITTEN: &str = "燈塔說過會等風來";
pub const SHOWN: &str = "灯塔说过会等风来";

const PAIRS: [(char, char); 14] = [
    ('燈', '灯'),
    ('說', '说'),
    ('過', '过'),
    ('會', '会'),
    ('風', '风'),
    ('來', '来'),
    ('雲', '云'),
    ('聽', '听'),
    ('見', '见'),
    ('遠', '远'),
    ('東', '东'),
    ('愛', '爱'),
    ('張', '张'),
    ('餘', '余'),
];

#[derive(Default)]
pub struct Table {
    asked: Mutex<Vec<Vec<String>>>,
    broken: AtomicBool,
    short: AtomicBool,
}

impl Table {
    fn asked(&self) -> Vec<Vec<String>> {
        self.asked.lock().unwrap().clone()
    }

    fn turned(text: &str) -> String {
        if text.chars().any(|letter| ('ぁ'..='ヺ').contains(&letter)) {
            return text.to_owned();
        }
        text.chars().map(|letter| PAIRS.iter().find(|(from, _)| *from == letter).map_or(letter, |(_, to)| *to)).collect()
    }
}

impl Text for Table {
    fn pinyin(&self, _: Caller, _: Texts) -> BoxFuture<'_, Result<Vec<Spelling>, Failure>> {
        Box::pin(async { Err(Failure::new("failed", "not in these tests")) })
    }

    fn simplify(&self, _: Caller, request: Texts) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        let mut answer: Vec<String> = request.texts.iter().map(|text| Self::turned(text)).collect();
        self.asked.lock().unwrap().push(request.texts);
        if self.short.load(Ordering::Relaxed) {
            answer.pop();
        }
        let broken = self.broken.load(Ordering::Relaxed);
        Box::pin(async move { if broken { Err(Failure::new("not-ready", "nobody provides it")) } else { Ok(answer) } })
    }

    fn toml(&self, _: Caller, _: String) -> BoxFuture<'_, Result<Option<Value>, Failure>> {
        Box::pin(async { Err(Failure::new("failed", "not in these tests")) })
    }
}

fn desk(settings: Settings<'_>, table: &Arc<Table>, ready: impl FnOnce(&FakeFs)) -> Desk {
    Desk::without_text(settings, |fs, _, _| ready(fs), |fake| fake.serve::<TextV1>(Arc::clone(table) as Arc<dyn Text>))
}

fn lrclib(table: &Arc<Table>, lrc: &str) -> Desk {
    let desk = desk(&[("lyricsChinese", "off".into())], table, |_| {});
    desk.web.route("lrclib.net/api/get", 200, json!({ "syncedLyrics": lrc }));
    desk.web.route("lrclib.net/api/search", 404, "");
    desk
}

fn lines(desk: &Desk) -> Vec<Line> {
    match &desk.fake.plugin().screen.outcome {
        Outcome::Here(words) => words.lines.clone(),
        other => panic!("no lyrics: {other:?}"),
    }
}

fn texts(desk: &Desk) -> Vec<String> {
    lines(desk).into_iter().map(|line| line.text).collect()
}

fn line(text: &str) -> String {
    format!("[00:10.00]{text}\n")
}

#[test]
fn traditional_lyrics_are_shown_simplified_and_kept_as_written() {
    let table = Arc::new(Table::default());
    let mut desk = lrclib(&table, &line(WRITTEN));
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    assert_eq!((desk.line().as_deref(), texts(&desk)), (Some(SHOWN), vec![SHOWN.to_owned()]));
    assert!(desk.waits().iter().all(|millis| *millis != PATIENCE_MS), "nothing is left waiting");
    let query = Query { title: "渡口".into(), artist: "阿禾".into(), duration_ms: 200_000, ..Query::default() };
    let kept = desk.fs.file(&format!("data/test-plugin/{}", lyrics::cache::path(&key_of(&query, false, false)))).unwrap();
    let kept: Value = serde_json::from_slice(&kept).unwrap();
    assert_eq!(kept["found"]["lines"][0]["text"], WRITTEN);
    desk.web.forget();
    desk.play(&playing(song("纸船", "阿禾"), 0));
    desk.web.forget();
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    assert_eq!((desk.line().as_deref(), desk.web.asked().len()), (Some(SHOWN), 0));
}

#[test]
fn timed_words_keep_their_times_and_the_translation_is_turned_too() {
    let table = Arc::new(Table::default());
    let lrc = "[00:10.00]<00:10.00>燈塔 <00:11.00>說過會<00:12.00>\n[00:10.00]聽見風\n";
    let mut desk = lrclib(&table, lrc);
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    let word = |text: &str, from_ms, until_ms| Word::new().with_text(text.into()).with_from_ms(from_ms).with_until_ms(until_ms);
    let shown = &lines(&desk)[0];
    assert_eq!(shown.words, [word("灯塔 ", 10_000, 11_000), word("说过会", 11_000, 12_000)]);
    assert_eq!((shown.text.as_str(), shown.translation.as_str()), ("灯塔 说过会", "听见风"));
}

#[test]
fn a_song_named_in_traditional_or_with_simplified_lyrics_is_left_alone() {
    for (title, artist, text) in
        [("燈塔", "阿禾", WRITTEN), ("渡口", "張小禾", WRITTEN), ("Harbour", "Tape", WRITTEN), ("渡口", "阿禾", "灯塔说风來")]
    {
        let table = Arc::new(Table::default());
        let mut desk = lrclib(&table, &line(text));
        desk.play(&playing(song(title, artist), 10_500));
        assert_eq!((texts(&desk), table.asked().len()), (vec![text.to_owned()], 0), "{title} {artist}");
    }
}

#[test]
fn japanese_lyrics_stay_and_their_translation_is_turned() {
    let table = Arc::new(Table::default());
    let lrc = "[00:10.00]愛の風が遠い\n[00:10.00]愛的風很遠\n[00:12.00]東の雲を見る\n[00:14.00]東風 遠雲\n";
    let mut desk = lrclib(&table, lrc);
    desk.play(&playing(song("夜の港", "阿禾"), 10_500));
    assert_eq!(texts(&desk), ["愛の風が遠い", "東の雲を見る", "東風 遠雲"]);
    assert_eq!(lines(&desk)[0].translation, "爱的风很远");
}

#[test]
fn lyrics_are_shown_as_written_when_nobody_can_turn_them() {
    for (broken, short) in [(true, false), (false, true)] {
        let table = Arc::new(Table { broken: broken.into(), short: short.into(), ..Table::default() });
        let mut desk = lrclib(&table, &line(WRITTEN));
        desk.play(&playing(song("渡口", "阿禾"), 10_500));
        assert_eq!((desk.line().as_deref(), table.asked().len()), (Some(WRITTEN), 1));
        assert!(!desk.texts().contains("没查成"));
    }
}

#[test]
fn a_slow_answer_holds_the_lyrics_up_for_a_second_at_most() {
    let mut desk = Desk::without_text(&[("lyricsChinese", "off".into())], |_, _, _| {}, |fake| fake);
    desk.web.route("lrclib.net/api/get", 200, json!({ "syncedLyrics": line(WRITTEN) }));
    desk.web.route("lrclib.net/api/search", 404, "");
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    assert_eq!((desk.line(), desk.waits()), (None, vec![PATIENCE_MS]));
    desk.after(PATIENCE_MS);
    assert_eq!(desk.line().as_deref(), Some(WRITTEN));
}

#[test]
fn long_lyrics_are_asked_for_in_parts_and_a_repeated_line_once() {
    let table = Arc::new(Table::default());
    let numbered = |at: usize| format!("[{:02}:{:02}.00]燈塔 {at}\n[{:02}:{:02}.50]風來\n", at / 60, at % 60, at / 60, at % 60);
    let mut desk = lrclib(&table, &(0..MAX_TEXTS + 20).map(numbered).collect::<String>());
    desk.play(&playing(song("渡口", "阿禾"), 500));
    let shown = texts(&desk);
    assert_eq!((shown.len(), shown[0].as_str(), shown.last().unwrap().as_str()), (2 * (MAX_TEXTS + 20), "灯塔 0", "风来"));
    assert_eq!(table.asked().iter().map(Vec::len).collect::<Vec<_>>(), [MAX_TEXTS, 21]);
}

fn once_each(table: &Table) {
    let mut asked: Vec<String> = table.asked().concat();
    let all = asked.len();
    asked.sort();
    asked.dedup();
    assert_eq!(asked.len(), all, "nothing is asked twice in one look");
}

#[test]
fn names_match_when_only_one_side_is_traditional() {
    for (title, artist, other, singer) in [("余香", "张小九", "餘香", "張小九"), ("餘香", "張小九", "余香", "张小九")] {
        let table = Arc::new(Table::default());
        let mut desk = desk(&[], &table, |_| {});
        let hash = json!([{ "hash": "h", "songname": other, "singername": singer, "duration": 200 }]);
        desk.web.route("mobilecdn.kugou.com", 200, json!({ "status": 1, "data": { "info": hash } }));
        desk.web.route("lyrics.kugou.com", 200, json!({ "candidates": [] }));
        let mids = json!([{ "mid": "m", "name": other, "singer": singer }]);
        desk.web.route("c.y.qq.com", 200, json!({ "code": 0, "data": { "song": { "itemlist": mids } } }));
        desk.web.route("u.y.qq.com", 200, json!({ "req": { "code": 0, "data": { "lyric": "", "trans": "" } } }));
        let ids = json!([{ "id": 9, "name": other, "ar": [{ "name": singer }], "dt": 200_000 }]);
        desk.web.route("cloudsearch", 200, json!({ "code": 200, "result": { "songs": ids } }));
        desk.web.route("song/lyric/v1", 200, json!({ "code": 200 }));
        desk.web.route("githubusercontent", 404, "");
        desk.web.route("api/get", 404, "");
        let records = json!([{ "trackName": other, "artistName": singer, "duration": 200.0, "syncedLyrics": line("把灯点亮") }]);
        desk.web.route("api/search", 200, records);
        desk.play(&playing(song(title, artist), 10_500));
        assert_eq!(desk.line().as_deref(), Some("把灯点亮"));
        let asked: Vec<String> = desk.web.asked().into_iter().map(|request| request.url).collect();
        for part in ["lyrics.kugou.com/search", "u.y.qq.com", "song/lyric/v1?id=9"] {
            assert!(asked.iter().any(|url| url.contains(part)), "{part} was not reached for {title}");
        }
        once_each(&table);
    }
}

#[test]
fn a_file_named_in_the_other_script_is_found_and_the_same_script_wins() {
    let table = Arc::new(Table::default());
    let folder = [("lyricsFolder", "D:/L".into()), ("lyricsOnline", false.into())];
    let mut desk = desk(&folder, &table, |fs| fs.put("D:/L/餘香.lrc", line("把灯点亮")));
    desk.play(&playing(song("余香", "张小九"), 10_500));
    assert_eq!(desk.line().as_deref(), Some("把灯点亮"));
    once_each(&table);
    desk.fs.put("D:/L/余香.lrc", line("等风来"));
    desk.act(&lyrics::Act::Again, None);
    assert_eq!(desk.line().as_deref(), Some("等风来"));
    desk.fs.put("D:/L/張小九 - 餘香.lrc", line("让云飘过"));
    desk.act(&lyrics::Act::Again, None);
    assert_eq!(desk.line().as_deref(), Some("让云飘过"));
}

#[test]
fn the_kugou_cache_is_matched_across_the_scripts() {
    let table = Arc::new(Table::default());
    let ready = |fs: &FakeFs| {
        fs.set_known(KnownDirs::new().with_home(Some("C:/Users/me".into())));
        let text = KRC.replace("渡口", "餘香").replace("阿禾", "張小九");
        fs.put("C:/KuGou/Lyric/張小九 - 餘香-0123456789abcdef0123456789abcdef-1-2.krc", krc_file(&text));
    };
    let mut desk = desk(&[], &table, ready);
    desk.play(&playing(song("余香", "张小九"), 10_500));
    assert_eq!((desk.line().as_deref(), desk.web.asked().len()), (Some("灯塔数着夜里的船"), 0));
    once_each(&table);
}
