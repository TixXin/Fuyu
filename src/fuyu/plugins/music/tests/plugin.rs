mod common;

use std::collections::BTreeMap;

use common::{NOW, World, act, all, has, page, ring, session, sounding, title, untimed, waits, window};
use fuyu_plugin::Plugin;
use fuyu_plugin::api::Closed;
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::view::{Amount, IconSource, Level, Node, Runs};
use fuyu_system_base::blob::{Blob, Id};
use fuyu_system_desktop::apps::App;
use fuyu_system_desktop::windows::{Window, WindowsV1};
use fuyu_system_sound::media_session::{Can, Done, Key, MediaSessionV1, Playback, Sessions, Timeline};
use music::{ADD, Act, Music, PLAYERS, PLAYING, SONG};
use serde_json::json;

const A: &str = "cloudmusic.exe";
const B: &str = "Spotify.exe";

fn json_of(node: &Node) -> String {
    serde_json::to_string(node).unwrap()
}

fn held(world: &World, blob: u64) -> bool {
    use std::task::{Context, Poll, Waker};
    let caller = fuyu_plugin::api::Caller::of(&std::sync::Arc::from(common::OWN));
    let mut size = world.blob.size(caller, Id { id: blob });
    matches!(size.as_mut().poll(&mut Context::from_waker(Waker::noop())), Poll::Ready(Ok(_)))
}

#[test]
fn an_empty_page_says_so_in_both_languages() {
    assert_texts(Music::TEXT);
    let world = World::default();
    let mut fake = world.start(vec![]);
    assert!(has(&mut fake, "没有播放"));
    let mut fake = world.builder().locale("en").start();
    assert!(has(&mut fake, "Nothing is playing"));
    assert_eq!(title(&fake), None);
}

#[test]
fn the_page_shows_the_song_and_its_player() {
    let world = World::default();
    let mut fake = world.start(vec![session(A, "雨伞", true)]);
    for wanted in ["雨伞", "纸船乐队", "雨天集", "网易云音乐"] {
        assert!(has(&mut fake, wanted), "{wanted}");
    }
    let mut long = session(A, &"很长的歌名".repeat(40), true);
    long.track.artist = String::new();
    world.play(&mut fake, vec![long]);
    assert!(has(&mut fake, "未知艺术家"));
    assert!(json_of(&fake.render(&page())).contains("\"lines\":2"), "a long title is cut, not spilled");
    world.play(&mut fake, vec![session(A, "", true)]);
    assert!(has(&mut fake, "网易云音乐"), "without a title the player is named");
}

#[test]
fn the_bar_walks_by_itself_and_nothing_wakes_the_plugin() {
    let world = World::default();
    let mut fake = world.start(vec![session(A, "雨伞", true)]);
    fake.show(&page());
    let tree = serde_json::to_value(fake.render(&page())).unwrap().to_string();
    let runs = serde_json::to_value(Runs { from: NOW, rate: 1.0 }).unwrap().to_string();
    assert!(tree.contains(&format!("\"runs\":{runs}")) && tree.contains("\"value\":60000.0") && tree.contains("\"wheel\":5000.0"), "{tree}");
    assert_eq!(waits(&fake), Vec::<u64>::new());
    fake.take_changed();
    fake.pass(60_000);
    assert!(fake.take_changed().is_empty());
}

#[test]
fn a_song_that_cannot_be_moved_only_shows_how_far_it_is() {
    let world = World::default();
    let mut fixed = session(A, "雨伞", true);
    fixed.can.seek = false;
    let mut fake = world.start(vec![fixed]);
    let wanted = serde_json::to_value(Amount::Span { from: NOW - 60_000, until: NOW + 140_000 }).unwrap();
    let tree = serde_json::to_value(fake.render(&page())).unwrap().to_string();
    assert!(tree.contains(&wanted.to_string()), "{tree}");
}

#[test]
fn the_wheel_can_be_turned_round_and_a_pause_stops_the_bar() {
    let world = World::default();
    let mut fake = world.start(vec![session(A, "雨伞", true)]);
    assert!(json_of(&fake.render(&page())).contains("\"wheel\":5000.0"));
    fake.change_settings(BTreeMap::from([("musicWheelReverse".into(), json!(true))]));
    assert!(json_of(&fake.render(&page())).contains("\"wheel\":-5000.0"));
    world.play(&mut fake, vec![session(A, "雨伞", false)]);
    let tree = json_of(&fake.render(&page()));
    assert!(tree.contains("调整进度") && !tree.contains("\"runs\""), "{tree}");
}

#[test]
fn the_closed_island_has_the_song_only_while_it_plays() {
    let world = World::default();
    let mut fake = world.start(vec![session(A, "雨伞", true)]);
    let trail = fake.trail(PLAYING).unwrap();
    assert_eq!((trail.text.as_str(), trail.level), ("雨伞", Level::Active));
    assert_eq!(trail.name, "正在放：雨伞，纸船乐队");
    assert!(trail.on.is_empty(), "a click opens the page");
    world.play(&mut fake, vec![session(A, "雨伞", false)]);
    assert_eq!(title(&fake), None);
}

#[test]
fn a_press_shows_at_once_and_holds_against_old_news() {
    let world = World::default();
    let playing = session(A, "雨伞", true);
    let mut fake = world.start(vec![playing.clone()]);
    fake.click(&page(), "暂停");
    assert_eq!(world.media.done(), [Done::PlayPause(A.into())]);
    assert_eq!(title(&fake), None, "it looks paused before the player says so");
    world.play(&mut fake, vec![playing.clone()]);
    assert_eq!(title(&fake), None);
    fake.pass(1_220);
    ring(&mut fake, 1_220);
    assert_eq!(title(&fake).as_deref(), Some("雨伞"), "after 1.2 seconds the player is believed");
}

#[test]
fn a_pause_keeps_the_position() {
    let world = World::default();
    let mut fake = world.start(vec![session(A, "雨伞", true)]);
    fake.pass(5_000);
    fake.click(&page(), "暂停");
    let mut paused = session(A, "雨伞", false);
    paused.timeline = Some(Timeline { position_ms: 64_300, at_ms: (NOW + 5_100) as i64, duration_ms: 200_000, rate: 1.0 });
    world.play(&mut fake, vec![paused]);
    assert!(json_of(&fake.render(&page())).contains("65000"));
}

#[test]
fn skipping_keeps_the_state_for_1_8_seconds_and_blocks_the_buttons() {
    let world = World::default();
    let mut fake = world.start(vec![session(A, "雨伞", true)]);
    fake.click(&page(), "下一首");
    assert_eq!(world.media.done(), [Done::Next(A.into())]);
    assert!(json_of(&fake.render(&page())).contains("\"busy\":true"));
    world.play(&mut fake, vec![session(A, "雨伞", false)]);
    assert_eq!(title(&fake).as_deref(), Some("雨伞"), "a short stop between two songs does not show");
    world.play(&mut fake, vec![session(A, "灯塔", true)]);
    assert!(!json_of(&fake.render(&page())).contains("\"busy\":true"));
    world.play(&mut fake, vec![session(A, "灯塔", false)]);
    fake.pass(1_820);
    ring(&mut fake, 1_820);
    assert_eq!(title(&fake), None);
}

#[test]
fn a_jump_is_not_pulled_back() {
    let world = World::default();
    let mut fake = world.start(vec![session(A, "雨伞", true)]);
    fake.slide(&page(), "调整进度", 120_000.0);
    assert_eq!(world.media.done(), [Done::Seek(A.into(), 120_000)]);
    let from = |fake: &mut fuyu_plugin::fake::Fake<Music>| json_of(&fake.render(&page())).contains("\"value\":120000.0");
    assert!(from(&mut fake), "the bar walks on from the target");
    fake.pass(500);
    let mut old = session(A, "雨伞", true);
    old.timeline = Some(Timeline { position_ms: 60_400, at_ms: (NOW + 400) as i64, duration_ms: 200_000, rate: 1.0 });
    world.play(&mut fake, vec![old]);
    assert!(from(&mut fake), "an old position within two seconds changes nothing");
    fake.pass(1_600);
    ring(&mut fake, 2_020);
    assert!(!from(&mut fake), "then the player is believed");
}

#[test]
fn what_the_player_does_not_take_is_grey() {
    let world = World::default();
    let mut only = session(A, "雨伞", true);
    only.can = Can { play_pause: true, ..Can::default() };
    let mut fake = world.start(vec![only]);
    let tree = serde_json::to_value(fake.render(&page())).unwrap().to_string();
    assert_eq!(tree.matches("\"disabled\":true").count(), 2);
    assert!(!tree.contains("调整进度"));
    act(&mut fake, Act::Press(music::control::Command::Next));
    assert!(world.media.done().is_empty());
}

#[test]
fn a_failed_command_is_told_and_undone() {
    let world = World::default();
    let mut fake = world.start(vec![session(A, "雨伞", true)]);
    world.media.set(vec![]);
    fake.click(&page(), "暂停");
    assert!(has(&mut fake, "这个播放器已经不在了"));
    assert_eq!(title(&fake).as_deref(), Some("雨伞"));
    world.play(&mut fake, vec![session(A, "灯塔", true)]);
    assert!(!has(&mut fake, "已经不在了"), "another song clears it");
}

#[test]
fn with_everything_paused_the_last_player_stays_also_after_a_restart() {
    let world = World::default();
    let mut fake = world.start(vec![session(A, "雨伞", false), session(B, "灯塔", true)]);
    world.play(&mut fake, vec![session(A, "雨伞", false), session(B, "灯塔", false)]);
    assert!(has(&mut fake, "灯塔"));
    fake.emit(MediaSessionV1::sessions(), &Sessions::default());
    assert!(has(&mut fake, "灯塔"), "not being able to ask does not mean gone");
    let state = fake.stop();
    let mut fake = world.builder().state(state).start();
    world.play(&mut fake, vec![session(A, "雨伞", false), session(B, "灯塔", false)]);
    assert!(has(&mut fake, "灯塔"));
}

#[test]
fn a_truly_empty_list_forgets_the_last_player() {
    let world = World::default();
    let both = || vec![session(A, "雨伞", false), session(B, "灯塔", false)];
    let mut fake = world.start(vec![session(A, "雨伞", false), session(B, "灯塔", true)]);
    world.play(&mut fake, both());
    world.play(&mut fake, vec![]);
    world.play(&mut fake, both());
    assert!(has(&mut fake, "雨伞"));
}

#[test]
fn turning_music_off_and_on_does_not_forget() {
    let world = World::default();
    let mut fake = world.start(vec![session(A, "雨伞", false), session(B, "灯塔", true)]);
    fake.change_settings(BTreeMap::from([("musicEnabled".into(), json!(false))]));
    assert!(has(&mut fake, "音乐关着"));
    assert_eq!(title(&fake), None);
    assert_eq!(fake.emit(MediaSessionV1::sessions(), &Sessions::default()), 0, "nobody listens any more");
    fake.command("play-pause");
    assert!(world.media.done().is_empty());
    fake.change_settings(BTreeMap::from([("musicEnabled".into(), json!(true))]));
    world.play(&mut fake, vec![session(A, "雨伞", false), session(B, "灯塔", false)]);
    assert!(has(&mut fake, "灯塔"));
}

#[test]
fn the_user_switches_sorts_and_removes_players() {
    let world = World::default();
    let mut fake = world.start(vec![session(A, "雨伞", true), session(B, "灯塔", false)]);
    fake.click(&page(), "播放器");
    let ids = |fake: &mut fuyu_plugin::fake::Fake<Music>| -> Vec<String> {
        fake.rows(&page(), PLAYERS, 0, 9).into_iter().map(|row| row.id).collect()
    };
    assert_eq!(ids(&mut fake), ["cloudmusic.exe", "spotify.exe"]);
    fake.tap(&page(), "spotify.exe");
    assert!(has(&mut fake, "灯塔"), "the paused one is shown because the user asked");
    world.play(&mut fake, vec![session(A, "雨伞二", true), session(B, "灯塔", false)]);
    assert!(has(&mut fake, "灯塔"));
    world.play(&mut fake, vec![session(A, "雨伞", false), session(B, "灯塔", false)]);
    world.play(&mut fake, vec![session(A, "雨伞", true), session(B, "灯塔", false)]);
    assert!(has(&mut fake, "雨伞"), "another player that starts takes over");
    act(&mut fake, Act::Choosing(true));
    act(&mut fake, Act::Remove("spotify.exe".into()));
    assert_eq!(ids(&mut fake), ["cloudmusic.exe", "spotify.exe"], "one that is there comes back at the end");
}

#[test]
fn a_player_without_a_session_is_read_from_its_window() {
    let world = World::default();
    world.media.set_sounding(vec![sounding("xtMusic.exe", 7, true)]);
    world.windows.set_windows(vec![window("xtMusic.exe", 7, "雨伞 - 纸船乐队 - 飞牛音乐")]);
    let mut fake = world.start(vec![]);
    assert_eq!(title(&fake).as_deref(), Some("雨伞"));
    assert!(has(&mut fake, "可能不准"));
    fake.click(&page(), "暂停");
    assert_eq!(world.media.done(), [Done::Press(Key::PlayPause)]);
    fake.pass(1_220);
    ring(&mut fake, 1_220);
    world.windows.set_windows(vec![window("xtMusic.exe", 7, "灯塔 - 纸船乐队 - 飞牛音乐")]);
    fake.take_changed();
    ring(&mut fake, 5_000);
    assert_eq!(title(&fake).as_deref(), Some("灯塔"));
    assert!(has(&mut fake, "浮屿自己计的时间"));
}

#[test]
fn listening_again_without_news_redraws_nothing() {
    let world = World::default();
    world.media.set_sounding(vec![sounding("xtMusic.exe", 7, true)]);
    world.windows.set_windows(vec![window("xtMusic.exe", 7, "雨伞 - 纸船乐队 - 飞牛音乐")]);
    let mut fake = world.start(vec![]);
    fake.show(&page());
    fake.take_changed();
    for _ in 0..5 {
        fake.pass(3_000);
        ring(&mut fake, 3_000);
    }
    assert!(fake.take_changed().is_empty());
}

#[test]
fn a_media_key_is_not_pressed_when_it_could_reach_another_player() {
    let world = World::default();
    world.media.set_sounding(vec![sounding("xtMusic.exe", 7, true)]);
    world.windows.set_windows(vec![window("xtMusic.exe", 7, "雨伞 - 纸船乐队 - 飞牛音乐")]);
    let mut fake = world.start(vec![session(A, "灯塔", false)]);
    assert_eq!(title(&fake).as_deref(), Some("雨伞"));
    assert!(has(&mut fake, "不能从这里控制"));
    act(&mut fake, Act::Press(music::control::Command::PlayPause));
    assert!(world.media.done().is_empty());
}

#[test]
fn an_unknown_program_with_sound_is_not_controlled_but_can_be_added() {
    let world = World::default();
    world.media.set_sounding(vec![sounding("mybox.exe", 7, true)]);
    world.windows.set_windows(vec![window("mybox.exe", 7, "雨伞 - 纸船乐队")]);
    let mut fake = world.start(vec![]);
    assert!(!has(&mut fake, "没有播放") && has(&mut fake, "认不准是哪个播放器"));
    assert_eq!(title(&fake), None);
    act(&mut fake, Act::Choosing(true));
    fake.click(&page(), "添加 Mybox");
    assert_eq!(title(&fake).as_deref(), Some("雨伞"));
    fake.submit(&page(), ADD, r"D:\Player\Other.exe");
    assert!(has(&mut fake, "Other"));
    act(&mut fake, Act::Remove("mybox.exe".into()));
    assert_eq!(title(&fake), None);
}

#[test]
fn a_known_player_in_front_is_looked_at_and_others_only_now_and_then() {
    let world = World::default();
    let mut fake = world.start(vec![]);
    fake.emit(WindowsV1::front(), &Some(window("notes.exe", 3, "笔记")));
    world.media.set_sounding(vec![sounding("xtMusic.exe", 7, true)]);
    let song = window("xtMusic.exe", 7, "雨伞 - 纸船乐队 - 飞牛音乐");
    world.windows.set_windows(vec![song.clone()]);
    fake.pass(1_000);
    fake.emit(WindowsV1::front(), &Some(window("notes.exe", 3, "笔记二")));
    assert_eq!(title(&fake), None);
    fake.emit(WindowsV1::front(), &Some(song));
    assert_eq!(title(&fake).as_deref(), Some("雨伞"));
    world.play(&mut fake, vec![session(A, "灯塔", true)]);
    assert_eq!(fake.emit(WindowsV1::front(), &Some(window("notes.exe", 3, "笔记"))), 0, "with a player there is no need");
}

#[test]
fn the_cover_is_drawn_and_the_old_one_is_let_go_later() {
    let world = World::default();
    let first = world.cover();
    let with = |title: &str, version: u32| {
        let mut made = session(A, title, true);
        (made.artwork, made.artwork_version) = (true, version);
        made
    };
    let mut paused = with("雨伞", 1);
    paused.playback = Playback::Paused;
    let mut fake = world.start(vec![paused]);
    assert!(!json_of(&fake.render(&page())).contains("blob:"), "nobody looks, nobody asks");
    fake.show(&page());
    assert!(json_of(&fake.render(&page())).contains(&format!("blob:{first}")));
    let second = world.cover();
    world.play(&mut fake, vec![with("雨伞", 2)]);
    assert!(json_of(&fake.render(&page())).contains(&format!("blob:{second}")), "another picture for the same song");
    assert!(held(&world, first), "the page may still show it");
    ring(&mut fake, 2_000);
    assert!(!held(&world, first) && held(&world, second));
    world.play(&mut fake, vec![session(A, "灯塔", true)]);
    assert!(!json_of(&fake.render(&page())).contains("blob:"));
    ring(&mut fake, 2_000);
    assert!(!held(&world, second));
}

#[test]
fn the_cover_stands_on_the_closed_island_and_in_the_banner() {
    let world = World::default();
    let plain = || IconSource::Name("music".to_owned());
    let icon = |fake: &Fake<Music>| fake.trail(PLAYING).unwrap().icon.unwrap();
    let with = |title: &str, version: u32| {
        let mut made = session(A, title, true);
        (made.artwork, made.artwork_version) = (true, version);
        made
    };
    let first = world.cover();
    let mut fake = world.start(vec![with("雨伞", 1)]);
    assert_eq!(icon(&fake), IconSource::Asset(format!("blob:{first}")), "the page need not be open");

    world.media.set_artwork(None);
    world.play(&mut fake, vec![with("灯塔", 1)]);
    assert_eq!(icon(&fake), plain(), "never the cover of the song before");
    let second = world.cover();
    ring(&mut fake, 1_500);
    assert_eq!(icon(&fake), IconSource::Asset(format!("blob:{second}")));
    ring(&mut fake, 1_200);
    assert_eq!(fake.banner(SONG).unwrap().icon, Some(IconSource::Asset(format!("blob:{second}"))));

    world.play(&mut fake, vec![session(A, "纸飞机", true)]);
    assert_eq!(icon(&fake), plain(), "a song without a cover");
}

#[test]
fn a_cover_that_comes_late_is_asked_for_again() {
    let world = World::default();
    let mut fake = world.start(vec![]);
    fake.show(&page());
    let mut made = session(A, "雨伞", true);
    (made.artwork, made.artwork_version) = (true, 1);
    world.play(&mut fake, vec![made]);
    let late = world.cover();
    ring(&mut fake, 1_500);
    assert!(json_of(&fake.render(&page())).contains(&format!("blob:{late}")));
}

#[test]
fn a_new_song_is_announced_after_1_2_seconds() {
    let world = World::default();
    let mut fake = world.start(vec![session(A, "雨伞", true)]);
    assert!(waits(&fake).is_empty() && fake.banner(SONG).is_none(), "not the song that was playing already");
    world.play(&mut fake, vec![session(A, "灯塔", true)]);
    assert!(fake.banner(SONG).is_none());
    ring(&mut fake, 1_200);
    let banner = fake.banner(SONG).unwrap();
    assert_eq!((banner.title.as_str(), banner.body.as_str(), banner.ttl_ms), ("灯塔", "纸船乐队", 3_000));
    assert_eq!(banner.buttons.len(), 3);
    fake.close_banner(SONG, Closed::Expired);
    world.play(&mut fake, vec![session(A, "灯塔", false)]);
    world.play(&mut fake, vec![session(A, "灯塔", true)]);
    assert!(waits(&fake).is_empty(), "going on with the same song is no news");
}

#[test]
fn only_the_last_of_many_songs_is_announced() {
    let world = World::default();
    let mut fake = world.start(vec![session(A, "雨伞", true)]);
    world.play(&mut fake, vec![session(A, "灯塔", true)]);
    world.play(&mut fake, vec![session(A, "渡口", true)]);
    let first = fake.calls().iter().find(|call| call.method == "wait").unwrap().id;
    fake.reply(first, &());
    assert!(fake.banner(SONG).is_none());
    ring(&mut fake, 1_200);
    assert_eq!(fake.banner(SONG).unwrap().title, "渡口");
}

#[test]
fn going_to_a_quiet_player_calls_off_the_waiting_notice() {
    let world = World::default();
    let mut fake = world.start(vec![session(A, "雨伞", true)]);
    world.play(&mut fake, vec![session(A, "灯塔", true)]);
    world.play(&mut fake, vec![session(A, "灯塔", false), session("chrome.exe", "某个视频", true)]);
    ring(&mut fake, 1_200);
    assert!(fake.banner(SONG).is_none());
}

fn announced(world: &World, settings: &[(&str, serde_json::Value)], app: &str) -> Option<fuyu_plugin::view::Banner> {
    let mut builder = world.builder().setting("lastOnly", false);
    for (key, value) in settings {
        builder = builder.setting(key, value.clone());
    }
    let mut fake = builder.start();
    world.play(&mut fake, vec![session(app, "雨伞", true)]);
    world.play(&mut fake, vec![session(app, "灯塔", true)]);
    fake.banner(SONG)
}

#[test]
fn the_notice_follows_its_settings() {
    let world = World::default();
    let told = |settings: &[(&str, serde_json::Value)], app: &str| announced(&world, settings, app).is_some();
    assert!(told(&[], A), "at once when every song counts");
    assert!(!told(&[("autoNotify", json!(false))], A));
    assert!(!told(&[], "chrome.exe"));
    assert!(told(&[("browsers", json!(true))], "chrome.exe"));
    let some = |apps: serde_json::Value| [("appMode", json!("some")), ("apps", apps)];
    assert!(!told(&some(json!([])), A));
    assert!(told(&some(json!(["网易云音乐"])), A));
    assert!(told(&some(json!(["CloudMusic"])), A));
    assert!(!told(&some(json!(["Spotify"])), A));
    let banner = announced(&world, &[("content", json!("title")), ("showControls", json!(false)), ("durationSec", json!(10))], A).unwrap();
    assert_eq!((banner.body.as_str(), banner.buttons.len(), banner.ttl_ms), ("", 0, 10_000));
    assert_eq!(announced(&world, &[("content", json!("title-artist-album"))], A).unwrap().body, "纸船乐队 · 雨天集");
}

#[test]
fn the_notice_is_quiet_while_its_player_is_in_front() {
    let world = World::default();
    let quiet = [("skipFrontmost", json!(true))];
    world.windows.set_windows(vec![window(A, 5, "雨伞")]);
    assert!(announced(&world, &quiet, A).is_none());
    assert!(announced(&world, &[], A).is_some());
    world.windows.set_windows(vec![window("notes.exe", 6, "笔记"), window(A, 5, "雨伞")]);
    assert!(announced(&world, &quiet, A).is_some());
}

fn mac_window(file: &str) -> Window {
    let name = file.trim_end_matches(".app").to_owned();
    let program = App { name, file: file.to_owned(), path: format!("/Applications/{file}"), own: false };
    Window { app: Some(program), ..window(file, 5, "雨伞") }
}

fn told_on_mac(settings: &[(&str, serde_json::Value)], player: &str, front: &str) -> bool {
    let world = World::default();
    world.windows.set_windows(vec![mac_window(front)]);
    let mut builder = world.builder().system("macos").setting("lastOnly", false).setting("browsers", true);
    for (key, value) in settings {
        builder = builder.setting(key, value.clone());
    }
    let mut fake = builder.start();
    world.play(&mut fake, vec![session(player, "雨伞", true)]);
    world.play(&mut fake, vec![session(player, "灯塔", true)]);
    fake.banner(SONG).is_some()
}

#[test]
fn a_mac_player_in_front_is_known_by_its_app() {
    let quiet = [("skipFrontmost", json!(true))];
    let same = [
        ("com.spotify.client", "Spotify.app"),
        ("com.apple.Music", "Music.app"),
        ("com.netease.163music", "NeteaseMusic.app"),
        ("com.google.Chrome", "Google Chrome.app"),
        ("com.tencent.QQMusicMac", "QQMusic.app"),
        ("com.kugou.mac.Music", "酷狗音乐.app"),
    ];
    let told: Vec<_> = same.iter().filter(|(player, front)| told_on_mac(&quiet, player, front)).collect();
    assert!(told.is_empty(), "announced over its own window: {told:?}");
    for (player, front) in [("com.spotify.client", "Music.app"), ("com.apple.Music", "Spotify.app"), ("com.spotify.client", "Safari.app")] {
        assert!(told_on_mac(&quiet, player, front), "{player} with {front} in front");
    }
}

#[test]
fn the_list_of_players_takes_the_names_a_mac_has() {
    let listed = |entry: &str, player: &str| {
        told_on_mac(&[("appMode", json!("some")), ("apps", json!([entry]))], player, "Notes.app")
    };
    let spotify = ["Spotify.app", "Spotify", "com.spotify.client", " spotify.APP "];
    let missed: Vec<_> = spotify.iter().filter(|entry| !listed(entry, "com.spotify.client")).collect();
    assert!(missed.is_empty(), "not taken for Spotify: {missed:?}");
    assert!(!listed("QQMusic", "com.spotify.client"));
    assert!(!listed("QQMusic.app", "com.spotify.client"));
    assert!(listed("Music.app", "com.apple.Music"));
    assert!(!listed("Music.app", "com.spotify.client"));
    assert!(listed("NeteaseMusic.app", "com.netease.163music"));
    let missed: Vec<_> = ["Music", "音乐", "Apple Music"].into_iter().filter(|entry| !listed(entry, "com.apple.Music")).collect();
    assert!(missed.is_empty(), "not taken for the Music app: {missed:?}");
    assert!(!listed("Music", "com.spotify.client") && !listed("音乐", "com.tencent.QQMusicMac"));
}

#[test]
fn the_example_of_a_player_to_add_fits_the_system() {
    let world = World::default();
    for locale in ["zh-CN", "en"] {
        let hint = |system: &str| {
            let mut fake = world.builder().system(system).locale(locale).start();
            world.play(&mut fake, vec![]);
            act(&mut fake, Act::Choosing(true));
            let tree = json_of(&fake.render(&page()));
            fake.audit(&page());
            tree
        };
        let (mac, windows) = (hint("macos"), hint("windows"));
        assert!(!mac.contains(".exe") && mac.contains("com.example.player"), "{mac}");
        assert!(windows.contains("xtMusic.exe"), "{windows}");
    }
}

#[test]
fn turning_notices_on_does_not_announce_the_song_that_plays() {
    let world = World::default();
    let mut fake = world.builder().setting("autoNotify", false).start();
    world.play(&mut fake, vec![session(A, "雨伞", true)]);
    world.play(&mut fake, vec![session(A, "灯塔", true)]);
    fake.change_settings(BTreeMap::from([("autoNotify".into(), json!(true))]));
    assert!(waits(&fake).is_empty());
    world.play(&mut fake, vec![session(A, "渡口", true)]);
    assert_eq!(waits(&fake), [1_200]);
}

#[test]
fn the_commands_work_also_before_the_players_are_known() {
    let world = World::default();
    let mut fake = world.builder().start();
    fake.command("next");
    assert!(world.media.done().is_empty());
    world.play(&mut fake, vec![session(A, "雨伞", true)]);
    assert_eq!(world.media.done(), [Done::Next(A.into())]);
    fake.command("previous");
    fake.command("play-pause");
    assert_eq!(world.media.done()[1..], [Done::Previous(A.into()), Done::PlayPause(A.into())]);
    fake.command("show");
    assert_eq!(fake.banner(SONG).unwrap().title, "雨伞");
}

#[test]
fn the_song_is_shown_once_the_players_are_known() {
    let world = World::default();
    let mut fake = world.builder().start();
    fake.command("show");
    assert!(fake.banner(SONG).is_none());
    world.play(&mut fake, vec![session(A, "雨伞", true)]);
    assert_eq!(fake.banner(SONG).unwrap().title, "雨伞");
    let mut late = world.builder().start();
    late.command("show");
    late.pass(5_000);
    world.play(&mut late, vec![session(A, "雨伞", true)]);
    assert!(late.banner(SONG).is_none());
}

#[test]
fn a_command_from_long_ago_is_dropped() {
    let world = World::default();
    let mut fake = world.builder().start();
    fake.command("play-pause");
    fake.pass(5_000);
    world.play(&mut fake, vec![session(A, "雨伞", true)]);
    assert!(world.media.done().is_empty());
}

#[test]
fn a_command_without_a_player_says_so() {
    let world = World::default();
    let mut fake = world.start(vec![]);
    fake.command("play-pause");
    assert_eq!(fake.banner(SONG).unwrap().title, "没有播放");
}

#[test]
fn a_session_that_tells_no_position_has_no_bar() {
    let world = World::default();
    let mut fake = world.start(vec![untimed(A, "雨伞", true)]);
    let tree = json_of(&fake.render(&page()));
    assert!(!tree.contains("\"progress\"") && has(&mut fake, "可能不准"));
    let stopped = fuyu_system_sound::media_session::Session { playback: Playback::Stopped, can: all(), ..untimed(A, "雨伞", false) };
    world.play(&mut fake, vec![stopped]);
    assert_eq!(title(&fake), None);
}

#[test]
fn the_widget_shows_the_song_with_its_cover_and_controls_it() {
    let world = World::default();
    let blob = world.cover();
    let mut fake = world.start(vec![]);
    let widget = fuyu_plugin::Surface::new(fuyu_plugin::Point::Widget, music::widget::WIDGET);
    fake.show(&widget);
    let Node::Stack(empty) = fake.render(&widget) else { panic!("no words") };
    assert_eq!(empty.name, "没有播放");
    fake.act(&widget, fuyu_plugin::api::UserAct { action: empty.on, ..Default::default() });
    assert_eq!(world.island.asked(), [Some("main".to_owned())]);
    let mut paused = session("a.exe", "河灯", false);
    (paused.artwork, paused.artwork_version) = (true, 1);
    world.play(&mut fake, vec![paused]);
    assert_eq!(fake.texts(&widget)[..2], ["河灯", "纸船乐队"]);
    assert!(json_of(&fake.render(&widget)).contains(&format!("blob:{blob}")), "a widget that can be seen has the cover, also of a paused song");
    fake.click(&widget, "播放");
    assert!(!world.media.done().is_empty());
    fake.click(&widget, "打开音乐页");
    assert_eq!(world.island.asked().len(), 2);
}

#[test]
fn the_list_of_players_shows_a_cover_for_each() {
    let world = World::default();
    let with = |app: &str, title: &str, playing: bool| {
        let mut made = session(app, title, playing);
        (made.artwork, made.artwork_version) = (true, 1);
        made
    };
    let blob = world.cover();
    let mut fake = world.start(vec![with(A, "雨伞", true), with("other.exe", "灯塔", false), session("plain.exe", "河灯", false)]);
    fake.show(&page());
    let drawn = |fake: &mut Fake<Music>| json_of(&fake.render(&page())).matches(&format!("blob:{blob}")).count();
    assert_eq!(drawn(&mut fake), 1, "only the big one until the list is open");
    act(&mut fake, Act::Choosing(true));
    assert_eq!(drawn(&mut fake), 2);
    act(&mut fake, Act::Choosing(false));
    ring(&mut fake, 2_000);
    assert!(!held(&world, blob));
}
