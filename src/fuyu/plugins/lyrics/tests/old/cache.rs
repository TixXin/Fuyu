use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::Surface;
use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_plugin::fake::Fake;
use fuyu_system_data::fs::{At, Contents, Edit, FakeFs, Fs, FsV1, KnownDirs, Listing, Put, Read, Remove, Rename, Stat, Status};
use fuyu_system_data::text::{FakeText, TextV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::secrets::{FakeSecrets, SecretsV1};
use fuyu_system_net::net::{FakeNet, NetV1};
use lyrics::cache::{MAX_KEPT, MISSING_MS};
use lyrics::matching::cache_key;
use lyrics::online::apple::TOKEN;
use lyrics::{Lyrics, PAGE};
use serde_json::{Value, json};

use crate::{CARGO, HOME, NEW_CACHE, NOW_MS, NOW_SECS, OLD_CACHE, PLUGIN, World, new_cache_json, old_cache_name, put_old_cache, saved};

#[test]
fn stale_expired_mismatched_and_damaged_old_entries_are_skipped_without_failing() {
    let world = World::new();
    world.legacy.put("fuyu-settings", "{damaged");
    world.legacy.put("fuyu-lyrics-offsets", "[1,2,3]");
    world.legacy.put("fuyu-lyrics-source-offsets", "not json");

    let old_ver = cache_key("旧版", "甲", 100_000);
    put_old_cache(&world.fs, &old_ver, &json!({ "key": old_ver, "lrc": "[00:01.00]x\n", "matcherVersion": 4, "fetchedAt": NOW_SECS }));
    let stale_kugou = cache_key("旧酷狗", "甲", 100_000);
    put_old_cache(
        &world.fs,
        &stale_kugou,
        &json!({ "key": stale_kugou, "lrc": "[00:01.00]x\n", "source": "kugou", "wordTimes": false, "matcherVersion": 5, "fetchedAt": NOW_SECS }),
    );
    let wrong_apple = cache_key("错苹果", "甲", 100_000);
    put_old_cache(
        &world.fs,
        &wrong_apple,
        &json!({ "key": wrong_apple, "lrc": "[00:01.00]x\n", "source": "apple-music", "wordTimes": true, "wordsFirst": true, "matcherVersion": 5, "fetchedAt": NOW_SECS }),
    );
    let line_only_cn = format!("{}\u{1f}cn", cache_key("无逐字", "甲", 100_000));
    put_old_cache(
        &world.fs,
        &line_only_cn,
        &json!({ "key": line_only_cn, "lrc": "[00:01.00]逐行\n", "source": "netease", "wordTimes": true, "wordsFirst": false, "matcherVersion": 5, "fetchedAt": NOW_SECS }),
    );
    let expired_miss = cache_key("过期空", "甲", 100_000);
    put_old_cache(
        &world.fs,
        &expired_miss,
        &json!({ "key": expired_miss, "lrc": null, "matcherVersion": 5, "fetchedAt": NOW_SECS - MISSING_MS / 1_000 }),
    );
    let future_miss = cache_key("未来空", "甲", 100_000);
    put_old_cache(&world.fs, &future_miss, &json!({ "key": future_miss, "lrc": null, "matcherVersion": 5, "fetchedAt": NOW_SECS + 60 }));
    let valid_apple = format!("{}\u{1f}am\u{1f}cn", cache_key("真苹果", "甲", 100_000));
    put_old_cache(
        &world.fs,
        &valid_apple,
        &json!({ "key": valid_apple, "lrc": "[00:01.00]<00:01.00>hi<00:02.00>\n", "source": "apple-music", "wordTimes": true, "wordsFirst": true, "matcherVersion": 5, "fetchedAt": NOW_SECS }),
    );
    world.fs.put(&format!("{OLD_CACHE}/0000000000000000.json"), "{broken");
    world.fs.put(
        &format!("{OLD_CACHE}/1111111111111111.json"),
        json!({ "key": "wrong-name", "lrc": "[00:01.00]x\n", "matcherVersion": 5, "fetchedAt": NOW_SECS }).to_string(),
    );

    let mut fake = world.start();
    assert_eq!(saved(&fake)["old"], json!({ "settings": true, "secret": true, "cache": true }));
    assert!(new_cache_json(&world.fs, &old_ver).is_none());
    assert!(new_cache_json(&world.fs, &stale_kugou).is_none());
    assert!(new_cache_json(&world.fs, &wrong_apple).is_none());
    assert!(new_cache_json(&world.fs, &line_only_cn).is_none());
    assert!(new_cache_json(&world.fs, &expired_miss).is_none());
    assert!(new_cache_json(&world.fs, &future_miss).is_none());
    assert!(new_cache_json(&world.fs, &valid_apple).is_some());
    assert!(fake.texts(&Surface::page(PAGE)).iter().any(|text| text.contains("没有在放的歌")));
}

struct TimedFs {
    inner: Arc<FakeFs>,
    times: Mutex<BTreeMap<String, i64>>,
    fail_read: Mutex<Option<String>>,
    write_limit: Mutex<Option<usize>>,
    writes: AtomicUsize,
}

impl TimedFs {
    fn new() -> Self {
        Self {
            inner: Arc::default(),
            times: Mutex::default(),
            fail_read: Mutex::default(),
            write_limit: Mutex::default(),
            writes: AtomicUsize::new(0),
        }
    }

    fn put_at(&self, path: &str, bytes: impl Into<Vec<u8>>, modified_ms: i64) {
        self.inner.put(path, bytes);
        if let Some(name) = path.rsplit('/').next() {
            self.times.lock().unwrap().insert(name.to_owned(), modified_ms);
        }
    }
}

impl Fs for TimedFs {
    fn read(&self, caller: Caller, request: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
        if self.fail_read.lock().unwrap().as_deref() == Some(request.path.as_str()) {
            return Box::pin(async { Err(Failure::new("io", "disk busy")) });
        }
        self.inner.read(caller, request)
    }

    fn write(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        let mut limit = self.write_limit.lock().unwrap();
        if *limit == Some(0) {
            return Box::pin(async { Err(Failure::new("io", "interrupted")) });
        }
        *limit = limit.map(|left| left.saturating_sub(1));
        drop(limit);
        self.writes.fetch_add(1, Ordering::SeqCst);
        self.inner.write(caller, request)
    }

    fn edit(&self, caller: Caller, request: Edit) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.edit(caller, request)
    }

    fn undo(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<bool, Failure>> {
        self.inner.undo(caller, request)
    }

    fn append(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.append(caller, request)
    }

    fn list(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<Listing, Failure>> {
        let times = self.times.lock().unwrap().clone();
        Box::pin(async move {
            let mut listing = self.inner.list(caller, request).await?;
            for entry in &mut listing.entries {
                if let Some(&ms) = times.get(&entry.name) {
                    entry.modified_ms = Some(ms);
                }
            }
            Ok(listing)
        })
    }

    fn stat(&self, caller: Caller, request: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> {
        self.inner.stat(caller, request)
    }

    fn create_dir(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.create_dir(caller, request)
    }

    fn rename(&self, caller: Caller, request: Rename) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.rename(caller, request)
    }

    fn remove(&self, caller: Caller, request: Remove) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.remove(caller, request)
    }

    fn trash(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.trash(caller, request)
    }

    fn known_dirs(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<KnownDirs, Failure>> {
        self.inner.known_dirs(caller, ())
    }
}

fn drain_waits(fake: &mut Fake<Lyrics>, limit: usize) -> usize {
    let mut pauses = 0;
    while pauses < limit {
        let Some(id) = fake.calls().iter().find(|call| call.method == "wait").map(|call| call.id) else {
            break;
        };
        pauses += 1;
        fake.reply(id, &());
    }
    pauses
}

#[test]
fn large_cache_migrates_in_batches_keeps_newest_2000_and_resumes_after_interruption() {
    let fs = Arc::new(TimedFs::new());
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(HOME);
    legacy.put_secret(PLUGIN, TOKEN);

    let existing_count = 10;
    for n in 0..existing_count {
        let key = cache_key(&format!("新歌{n}"), "甲", 100_000);
        let name = old_cache_name(&key);
        let body = json!({ "version": 1, "key": key, "fetchedAtMs": NOW_MS, "found": null }).to_string();
        fs.put_at(&format!("{NEW_CACHE}/{name}"), body, NOW_MS as i64 + n as i64);
    }

    let total_old = MAX_KEPT + 20;
    let mut keys = Vec::with_capacity(total_old);
    for n in 0..total_old {
        let key = cache_key(&format!("老歌{n}"), "甲", 100_000);
        let name = old_cache_name(&key);
        let body = json!({
            "key": key,
            "lrc": format!("[00:01.00]第{n}首\n"),
            "source": "lrclib",
            "matcherVersion": 5,
            "fetchedAt": NOW_SECS - (total_old - n) as u64
        })
        .to_string();
        fs.put_at(&format!("{OLD_CACHE}/{name}"), body, 1_000_000 + n as i64);
        keys.push(key);
    }

    let start_with = |state: Option<Value>| {
        let mut fake = Fake::<Lyrics>::new()
            .manifest(CARGO)
            .at(NOW_MS)
            .serve::<FsV1>(fs.clone())
            .serve::<LegacyV1>(legacy.clone())
            .serve::<SecretsV1>(Arc::new(FakeSecrets::default()))
            .serve::<NetV1>(Arc::new(FakeNet::default()))
            .serve::<IslandV1>(Arc::new(FakeIsland::default()))
            .serve::<TextV1>(Arc::new(FakeText::default()));
        if let Some(state) = state {
            fake = fake.state(state);
        }
        fake.start()
    };

    let mut stopped = start_with(None);
    assert_eq!(drain_waits(&mut stopped, 1), 1);
    stopped.stop();
    let state_stopped = saved(&stopped);
    assert_eq!(state_stopped["old"], json!({ "settings": true, "secret": true, "cache": false }));
    let after_stop = fs.writes.load(Ordering::SeqCst);
    assert!(after_stop > 0 && after_stop < 200);

    *fs.write_limit.lock().unwrap() = Some(100);
    let mut cut = start_with(Some(state_stopped));
    let cut_pauses = drain_waits(&mut cut, 100);
    let state_cut = saved(&cut);
    assert_eq!(state_cut["old"], json!({ "settings": true, "secret": true, "cache": false }));
    assert_eq!(fs.writes.load(Ordering::SeqCst), after_stop + 100);

    let newest_key = keys.last().unwrap().clone();
    let newest_old_path = format!("{OLD_CACHE}/{}", old_cache_name(&newest_key));
    assert!(new_cache_json(&fs.inner, &newest_key).is_some());

    *fs.write_limit.lock().unwrap() = None;
    let blocked_key = &keys[total_old - 300];
    let blocked_path = format!("{OLD_CACHE}/{}", old_cache_name(blocked_key));
    *fs.fail_read.lock().unwrap() = Some(blocked_path.clone());

    let mut retry1 = start_with(Some(state_cut));
    let retry_pauses = drain_waits(&mut retry1, 200);
    let state_retry1 = saved(&retry1);
    assert_eq!(state_retry1["old"], json!({ "settings": true, "secret": true, "cache": false }));
    assert!(new_cache_json(&fs.inner, blocked_key).is_none());

    *fs.fail_read.lock().unwrap() = None;
    let mut done = start_with(Some(state_retry1));
    let final_pauses = drain_waits(&mut done, 200);
    assert_eq!(saved(&done)["old"], json!({ "settings": true, "secret": true, "cache": true }));
    assert!(done.wants_afresh());
    assert!(cut_pauses + retry_pauses + final_pauses >= 30);

    assert!(new_cache_json(&fs.inner, &keys[total_old - 1]).is_some());
    assert!(new_cache_json(&fs.inner, blocked_key).is_some());
    assert!(new_cache_json(&fs.inner, &keys[30]).is_some());
    assert!(new_cache_json(&fs.inner, &keys[0]).is_none());
    assert!(new_cache_json(&fs.inner, &keys[29]).is_none());
    assert!(fs.inner.file(&newest_old_path).is_some());

    let writes_before = fs.writes.load(Ordering::SeqCst);
    let again = start_with(Some(saved(&done)));
    assert_eq!(fs.writes.load(Ordering::SeqCst), writes_before);
    assert!(!again.wants_afresh());
}

#[test]
fn a_cache_file_larger_than_one_megabyte_is_read_in_pieces() {
    let world = World::new();
    let key = cache_key("长歌", "甲", 600_000);
    let mut lrc = String::with_capacity(1_200_000);
    for n in 0..5_500_u64 {
        lrc.push_str(&format!("[{:02}:{:02}.00]", n / 60, n % 60));
        for (at, word) in "这是很长的一句歌词逐字都有时间".chars().enumerate() {
            lrc.push_str(&format!("<{:02}:{:02}.{:02}>{word}", n / 60, n % 60, at * 5));
        }
        lrc.push('\n');
    }
    assert!(lrc.len() > (1 << 20));
    put_old_cache(
        &world.fs,
        &key,
        &json!({ "key": key, "lrc": lrc, "source": "lrclib", "matcherVersion": 5, "fetchedAt": NOW_SECS }),
    );
    let fake = world.start();
    assert_eq!(saved(&fake)["old"]["cache"], json!(true));
    let migrated = new_cache_json(&world.fs, &key).expect("large cache file migrated");
    let lines = migrated["found"]["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 5_500);
    assert_eq!(lines[1]["text"], "这是很长的一句歌词逐字都有时间");
    assert!(!world.timer.waits().is_empty());
}
