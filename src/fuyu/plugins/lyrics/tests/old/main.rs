mod cache;

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::task::{Context, Poll, Waker};

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_contracts_media::media::{Can, Clock, MediaV1, Now, Place, Player, Song};
use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_plugin::fake::Fake;
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, Fs, FsV1, Remove};
use fuyu_system_data::text::{FakeText, TextV1};
use fuyu_system_legacy::{FakeLegacy, Home, Legacy, LegacyV1, Settings, Wanted};
use fuyu_system_machine::secrets::{FakeSecrets, SecretsV1};
use fuyu_system_net::net::{FakeNet, NetV1};
use lyrics::cache::path as cache_path;
use lyrics::find::key_of;
use lyrics::matching::{cache_key, stable_hash};
use lyrics::offsets::{MAX_PLAYERS, MAX_SONGS, player_key, song_key};
use lyrics::old;
use lyrics::online::Query;
use lyrics::online::apple::TOKEN;
use lyrics::Lyrics;
use serde_json::{Value, json};

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const PLUGIN: &str = "test-plugin";
pub const HOME: &str = r"C:\old-home\";
pub const OLD_CACHE: &str = "C:/old-home/lyrics-cache";
pub const NEW_CACHE: &str = "data/test-plugin/lyrics-cache";
pub const NOW_MS: u64 = 1_800_000_000_000;
pub const NOW_SECS: u64 = NOW_MS / 1_000;

pub struct World {
    pub fs: Arc<FakeFs>,
    pub legacy: Arc<FakeLegacy>,
    pub timer: Arc<FakeTimer>,
    pub secrets: Arc<FakeSecrets>,
}

impl World {
    pub fn new() -> Self {
        let legacy = Arc::new(FakeLegacy::default());
        legacy.set_home(HOME);
        Self { fs: Arc::default(), legacy, timer: Arc::default(), secrets: Arc::default() }
    }

    pub fn builder_without_timer(&self) -> Fake<Lyrics> {
        Fake::<Lyrics>::new()
            .manifest(CARGO)
            .at(NOW_MS)
            .setting("lyricsAdaptiveLead", false)
            .serve::<FsV1>(self.fs.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<SecretsV1>(self.secrets.clone())
            .serve::<NetV1>(Arc::new(FakeNet::default()))
            .serve::<IslandV1>(Arc::new(FakeIsland::default()))
            .serve::<TextV1>(Arc::new(FakeText::default()))
    }

    pub fn builder(&self) -> Fake<Lyrics> {
        self.builder_without_timer().serve::<TimerV1>(self.timer.clone())
    }

    pub fn start(&self) -> Fake<Lyrics> {
        self.builder().start()
    }

    pub fn waiting_secrets(&self) -> Vec<String> {
        let caller = Caller::of(&Arc::from(PLUGIN));
        now(self.legacy.adopt_secrets(caller, ())).unwrap()
    }
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

pub fn now<T>(future: impl Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("fake service waited"),
    }
}

pub fn old_cache_name(key: &str) -> String {
    format!("{:016x}.json", stable_hash(key))
}

pub fn put_old_cache(fs: &FakeFs, key: &str, body: &Value) -> (String, String) {
    let path = format!("{OLD_CACHE}/{}", old_cache_name(key));
    let text = body.to_string();
    fs.put(&path, text.as_bytes());
    (path, text)
}

pub fn new_cache_json(fs: &FakeFs, key: &str) -> Option<Value> {
    let bytes = fs.file(&format!("data/{PLUGIN}/{}", cache_path(key)))?;
    serde_json::from_slice(&bytes).ok()
}

pub fn saved(fake: &Fake<Lyrics>) -> Value {
    fake.saved().cloned().unwrap_or_default()
}

pub fn make_song(title: &str, artist: &str, duration_ms: u64) -> Song {
    Song::new().with_title(title.into()).with_artist(artist.into()).with_album(String::new()).with_duration_ms(duration_ms).with_track(None)
}

pub fn playing_now(song: Song, app: &str, position_ms: u64) -> Now {
    Now::new()
        .with_player(Some(Player::new().with_id("p1".into()).with_name("Tape".into()).with_app(app.into()).with_browser(false).with_playing(true)))
        .with_song(Some(song))
        .with_place(Place::new().with_position_ms(position_ms).with_at_ms(NOW_MS as i64).with_rate(1.0).with_clock(Clock::Player).with_from_start(true))
        .with_can(Can::new().with_seek(true))
        .with_cover(false)
}

#[test]
fn settings_offsets_cache_and_apple_token_come_over_once_without_touching_old_files() {
    let world = World::new();
    let old_settings = json!({
        "lyricsFolder": "  D:\\Lyrics  ",
        "lyricsOnline": true,
        "lyricsChinese": true,
        "lyricsAppleMusic": true,
        "lyricsAdaptiveLead": false,
        "lyricsOffsetMs": 450,
        "lyricsOnIsland": false,
        "lyricsIslandCenter": true,
        "lyricsIslandPriority": "agent",
        "lyricsIntro": "song",
        "lyricsKaraoke": false,
        "lyricsKaraokeFallback": "none",
        "lyricsKaraokeFill": "word",
        "lyricsKaraokeColor": "accent",
        "lyricsKaraokeCustomColor": "#ff0000",
        "lyricsKaraokeDim": 60,
        "lyricsKaraokeGlow": true,
        "lyricsKaraokeFollow": false,
        "lyricsCoverColor": true,
        "lyricsTaskbar": true,
        "lyricsTaskbarContent": "lyrics",
        "lyricsTaskbarIdle": "icon",
        "unrelatedSetting": 42
    });
    world.legacy.put("fuyu-settings", &old_settings.to_string());

    let song_one = make_song("渡口", "阿禾", 200_000);
    let key_one = song_key(&song_one);
    world.legacy.put(
        "fuyu-lyrics-offsets",
        &json!({
            key_one.clone(): 150,
            "纸船\u{1f}阿禾\u{1f}100": -12_500,
            "零偏移\u{1f}阿禾\u{1f}100": 40,
            "": 500,
            "坏值\u{1f}阿禾\u{1f}100": "bad"
        })
        .to_string(),
    );
    world.legacy.put(
        "fuyu-lyrics-source-offsets",
        &json!({
            " Spotify.EXE ": -340,
            "CloudMusic.exe": 12_000,
            "zero.exe": 0,
            "  ": 300
        })
        .to_string(),
    );
    world.legacy.put_secret(PLUGIN, TOKEN);

    let cn_query = Query { title: "渡口".into(), artist: "阿禾".into(), duration_ms: 200_000, ..Query::default() };
    let cn_key = format!("{}\u{1f}cn", cache_key("渡口", "阿禾", 200_000));
    assert_eq!(cn_key, key_of(&cn_query, true, false));
    let (old_hit_path, old_hit_text) = put_old_cache(
        &world.fs,
        &cn_key,
        &json!({
            "key": cn_key,
            "lrc": "[00:10.00]<00:10.00>灯塔<00:11.00>数着<00:12.00>\n[00:14.00]潮水\n",
            "source": "netease",
            "translation": "[00:10.00]the lighthouse\n",
            "wordTimes": true,
            "wordsFirst": true,
            "matcherVersion": 5,
            "fetchedAt": NOW_SECS - 3_600
        }),
    );
    let miss_key = cache_key("没词", "阿禾", 180_000);
    let (old_miss_path, old_miss_text) = put_old_cache(
        &world.fs,
        &miss_key,
        &json!({
            "key": miss_key,
            "lrc": null,
            "wordTimes": true,
            "wordsFirst": true,
            "matcherVersion": 5,
            "fetchedAt": NOW_SECS - 600
        }),
    );
    let pure_key = format!("{}\u{1f}cn", cache_key("纯曲", "阿禾", 180_000));
    put_old_cache(
        &world.fs,
        &pure_key,
        &json!({
            "key": pure_key,
            "lrc": "[00:00.00]纯音乐，请欣赏\n",
            "source": "netease",
            "wordTimes": true,
            "wordsFirst": true,
            "matcherVersion": 5,
            "fetchedAt": NOW_SECS - 100
        }),
    );

    let fake = world.start();
    assert_eq!(
        serde_json::to_value(world.legacy.carried()).unwrap(),
        json!({
            "lyricsFolder": "D:\\Lyrics",
            "lyricsOnline": true,
            "lyricsChinese": "on",
            "lyricsAppleMusic": true,
            "lyricsAdaptiveLead": false,
            "lyricsOffsetMs": 500,
            "lyricsOnIsland": false,
            "lyricsIslandCenter": true,
            "lyricsIslandPriority": "agent",
            "lyricsIntro": "song",
            "lyricsKaraoke": false,
            "lyricsKaraokeFallback": "none",
            "lyricsKaraokeFill": "word",
            "lyricsKaraokeColor": "accent",
            "lyricsKaraokeCustomColor": "#ff0000",
            "lyricsKaraokeDim": 60,
            "lyricsKaraokeGlow": true,
            "lyricsKaraokeFollow": false,
            "lyricsCoverColor": true,
        })
    );
    assert_eq!(fake.plugin().songs.get(&key_one), 200);
    assert_eq!(fake.plugin().songs.get("纸船\u{1f}阿禾\u{1f}100"), -10_000);
    assert_eq!(fake.plugin().songs.all().len(), 2);

    let spotify_key = player_key(&Player::new().with_app("Spotify.EXE".into()));
    assert_eq!(fake.plugin().players.get(&spotify_key), -300);
    assert_eq!(fake.plugin().players.get("cloudmusic.exe"), 10_000);
    assert_eq!(fake.plugin().players.all().len(), 2);

    assert!(world.waiting_secrets().is_empty());
    let state = saved(&fake);
    assert_eq!(state["old"], json!({ "settings": true, "secret": true, "cache": true }));
    assert!(!state.to_string().contains(TOKEN));
    assert!(fake.wants_afresh());

    let migrated_hit = new_cache_json(&world.fs, &cn_key).expect("hit migrated");
    assert_eq!(migrated_hit["version"], 1);
    assert_eq!(migrated_hit["fetchedAtMs"], (NOW_SECS - 3_600) * 1_000);
    assert_eq!(migrated_hit["found"]["source"], "netease");
    assert_eq!(migrated_hit["found"]["lines"][0]["text"], "灯塔数着");
    assert_eq!(migrated_hit["found"]["lines"][0]["translation"], "the lighthouse");
    assert_eq!(migrated_hit["found"]["lines"][0]["words"].as_array().unwrap().len(), 2);

    let migrated_miss = new_cache_json(&world.fs, &miss_key).expect("miss migrated");
    assert_eq!(migrated_miss["found"], Value::Null);
    assert_eq!(migrated_miss["fetchedAtMs"], (NOW_SECS - 600) * 1_000);
    assert_eq!(new_cache_json(&world.fs, &pure_key).unwrap()["found"]["lines"][0]["text"], "纯音乐，请欣赏");
    assert_eq!(world.fs.file(&old_hit_path).as_deref(), Some(old_hit_text.as_bytes()));
    assert_eq!(world.fs.file(&old_miss_path).as_deref(), Some(old_miss_text.as_bytes()));

    let mut playback = world.builder_without_timer().setting("lyricsChinese", "on").state(state).start();
    assert!(!playback.wants_afresh());
    assert_eq!(playback.emit(MediaV1::now(), &playing_now(song_one, "Spotify.exe", 10_500)), 1);
    assert_eq!(playback.trail(lyrics::bar::ID).map(|trail| trail.text).as_deref(), Some("灯塔数着"));
    let waits: Vec<u64> = playback.calls().iter().filter(|c| c.method == "wait").map(|c| c.body["millis"].as_u64().unwrap()).collect();
    assert_eq!(waits, [3_415]);
}

#[test]
fn settings_map_chinese_false_to_off_and_repair_or_drop_odd_values() {
    let world = World::new();
    world.legacy.put(
        "fuyu-settings",
        &json!({
            "lyricsFolder": "   ",
            "lyricsChinese": false,
            "lyricsKaraokeColor": "custom",
            "lyricsKaraokeCustomColor": "red",
            "lyricsKaraokeDim": 3.2,
            "lyricsKaraokeGlow": "yes",
            "lyricsOffsetMs": -9_999
        })
        .to_string(),
    );
    let _fake = world.start();
    assert_eq!(
        serde_json::to_value(world.legacy.carried()).unwrap(),
        json!({ "lyricsChinese": "off", "lyricsOffsetMs": -3_000, "lyricsKaraokeColor": "custom", "lyricsKaraokeDim": 15 })
    );
}

#[test]
fn user_choices_and_deletions_in_the_new_version_are_never_overwritten_or_brought_back() {
    let world = World::new();
    world.legacy.choose("lyricsOnline");
    world.legacy.put("fuyu-settings", &json!({ "lyricsOnline": false, "lyricsIntro": "note" }).to_string());

    let song_a = song_key(&make_song("渡口", "阿禾", 200_000));
    let song_b = song_key(&make_song("纸船", "阿禾", 200_000));
    world.legacy.put("fuyu-lyrics-offsets", &json!({ song_a.clone(): 500, song_b.clone(): -400 }).to_string());
    world.legacy.put("fuyu-lyrics-source-offsets", &json!({ "spotify.exe": 600, "chrome.exe": -200 }).to_string());
    world.legacy.put_secret(PLUGIN, TOKEN);

    let key = cache_key("渡口", "阿禾", 200_000);
    put_old_cache(
        &world.fs,
        &key,
        &json!({ "key": key, "lrc": "[00:01.00]旧版歌词\n", "source": "lrclib", "matcherVersion": 5, "fetchedAt": NOW_SECS - 10 }),
    );
    let new_body = json!({
        "version": 1,
        "key": key,
        "fetchedAtMs": NOW_MS,
        "found": { "source": "lrclib", "lines": [{ "fromMs": 1000, "text": "新版歌词" }] }
    })
    .to_string();
    let new_path = format!("data/{PLUGIN}/{}", cache_path(&key));
    world.fs.put(&new_path, new_body.as_bytes());

    let initial = json!({ "songs": [[song_a.clone(), -900]], "players": [["spotify.exe", 1000]] });
    let fake = world.builder().state(initial).start();

    assert_eq!(serde_json::to_value(world.legacy.carried()).unwrap(), json!({ "lyricsIntro": "note" }));
    assert_eq!(fake.plugin().songs.get(&song_a), -900);
    assert_eq!(fake.plugin().songs.get(&song_b), -400);
    assert_eq!(fake.plugin().players.get("spotify.exe"), 1000);
    assert_eq!(fake.plugin().players.get("chrome.exe"), -200);
    assert_eq!(world.fs.file(&new_path).as_deref(), Some(new_body.as_bytes()));
    assert!(world.waiting_secrets().is_empty());

    let mut after_user_deleted = saved(&fake);
    after_user_deleted["songs"] = json!([]);
    after_user_deleted["players"] = json!([]);
    world.legacy.put_secret(PLUGIN, TOKEN);
    let remove = Remove::new(cache_path(&key)).with_recursive(false).with_permanent(true);
    now(world.fs.remove(Caller::of(&Arc::from(PLUGIN)), remove)).unwrap();
    let restart = world.builder().state(after_user_deleted).start();
    assert!(restart.plugin().songs.all().is_empty());
    assert!(restart.plugin().players.all().is_empty());
    assert_eq!(world.waiting_secrets(), [TOKEN]);
    assert!(world.fs.file(&new_path).is_none());
}

#[test]
fn offsets_keep_the_latest_entries_within_limits_and_preserve_new_ones() {
    let world = World::new();
    let song_pairs: Vec<String> =
        (0..(MAX_SONGS + 20)).map(|n| format!("\"s{n:04}\\u001fa\\u001f100\":{}", (n % 5 + 1) * 100)).collect();
    world.legacy.put("fuyu-lyrics-offsets", &format!("{{{}}}", song_pairs.join(",")));

    let mut player_pairs: Vec<String> =
        (0..(MAX_PLAYERS + 10)).map(|n| format!("\"Player{n:03}.exe\":{}", (n % 4 + 1) * 100)).collect();
    player_pairs.push("\"PLAYER000.EXE\":900".to_owned());
    world.legacy.put("fuyu-lyrics-source-offsets", &format!("{{{}}}", player_pairs.join(",")));

    let initial = json!({ "songs": [["mine\u{1f}a\u{1f}1", 700]], "players": [["mine.exe", -700]] });
    let fake = world.builder().state(initial).start();
    assert_eq!(fake.plugin().songs.all().len(), MAX_SONGS);
    assert_eq!(fake.plugin().songs.get("mine\u{1f}a\u{1f}1"), 700);
    assert_eq!(fake.plugin().songs.get("s0000\u{1f}a\u{1f}100"), 0);
    assert_eq!(fake.plugin().songs.get(&format!("s{:04}\u{1f}a\u{1f}100", MAX_SONGS + 19)), 500);

    assert_eq!(fake.plugin().players.all().len(), MAX_PLAYERS);
    assert_eq!(fake.plugin().players.get("mine.exe"), -700);
    assert_eq!(fake.plugin().players.get("player000.exe"), 900);
    assert_eq!(fake.plugin().players.get("player001.exe"), 0);
    assert_eq!(fake.plugin().players.get(&format!("player{:03}.exe", MAX_PLAYERS + 9)), 200);
}

struct FlakySecret {
    inner: Arc<FakeLegacy>,
    fail: AtomicBool,
    asked: AtomicUsize,
}

impl Legacy for FlakySecret {
    fn home(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Home, Failure>> {
        self.inner.home(caller, ())
    }

    fn settings(&self, caller: Caller, wanted: Wanted) -> BoxFuture<'_, Result<Settings, Failure>> {
        self.inner.settings(caller, wanted)
    }

    fn adopt_secrets(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        if self.fail.load(Ordering::SeqCst) {
            Box::pin(async { Err(Failure::new("failed", "credential store locked")) })
        } else {
            self.inner.adopt_secrets(caller, ())
        }
    }

    fn adopt_settings(&self, caller: Caller, values: BTreeMap<String, Value>) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        self.inner.adopt_settings(caller, values)
    }
}

#[test]
fn failed_secret_and_incomplete_settings_retry_independently_on_next_start() {
    let world = World::new();
    world.legacy.put("fuyu-settings", &json!({ "lyricsOnline": false }).to_string());
    world.legacy.put("fuyu-lyrics-offsets", &json!({ "歌\u{1f}人\u{1f}100": 300 }).to_string());
    world.legacy.put_secret(PLUGIN, TOKEN);
    world.legacy.set_incomplete(true);

    let flaky = Arc::new(FlakySecret { inner: world.legacy.clone(), fail: AtomicBool::new(true), asked: AtomicUsize::new(0) });
    let first = world.builder().serve::<LegacyV1>(flaky.clone()).start();
    let state1 = saved(&first);
    assert_eq!(state1["old"], json!({ "settings": false, "secret": false, "cache": true }));
    assert!(world.legacy.carried().is_empty());
    assert_eq!(flaky.asked.load(Ordering::SeqCst), 1);

    world.legacy.set_incomplete(false);
    let second = world.builder().serve::<LegacyV1>(flaky.clone()).state(state1).start();
    let state2 = saved(&second);
    assert_eq!(state2["old"], json!({ "settings": true, "secret": false, "cache": true }));
    assert_eq!(second.plugin().songs.get("歌\u{1f}人\u{1f}100"), 300);
    assert_eq!(serde_json::to_value(world.legacy.carried()).unwrap(), json!({ "lyricsOnline": false }));
    assert_eq!(flaky.asked.load(Ordering::SeqCst), 2);

    flaky.fail.store(false, Ordering::SeqCst);
    let third = world.builder().serve::<LegacyV1>(flaky.clone()).state(state2).start();
    let state3 = saved(&third);
    assert_eq!(state3["old"], json!({ "settings": true, "secret": true, "cache": true }));
    assert!(world.waiting_secrets().is_empty());
    assert_eq!(flaky.asked.load(Ordering::SeqCst), 3);

    world.legacy.put_secret(PLUGIN, TOKEN);
    let _fourth = world.builder().serve::<LegacyV1>(flaky.clone()).state(state3).start();
    assert_eq!(flaky.asked.load(Ordering::SeqCst), 3);
    assert_eq!(world.waiting_secrets(), [TOKEN]);
}

#[test]
fn nothing_old_leaves_state_clean_without_waiting() {
    let world = World::new();
    let fake = world.builder().serve::<LegacyV1>(Arc::new(FakeLegacy::default())).start();
    assert!(fake.saved().is_none());
    assert_eq!(fake.plugin().old, old::State::default());
    assert!(world.timer.waits().is_empty());
    assert!(!fake.wants_afresh());
}
