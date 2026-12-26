mod common;

use common::{sounding, window};
use fuyu_contracts_media::media::Clock as From;
use fuyu_system_sound::media_session::Timeline;
use music::clock::{Clock, Heard};
use music::pick::{Candidate, EXPIRE_MS, Entry, Last, choose, keep_book, reorder};
use music::players::{Custom, Match, is_browser, name, names_process, process_needle, recognize};
use music::sounds::sort_out;
use music::titles::{Parsed, clean, parse};

fn parsed(title: &str, artist: &str) -> Parsed {
    Parsed { title: title.to_owned(), artist: artist.to_owned() }
}

#[test]
fn players_are_named_from_their_windows_and_mac_identifiers() {
    let cases = [
        ("xtMusic.exe", "飞牛音乐"),
        ("fnmusic.exe", "飞牛音乐"),
        ("FeiNiuMusic.exe", "飞牛音乐"),
        ("streammusic.exe", "音流"),
        ("tongzhong.exe", "铜钟"),
        ("Roon.exe", "Roon"),
        ("Swinsian", "Swinsian"),
        ("com.coppertino.VOX", "VOX"),
        ("org.cogx.cog", "Cog"),
        ("com.colliderli.iina", "IINA"),
        ("cloudmusic.exe", "网易云音乐"),
        ("com.netease.163music", "网易云音乐"),
        ("NeteaseMusic", "网易云音乐"),
        ("netease-cloud-music", "网易云音乐"),
        ("com.feiniu.music", "飞牛音乐"),
        ("QQMusic.exe", "QQ音乐"),
        ("com.tencent.QQMusicMac", "QQ音乐"),
        ("KuGou.exe", "酷狗音乐"),
        ("com.kugou.mac.Music", "酷狗音乐"),
        ("kwmusic.exe", "酷我音乐"),
        ("com.soda.music", "汽水音乐"),
        ("汽水音乐", "汽水音乐"),
        ("MiguMusic.exe", "咪咕音乐"),
        ("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Spotify"),
        ("com.spotify.client", "Spotify"),
        ("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App", "Apple Music"),
        ("com.apple.Music", "Apple Music"),
        ("AppleInc.iTunes_nzyj5cx40ttqa!iTunes", "iTunes"),
        ("com.github.th-ch.youtube-music", "YouTube Music"),
        ("YouTube Music Desktop App.exe", "YouTube Music"),
        ("app.ytmd", "YouTube Music"),
        ("Amazon Music.exe", "Amazon Music"),
        ("com.amazon.music", "Amazon Music"),
        ("com.tidal.desktop", "TIDAL"),
        ("com.deezer.deezer-desktop", "Deezer"),
        ("com.qobuz.QobuzDesktop", "Qobuz"),
        ("com.foobar2000.mac", "foobar2000"),
        ("org.videolan.vlc", "VLC"),
        ("PotPlayerMini64.exe", "PotPlayer"),
        ("mpc-hc64.exe", "MPC"),
        ("lx-music-desktop.exe", "洛雪音乐"),
        ("cn.toside.music.desktop", "洛雪音乐"),
        ("com.electron.yesplaymusic", "YesPlayMusic"),
        ("com.listen1.listen1", "Listen 1"),
        ("tv.plex.plexamp", "Plexamp"),
        ("org.clementine-player.clementine", "Clementine"),
        ("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic", "Groove 音乐"),
        ("MSEdge", "Edge"),
        ("com.microsoft.edgemac", "Edge"),
        ("308046B0AF4A39CB", "Firefox"),
        ("com.apple.Safari", "Safari"),
    ];
    for (id, wanted) in cases {
        assert_eq!(name(id, &[], "zh-CN"), wanted, "{id}");
    }
    assert_eq!(name("cloudmusic.exe", &[], "en-US"), "NetEase Cloud Music");
}

#[test]
fn a_word_inside_another_name_is_not_a_player() {
    for (id, wanted) in [
        ("Searchrome.exe", "Searchrome"),
        ("MyRoonTool.exe", "MyRoonTool"),
        ("Archiver.exe", "Archiver"),
        ("cogwheel.exe", "Cogwheel"),
        ("nvlc.exe", "Nvlc"),
        ("com.example.tunes", "Tunes"),
        ("Vendor.Thing_abc!App", "Thing"),
    ] {
        assert_eq!(name(id, &[], "zh-CN"), wanted, "{id}");
    }
    assert!(!is_browser("Archiver.exe"));
    assert!(is_browser("org.chromium.Chromium") && is_browser("msedge.exe") && is_browser("com.google.Chrome"));
}

#[test]
fn other_programs_of_a_company_that_makes_a_player_are_no_player() {
    let others = [
        "com.netease.uuremote",
        r"C:\Program Files\Netease\UURemote\UURemote.exe",
        "com.netease.macmail",
        "com.netease.meeting",
        "com.netease.cc",
        "com.feiniu.photos",
    ];
    for id in others {
        assert_eq!(recognize(id, "", &[]), None, "{id}");
        assert!(!["网易云音乐", "飞牛音乐"].contains(&name(id, &[], "zh-CN").as_str()), "{id}");
    }
    let heard = [sounding("com.netease.uuremote", 7, true)];
    assert!(sort_out(&heard, &[window("UU远程", 7, "UU远程")], &[]).players.is_empty());
}

#[test]
fn a_player_the_user_added_keeps_its_name() {
    let custom = [Custom { id: "mybox.exe".into(), name: "我的盒子".into() }];
    assert_eq!(name(r"D:\Player\MyBox.exe", &custom, "zh-CN"), "我的盒子");
    assert_eq!(recognize("MyBox.exe", "随便什么", &custom), Some(Match::Own));
    assert_eq!(recognize("OtherBox.exe", "随便什么", &custom), None);
}

#[test]
fn a_process_is_the_player_only_when_the_names_agree() {
    assert_eq!(process_needle("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify").as_deref(), Some("spotify"));
    assert_eq!(process_needle("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App").as_deref(), Some("applemusicwin"));
    for nothing in ["Some.App_abc!App", "Vendor.Music_abc!App", "", "ab", "a*b?c"] {
        assert_eq!(process_needle(nothing), None, "{nothing}");
    }
    let apple = "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App";
    assert!(names_process("Spotify.exe", r"C:\Apps\Spotify.exe"));
    assert!(names_process(apple, r"C:\Program Files\WindowsApps\AppleMusic.exe"));
    assert!(names_process("QQMusic.exe", "QQMusicExternal.exe"));
    assert!(!names_process(apple, "ApplicationFrameHost.exe"));
    assert!(!names_process(apple, "WhatsApp.exe"));
    assert!(!names_process("vlc.exe", "nvlc.exe"));
}

#[test]
fn a_page_of_a_web_player_is_told_by_its_title() {
    let found = |title: &str| match recognize("msedge.exe", title, &[]) {
        Some(Match::Page(known)) => known.needles[0],
        _ => "",
    };
    assert_eq!(found("雨伞 - 纸船乐队 - 飞牛音乐 - Personal - Microsoft Edge"), "xtmusic");
    assert_eq!(found("GitHub - Microsoft Edge"), "");
    assert_eq!(found("怎么下载飞牛音乐的歌 - 某论坛 - Microsoft Edge"), "");
}

#[test]
fn the_song_is_read_from_the_window_title() {
    let song = Some(parsed("雨伞", "纸船乐队"));
    for (title, id, player) in [
        ("雨伞 - 纸船乐队 - 飞牛音乐", "xtMusic.exe", "飞牛音乐"),
        ("雨伞 - 纸船乐队 - 飞牛音乐 - Personal - Microsoft Edge", "xtmusic", "飞牛音乐"),
        ("▶ 雨伞 - 纸船乐队 - xtMusic", "xtMusic.exe", "飞牛音乐"),
        ("飞牛音乐 - 雨伞 - 纸船乐队", "xtMusic.exe", "飞牛音乐"),
        ("01. 纸船乐队 - 雨伞 [foobar2000 v2.1.5]", "foobar2000.exe", "foobar2000"),
        ("2. 纸船乐队 - 雨伞 - AIMP", "AIMP.exe", "AIMP"),
    ] {
        assert_eq!(parse(title, id, player), song, "{title}");
    }
    for (title, id, player) in [
        ("飞牛音乐", "xtMusic.exe", "飞牛音乐"),
        ("xtMusic", "xtMusic.exe", "飞牛音乐"),
        ("foobar2000 v2.1.5", "foobar2000.exe", "foobar2000"),
        ("未在播放", "xtMusic.exe", "飞牛音乐"),
        ("", "xtMusic.exe", "飞牛音乐"),
    ] {
        assert_eq!(parse(title, id, player), None, "{title}");
    }
    assert_eq!(parse("只有歌名", "x.exe", "X"), Some(parsed("只有歌名", "")));
}

#[test]
fn a_title_with_everything_in_it_is_split() {
    assert_eq!(clean("雨伞 - 纸船乐队 - 飞牛音乐", "", "xtMusic.exe", "飞牛音乐"), parsed("雨伞", "纸船乐队"));
    assert_eq!(clean("雨伞 - 飞牛音乐", "纸船乐队", "xtMusic.exe", "飞牛音乐"), parsed("雨伞", "纸船乐队"));
    assert_eq!(clean("  ", "纸船乐队", "x.exe", "X"), parsed("", "纸船乐队"));
}

#[test]
fn apple_music_puts_the_album_behind_the_artist() {
    let apple = |artist: &str| clean("雨伞", artist, "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App", "Apple Music").artist;
    assert_eq!(apple("纸船乐队 — 雨天集"), "纸船乐队");
    assert_eq!(apple("Paper Boats – Rain (Deluxe)"), "Paper Boats");
    assert_eq!(apple("A - B"), "A - B");
    assert_eq!(apple("Jo—An"), "Jo—An");
    assert_eq!(clean("雨伞", "纸船乐队 — 雨天集", "cloudmusic.exe", "网易云音乐").artist, "纸船乐队 — 雨天集");
}

fn one<'a>(app: &'a str, playing: bool) -> Candidate<'a> {
    Candidate { id: app, app, playing }
}

fn book(apps: &[&str]) -> Vec<Entry> {
    apps.iter().map(|app| Entry { app: (*app).to_owned(), file: (*app).to_owned(), seen_ms: 0 }).collect()
}

#[test]
fn the_player_is_chosen_in_order() {
    let last = |app: &str| Last { id: app.to_owned(), app: app.to_owned() };
    let there = [one("a", true), one("b", true), one("c", false)];
    assert_eq!(choose(&there, &book(&["c", "b", "a"]), None), Some(1), "the first of the list that plays");
    assert_eq!(choose(&there, &book(&["c"]), Some(&last("c"))), Some(0), "then any that plays");
    let quiet = [one("a", false), one("b", false), one("c", false)];
    assert_eq!(choose(&quiet, &book(&["b"]), Some(&last("c"))), Some(2), "then the last one that played");
    assert_eq!(choose(&quiet, &book(&["x", "b"]), Some(&last("gone"))), Some(1), "then the first of the list that is there");
    assert_eq!(choose(&quiet, &[], None), Some(0));
    assert_eq!(choose(&[], &book(&["a"]), Some(&last("a"))), None);
}

#[test]
fn the_list_of_players_forgets_after_sixty_days_and_sorts() {
    let mut players = book(&["old", "mine", "here"]);
    keep_book(&mut players, &[one("here", false), one("New.exe", true)], |app| app == "mine", EXPIRE_MS + 1);
    let apps = |players: &[Entry]| players.iter().map(|entry| entry.app.clone()).collect::<Vec<_>>();
    assert_eq!(apps(&players), ["mine", "here", "new.exe"]);
    assert_eq!(players[2].file, "New.exe");
    reorder(&mut players, "new.exe", Some("mine"));
    assert_eq!(apps(&players), ["new.exe", "mine", "here"]);
    reorder(&mut players, "new.exe", None);
    assert_eq!(apps(&players), ["mine", "here", "new.exe"]);
}

fn line(position_ms: u64, at_ms: i64, rate: f64) -> Option<Timeline> {
    Some(Timeline::new().with_position_ms(position_ms).with_at_ms(at_ms).with_duration_ms(200_000).with_rate(rate))
}

fn hear(clock: &mut Clock, song: &str, timeline: Option<Timeline>, playing: bool, now: u64) {
    clock.hear(Heard { song, timeline, playing, held: false }, now);
}

fn at(clock: &Clock, playing: bool, now: u64) -> u64 {
    clock.place(now).at(now as i64, playing, 200_000)
}

#[test]
fn a_small_step_back_is_ignored_and_a_large_one_is_a_jump() {
    let mut clock = Clock::default();
    hear(&mut clock, "s", line(10_000, 1_000, 1.0), true, 1_000);
    assert_eq!(at(&clock, true, 6_000), 15_000);
    hear(&mut clock, "s", line(14_000, 6_000, 1.0), true, 6_000);
    assert_eq!(at(&clock, true, 6_000), 15_000);
    hear(&mut clock, "s", line(3_000, 7_000, 1.0), true, 7_000);
    assert_eq!(at(&clock, true, 7_000), 3_000);
}

#[test]
fn a_pause_without_a_new_position_stops_where_the_song_is() {
    let mut clock = Clock::default();
    hear(&mut clock, "s", line(10_000, 1_000, 1.0), true, 1_000);
    hear(&mut clock, "s", line(10_000, 1_000, 1.0), false, 9_000);
    assert_eq!(at(&clock, false, 60_000), 18_000);
}

#[test]
fn another_speed_first_settles_what_was_played_at_the_old_one() {
    let mut clock = Clock::default();
    hear(&mut clock, "s", line(0, 1_000, 2.0), true, 1_000);
    hear(&mut clock, "s", line(0, 1_000, 1.0), true, 11_000);
    assert_eq!(at(&clock, true, 11_000), 20_000);
    assert_eq!(at(&clock, true, 12_000), 21_000);
    hear(&mut clock, "s", line(0, 1_000, 0.0), true, 12_000);
    assert_eq!(clock.place(12_000).rate, 1.0, "a speed of nothing is not believed");
}

#[test]
fn an_old_position_does_not_pull_a_jump_back() {
    let mut clock = Clock::default();
    hear(&mut clock, "s", line(10_000, 1_000, 1.0), true, 1_000);
    clock.seek(100_000, 2_000);
    hear(&mut clock, "s", line(11_500, 2_500, 1.0), true, 2_500);
    assert_eq!(at(&clock, true, 3_000), 101_000);
    assert_eq!(at(&clock, true, 4_100), 13_100, "after two seconds the player is believed");
    clock.seek(100_000, 5_000);
    hear(&mut clock, "s", line(99_500, 5_400, 1.0), true, 5_400);
    assert_eq!(at(&clock, true, 5_400), 99_500, "a position near the target is the real one");
}

#[test]
fn a_player_without_a_position_is_counted() {
    let mut clock = Clock::default();
    hear(&mut clock, "s", None, true, 1_000);
    assert_eq!(clock.place(1_000).clock, From::Counted);
    assert!(!clock.place(1_000).from_start, "the song may have begun long before");
    hear(&mut clock, "s", None, false, 5_000);
    hear(&mut clock, "s", None, true, 9_000);
    assert_eq!(at(&clock, true, 10_000), 5_000);
    hear(&mut clock, "t", None, true, 12_000);
    assert_eq!((at(&clock, true, 13_000), clock.place(13_000).from_start), (1_000, true));
    clock.align(50_000, 14_000);
    assert_eq!(at(&clock, true, 15_000), 51_000);
    hear(&mut clock, "t", line(60_000, 16_000, 1.0), true, 16_000);
    assert_eq!((at(&clock, true, 16_000), clock.place(16_000).clock), (60_000, From::Player));
}

#[test]
fn programs_with_sound_are_sorted_into_players_and_others() {
    let windows = [
        window("xtMusic.exe", 7, "xtMusic"),
        window("xtMusic.exe", 7, "雨伞 - 纸船乐队 - 飞牛音乐"),
        window("game.exe", 8, "某个游戏"),
        window("chrome.exe", 9, "灯塔 - 纸船乐队 - 飞牛音乐 - Google Chrome"),
    ];
    let heard = [
        sounding("xtMusic.exe", 7, true),
        sounding("svchost.exe", 1, true),
        sounding("game.exe", 8, false),
        sounding("chrome.exe", 9, false),
        sounding("firefox.exe", 10, false),
    ];
    let found = sort_out(&heard, &windows, &[]);
    let players: Vec<_> = found.players.iter().map(|one| (one.app.as_str(), one.window.as_str(), one.audible)).collect();
    assert_eq!(players[0], ("xtMusic.exe", "雨伞 - 纸船乐队 - 飞牛音乐", true));
    assert_eq!(players[1].0, "xtmusic");
    assert_eq!(found.unknown, ["game.exe"]);
    assert!(!found.unclear);
    assert!(sort_out(&[sounding("game.exe", 8, true)], &windows, &[]).unclear);
}

#[test]
fn windows_out_of_sight_do_not_take_the_songs_place_and_still_name_it() {
    let heard = [sounding("xtMusic.exe", 7, true)];
    let mut away = window("xtMusic.exe", 7, "");
    away.minimized = true;
    let near = window("xtMusic.exe", 7, "雨伞 - 纸船乐队 - 飞牛音乐");
    let found = sort_out(&heard, &[near, away.clone(), window("xtMusic.exe", 7, "")], &[]);
    assert_eq!(found.players[0].window, "雨伞 - 纸船乐队 - 飞牛音乐");
    away.title = "灯塔 - 纸船乐队 - 飞牛音乐".to_owned();
    let found = sort_out(&heard, &[away], &[]);
    assert_eq!(found.players[0].window, "灯塔 - 纸船乐队 - 飞牛音乐");
}
