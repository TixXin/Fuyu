use lyrics::format::lrc;
use lyrics::online::lrclib::{Record, best_match};
use lyrics::online::{Query, amll, apple, encoded, kugou, netease, qq};
use lyrics::simple::Names;
use serde_json::{Value, json};

use crate::desk::{Desk, playing, song};
use crate::samples::{KRC, LINES, krc_download, qrc_hex, shown};

fn query(title: &str, artist: &str, duration_ms: i64) -> Query {
    Query { title: title.into(), artist: artist.into(), duration_ms, ..Query::default() }
}

fn record(track: &str, artist: &str, seconds: f64, lyrics: Option<&str>) -> Record {
    Record { track_name: track.into(), artist_name: artist.into(), duration: seconds, synced_lyrics: lyrics.map(Into::into) }
}

#[test]
fn lrclib_records_must_be_the_same_track() {
    let records = [
        record("渡口", "别人", 269.0, Some("cover")),
        record("渡口 (Live)", "阿禾", 300.0, Some("live")),
        record("渡口", "阿禾", 271.0, Some("near")),
        record("渡口", "阿禾", 269.5, Some("closest")),
        record("渡口", "阿禾", 269.0, None),
    ];
    assert_eq!(best_match(&records, &query("渡口", "阿禾", 269_000), &Names::default(), false), Some("closest"));
    assert_eq!(best_match(&records, &query("纸船", "阿禾", 269_000), &Names::default(), false), None);
    assert_eq!(best_match(&records, &query("渡口", "阿禾", 200_000), &Names::default(), false), None);
}

#[test]
fn a_track_named_in_simplified_prefers_simplified_lyrics() {
    let records =
        [record("余香", "张小九", 230.0, Some("把燈點亮 等風來 讓雲飄過")), record("余香", "张小九", 232.0, Some("把灯点亮 等风来"))];
    for duration in [0, 230_000] {
        assert_eq!(best_match(&records, &query("余香", "张小九", duration), &Names::default(), false), Some("把灯点亮 等风来"));
    }
    assert!(best_match(&records[..1], &query("余香", "张小九", 0), &Names::default(), false).is_some());
}

#[test]
fn netease_songs_are_ranked_and_named_by_id() {
    let search = json!({ "code": 200, "result": { "songs": [
        { "id": 1, "name": "余香 (女声版)", "artists": [{ "name": "小匆匆" }], "duration": 244_000 },
        { "id": 2, "name": "余香", "artists": [{ "name": "张小九" }, { "name": "远Z" }], "duration": 228_816 },
        { "id": 3, "name": "余香", "ar": [{ "name": "张小九" }], "dt": 246_019 },
    ] } });
    assert_eq!(netease::ranked_songs(&search, &query("余香", "张小九", 246_000), &Names::default(), false), [3]);
    assert_eq!(netease::ranked_songs(&search, &query("余香", "张小九", 0), &Names::default(), false), [2, 3]);
    assert!(netease::ranked_songs(&search, &query("纸船", "阿禾", 0), &Names::default(), false).is_empty());
    assert_eq!(netease::track_id(Some("NCM-487885426")), Some(487_885_426));
    assert_eq!([Some("QQ-123"), Some("NCM-x"), None].map(netease::track_id), [None; 3]);
    let fallback = json!({ "result": { "songs": [
        { "id": 21, "name": "半生半醉半愚昧", "ar": [{ "name": "DJ大大怪" }], "dt": 201_090 },
        { "id": 22, "name": "半生半醉半愚昧", "ar": [{ "name": "DJ大大怪" }], "dt": 182_695 },
    ] } });
    assert_eq!(netease::ranked_songs(&fallback, &query("半生半醉半愚昧", "泽桐", 184_000), &Names::default(), true), [22]);
    assert!(netease::check(&json!({ "code": 200 })).is_ok() && netease::check(&json!({})).is_ok());
    assert!(netease::check(&json!({ "code": 406, "msg": "操作频繁" })).is_err());
}

#[test]
fn netease_prefers_timed_words_and_its_own_translation() {
    let mut answer = json!({
        "yrc": { "lyric": "{\"t\":0}\n[17518,1500](17518,300,0)Oh (17818,400,0)the (18218,800,0)cat\n" },
        "ytlrc": { "lyric": "[00:17.518]哦 猫来了\n" },
        "lrc": { "lyric": "[00:00.000] 作词 : 阿禾\n[00:17.518]Oh the cat\n[00:22.000]on the roof\n" },
        "tlyric": { "lyric": "[00:17.520]逐行翻译\n" },
    });
    let lines = |answer: &Value| shown(&netease::words_of(answer, "Roof").unwrap().lines);
    assert_eq!(lines(&answer), ["17518-19018 Oh the cat <17518-17818 Oh > <17818-18218 the > <18218-19018 cat> | 哦 猫来了"]);
    answer["ytlrc"]["lyric"] = json!("");
    assert!(lines(&answer)[0].ends_with("| 逐行翻译"));
    answer["yrc"]["lyric"] = json!("[0,20](x,1,0)a");
    assert_eq!(lines(&answer), ["17518 Oh the cat | 逐行翻译", "22000 on the roof"]);
    assert_eq!(netease::words_of(&json!({ "lrc": { "lyric": "[00:00.00] 作词 : x\n" } }), "A"), None);
    answer["pureMusic"] = json!(true);
    assert!(netease::words_of(&answer, "Roof").unwrap().is_pure_music());
}

#[test]
fn kugou_songs_are_ranked_and_refusals_seen() {
    assert!(kugou::check(&json!({ "status": 1, "errcode": 0 })).is_ok());
    assert!(kugou::check(&json!({ "status": 0, "errcode": 1001 })).is_err());
    let search = json!({ "data": { "info": [
        { "hash": "dj", "songname": "半生半醉半愚昧", "singername": "DJ鬼鬼于航", "duration": 183 },
        { "hash": "child", "songname": "半生半醉半愚昧 (童声版)", "singername": "江小六", "duration": 176 },
        { "hash": "plain", "songname": "半生半醉半愚昧", "singername": "张小健", "duration": 183 },
    ] } });
    assert!(kugou::ranked_songs(&search, &query("半生半醉半愚昧", "泽桐", 184_000), &Names::default(), false).is_empty());
    let by_title = kugou::ranked_songs(&search, &query("半生半醉半愚昧", "泽桐", 184_000), &Names::default(), true);
    assert_eq!(by_title, [("plain".to_owned(), 183_000), ("dj".to_owned(), 183_000)]);
}

#[test]
fn qq_songs_come_from_either_list_and_bad_ids_are_left_out() {
    let search = json!({ "data": { "song": { "list": [
        { "songmid": "cover", "songname": "渡口", "singer": [{ "name": "翻唱者" }], "interval": 269 },
        { "songmid": "001abc", "songname": "渡口", "singer": [{ "name": "阿禾" }], "interval": 269 },
        { "songmid": "bad&mid", "songname": "渡口", "singer": [{ "name": "阿禾" }], "interval": 269 },
    ] } } });
    assert_eq!(qq::ranked_songs(&search, &query("渡口", "阿禾", 269_500), &Names::default(), false), ["001abc"]);
    assert!(qq::ranked_songs(&json!({}), &query("渡口", "阿禾", 0), &Names::default(), false).is_empty());
    let smartbox = json!({ "code": 0, "data": { "song": { "itemlist": [{ "mid": "002B0", "name": "渡口", "singer": "阿禾" }] } } });
    assert_eq!(qq::ranked_songs(&smartbox, &query("渡口", "阿禾", 140_000), &Names::default(), false), ["002B0"]);
    assert!(qq::check(&smartbox).is_ok() && qq::check(&json!({ "code": 2001 })).is_err());
}

#[test]
fn qq_lyrics_open_whether_encrypted_or_not() {
    let qrc = "<QrcInfos><Lyric_1 LyricContent=\"[1000,1200]灯塔(1000,600)数着(1600,600)\n[3000,900]夜里的船(3000,900)\"/></QrcInfos>";
    let trans = "[00:01.00]the lighthouse counts\n[00:03.00]//\n";
    let expected =
        ["1000-2200 灯塔数着 <1000-1600 灯塔> <1600-2200 数着> | the lighthouse counts", "3000-3900 夜里的船 <3000-3900 夜里的船>"];
    for data in [json!({ "lyric": qrc, "trans": trans }), json!({ "lyric": qrc_hex(qrc), "trans": qrc_hex(trans) })] {
        assert_eq!(shown(&qq::words_of(&data, "渡口").unwrap().lines), expected);
    }
    assert_eq!(qq::words_of(&json!({ "lyric": LINES }), "渡口").unwrap(), lrc::read(LINES, "").unwrap());
    for lyric in ["not hex", ""] {
        assert_eq!(qq::words_of(&json!({ "lyric": lyric }), "渡口"), None);
    }
}

#[test]
fn addresses_are_written_safely() {
    assert_eq!(encoded("晴 a&b+c/~"), "%E6%99%B4%20a%26b%2Bc%2F~");
    let _ = amll::fetch;
}

#[test]
fn apple_is_read_from_its_page() {
    let html = r#"<script src="/assets/index"></script><script type="module" src="/assets/index~a1b2.js"></script>"#;
    assert_eq!(apple::script_url(html).as_deref(), Some("https://music.apple.com/assets/index~a1b2.js"));
    assert_eq!(apple::developer_token(r#"x="eyJbad";y="eyJhbGc.eyJpc3M.sig-_1""#).as_deref(), Some("eyJhbGc.eyJpc3M.sig-_1"));
    assert!(apple::plays("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App") && apple::plays("com.apple.Music"));
    assert!(!apple::plays("cloudmusic.exe") && !apple::plays(""));
}

fn apple_song(id: &str, name: &str, ms: i64, has_lyrics: Option<bool>) -> Value {
    let mut about = json!({ "name": name, "artistName": "阿禾", "durationInMillis": ms });
    if let Some(has_lyrics) = has_lyrics {
        about["hasLyrics"] = json!(has_lyrics);
    }
    json!({ "id": id, "attributes": about })
}

#[test]
fn apple_picks_the_same_song_with_lyrics_and_the_closest_length() {
    let results = |songs: Vec<Value>| json!({ "results": { "songs": { "data": songs } } });
    let found = results(vec![
        apple_song("1", "渡口", 269_000, Some(false)),
        apple_song("2", "渡口", 271_000, Some(true)),
        apple_song("3", "渡口", 270_000, None),
        apple_song("4", "纸船", 269_000, Some(true)),
        apple_song("5/..", "渡口", 269_500, Some(true)),
    ]);
    assert_eq!(apple::best_song(&found, &query("渡口", "阿禾", 269_500), &Names::default()).as_deref(), Some("3"));
    let instrumental = results(vec![apple_song("5", "渡口", 269_000, Some(false))]);
    assert_eq!(apple::best_song(&instrumental, &query("渡口", "阿禾", 269_000), &Names::default()).as_deref(), Some("5"));
    assert_eq!(apple::best_song(&json!({}), &query("渡口", "阿禾", 0), &Names::default()), None);
}

const TTML: &str = r#"<tt><body><div><p begin="00:10.000" end="00:12.000"><span begin="00:10.000" end="00:11.000">灯塔</span><span begin="00:11.000" end="00:12.000">数着船</span></p></div></body></tt>"#;

#[test]
fn apple_lyrics_are_found_wherever_the_answer_has_them() {
    let direct = json!({ "data": [{ "attributes": { "ttml": TTML } }] });
    let related = json!({ "data": [{ "attributes": {}, "relationships": { "lyrics": { "data": [{ "attributes": { "ttmlLocalizations": { "zh": { "ttml": TTML } } } }] } } }] });
    let found = apple::words_of(&direct).unwrap();
    assert!(found.has_words());
    assert_eq!(apple::words_of(&related), Some(found));
    assert_eq!(apple::words_of(&json!({ "data": [] })), None);
}

fn urls(desk: &Desk) -> Vec<String> {
    desk.web.asked().into_iter().map(|request| request.url).collect()
}

#[test]
fn kugou_is_asked_step_by_step() {
    let mut desk = Desk::new(&[]);
    desk.web.route(
        "mobilecdn.kugou.com",
        200,
        json!({ "status": 1, "data": { "info": [{ "hash": "h1", "songname": "渡口", "singername": "阿禾", "duration": 200 }] } }),
    );
    desk.web.route("lyrics.kugou.com/search", 200, json!({ "candidates": [{ "id": "77", "accesskey": "KEY" }] }));
    desk.web.route("lyrics.kugou.com/download", 200, json!({ "content": krc_download(KRC) }));
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    assert_eq!(desk.line().as_deref(), Some("灯塔数着夜里的船"));
    let expected = [
        "http://mobilecdn.kugou.com/api/v3/search/song?format=json&keyword=%E6%B8%A1%E5%8F%A3%20%E9%98%BF%E7%A6%BE&page=1&pagesize=20",
        "https://lyrics.kugou.com/search?ver=1&man=yes&client=pc&hash=h1&duration=200000",
        "https://lyrics.kugou.com/download?ver=1&client=pc&id=77&accesskey=KEY&fmt=krc&charset=utf8",
    ];
    assert_eq!(urls(&desk), expected);
}

#[test]
fn qq_is_asked_for_encrypted_lyrics_with_its_page_as_referer() {
    let mut desk = Desk::new(&[]);
    desk.web.route("mobilecdn.kugou.com", 200, json!({ "status": 1, "data": { "info": [] } }));
    desk.web.route(
        "c.y.qq.com",
        200,
        json!({ "code": 0, "data": { "song": { "itemlist": [{ "mid": "002B0", "name": "渡口", "singer": "阿禾" }] } } }),
    );
    let lyric = qrc_hex("[10000,1200]灯塔(10000,600)数着(10600,600)");
    desk.web.route("u.y.qq.com", 200, json!({ "code": 0, "req": { "code": 0, "data": { "lyric": lyric, "trans": "" } } }));
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    assert_eq!(desk.line().as_deref(), Some("灯塔数着"));
    let asked = desk.web.asked();
    let last = asked.last().unwrap();
    assert!(
        last.url.starts_with("https://u.y.qq.com/cgi-bin/musicu.fcg?data=%7B") && last.url.contains("%22songMid%22%3A%22002B0%22"),
        "{}",
        last.url
    );
    assert!(last.headers.contains(&("Referer".into(), "https://y.qq.com/".into())));
    assert_eq!(last.total_timeout_ms, 8_000);
}

#[test]
fn netease_is_asked_by_id_together_with_amll() {
    let mut desk = Desk::new(&[]);
    desk.web.route("raw.githubusercontent.com", 200, TTML);
    desk.web.route("music.163.com/api/song/lyric/v1", 200, json!({ "code": 200, "lrc": { "lyric": LINES } }));
    let mut track = song("渡口", "阿禾");
    track.track = Some("NCM-42".into());
    desk.play(&playing(track, 10_500));
    assert_eq!(desk.line().as_deref(), Some("灯塔数着船"));
    let mut asked = urls(&desk);
    asked.sort();
    assert_eq!(asked[0], "https://music.163.com/api/song/lyric/v1?id=42&lv=-1&kv=-1&tv=-1&yv=-1&ytv=-1&yrv=-1");
    assert_eq!(asked[1], "https://raw.githubusercontent.com/amll-dev/amll-ttml-db/main/ncm-lyrics/42.ttml");
}

#[test]
fn netease_falls_back_to_its_older_addresses() {
    let mut desk = Desk::new(&[]);
    for quiet in ["kugou.com", "qq.com"] {
        desk.web.route(quiet, 200, json!({}));
    }
    desk.web.route("cloudsearch/pc", 200, json!({ "code": 406 }));
    desk.web.route(
        "search/get/web",
        200,
        json!({ "code": 200, "result": { "songs": [{ "id": 9, "name": "渡口", "artists": [{ "name": "阿禾" }], "duration": 200_000 }] } }),
    );
    desk.web.route("song/lyric/v1", 500, "");
    desk.web.route("song/lyric?", 200, json!({ "code": 200, "lrc": { "lyric": LINES } }));
    desk.web.route("lrclib.net", 404, "");
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    assert_eq!(desk.line().as_deref(), Some("灯塔数着夜里的船"));
    assert!(urls(&desk).contains(&"https://music.163.com/api/song/lyric?id=9&lv=-1&kv=-1&tv=-1".to_owned()));
}

#[test]
fn lrclib_is_asked_exactly_then_searched() {
    let mut desk = Desk::new(&[("lyricsChinese", "off".into())]);
    desk.web.route("api/get", 404, "");
    desk.web.route("api/search", 200, json!([{ "trackName": "渡口", "artistName": "阿禾", "duration": 201.0, "syncedLyrics": LINES }]));
    let mut track = song("渡口", "阿禾");
    (track.album, track.duration_ms) = ("河".into(), 200_600);
    desk.play(&playing(track, 10_500));
    assert_eq!(desk.line().as_deref(), Some("灯塔数着夜里的船"));
    let expected = [
        "https://lrclib.net/api/get?track_name=%E6%B8%A1%E5%8F%A3&artist_name=%E9%98%BF%E7%A6%BE&album_name=%E6%B2%B3&duration=201",
        "https://lrclib.net/api/search?track_name=%E6%B8%A1%E5%8F%A3&artist_name=%E9%98%BF%E7%A6%BE",
    ];
    assert_eq!(urls(&desk), expected);
    let named = desk.web.asked()[0].headers[0].1.clone();
    assert!(named.starts_with("Fuyu/") && named.ends_with("(https://github.com/TixXin/fuyu)"), "{named}");
}

fn apple_desk() -> Desk {
    let desk =
        Desk::with(&[("lyricsAppleMusic", true.into())], |_, _, secrets| secrets.put("test-plugin", apple::TOKEN, "made-up"), |fake| fake);
    desk.web.route("music.apple.com/us/browse", 200, r#"<script src="/assets/index~1.js">"#);
    desk.web.route("assets/index~1.js", 200, r#"t="eyJa.eyJb.c""#);
    desk.web.route("me/storefront", 200, json!({ "data": [{ "attributes": { "storefront": "us", "defaultLanguageTag": "en-US" } }] }));
    desk.web.route("/search?term=", 200, json!({ "results": { "songs": { "data": [apple_song("42", "渡口", 200_000, None)] } } }));
    desk.web.route("syllable-lyrics?l=", 404, "");
    desk.web.route("songs/42?include", 200, json!({ "data": [{ "attributes": { "ttml": TTML } }] }));
    desk
}

#[test]
fn apple_is_asked_first_while_its_own_player_plays() {
    let mut desk = apple_desk();
    let mut now = playing(song("渡口", "阿禾"), 10_500);
    now.player.as_mut().unwrap().app = "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App".into();
    desk.play(&now);
    assert_eq!(desk.line().as_deref(), Some("灯塔数着船"));
    let asked = desk.web.asked();
    assert!(asked.iter().all(|request| request.url.contains("music.apple.com")));
    let searched = asked.iter().find(|request| request.url.contains("/search?")).unwrap();
    assert!(searched.secret_headers.is_empty());
    let last = asked.last().unwrap();
    assert!(last.headers.contains(&("Authorization".into(), "Bearer eyJa.eyJb.c".into())));
    let secrets: Vec<_> =
        last.secret_headers.iter().map(|secret| (secret.name.as_str(), secret.secret.as_str(), secret.host.as_str())).collect();
    assert_eq!(
        secrets,
        [("media-user-token", apple::TOKEN, "amp-api.music.apple.com"), ("Cookie", apple::TOKEN, "amp-api.music.apple.com")]
    );
    assert!(!format!("{asked:?}").contains("made-up"), "the token itself never passes through the plugin");
}

#[test]
fn apple_is_left_alone_for_other_players_or_without_a_token() {
    let mut desk = apple_desk();
    desk.play(&playing(song("渡口", "阿禾"), 10_500));
    assert!(!desk.web.hosts().iter().any(|host| host.contains("apple.com")));
    let mut bare = Desk::new(&[("lyricsAppleMusic", true.into())]);
    let mut now = playing(song("渡口", "阿禾"), 10_500);
    now.player.as_mut().unwrap().app = "com.apple.Music".into();
    bare.play(&now);
    assert!(!bare.web.hosts().iter().any(|host| host.contains("apple.com")));
}

#[test]
fn an_old_apple_page_token_is_fetched_again() {
    let mut desk = apple_desk();
    desk.web.route("me/storefront", 401, "");
    let mut now = playing(song("渡口", "阿禾"), 10_500);
    now.player.as_mut().unwrap().app = "com.apple.Music".into();
    desk.play(&now);
    desk.web.forget();
    now.song = Some(song("纸船", "阿禾"));
    desk.play(&now);
    assert_eq!(desk.web.asked()[0].url, "https://music.apple.com/us/browse");
}
