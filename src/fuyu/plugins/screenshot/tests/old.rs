mod desk;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use desk::{DAY_MS, Desk, NOW, act, page};
use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_plugin::fake::Fake;
use fuyu_system_base::timer::TURN_BYTES;
use fuyu_system_capture::pick::{Fill, Level, Style};
use fuyu_system_data::fs::{
    At, Contents, Edit, FakeFs, Fs, FsV1, KnownDirs, Listing, Put, Read, Remove, Rename, Stat,
    Status,
};
use screenshot::{Act, Screenshot};
use serde_json::{Value, json};

const HOME: &str = "C:\\old-home\\";

fn make_png(width: u32, height: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(24 + payload.len());
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    out.extend_from_slice(&13_u32.to_be_bytes());
    out.extend_from_slice(b"IHDR");
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(payload);
    out
}

#[derive(Default)]
struct TimedFs {
    inner: FakeFs,
    mtimes: Mutex<BTreeMap<String, i64>>,
    fail_reads_after: Mutex<Option<usize>>,
    reads_seen: Mutex<usize>,
    read_paths: Mutex<Vec<String>>,
}

impl TimedFs {
    fn put_at(&self, path: &str, bytes: impl Into<Vec<u8>>, modified_ms: u64) {
        self.inner.put(path, bytes);
        self.mtimes.lock().expect("mtimes").insert(path.to_owned(), modified_ms as i64);
    }

    fn put(&self, path: &str, bytes: impl Into<Vec<u8>>) {
        self.inner.put(path, bytes);
    }

    fn file(&self, path: &str) -> Option<Vec<u8>> {
        self.inner.file(path)
    }

    fn fail_after(&self, limit: Option<usize>) {
        *self.fail_reads_after.lock().expect("limit") = limit;
        *self.reads_seen.lock().expect("seen") = 0;
    }

    fn read_count_for(&self, needle: &str) -> usize {
        self.read_paths
            .lock()
            .expect("paths")
            .iter()
            .filter(|path| path.contains(needle))
            .count()
    }
}

impl Fs for TimedFs {
    fn read(&self, caller: Caller, request: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
        if request.path.starts_with("C:/old-home/screenshots/") {
            self.read_paths.lock().expect("paths").push(request.path.clone());
            let mut seen = self.reads_seen.lock().expect("seen");
            let limit = *self.fail_reads_after.lock().expect("limit");
            if let Some(limit) = limit
                && *seen >= limit
            {
                return Box::pin(std::future::ready(Err(Failure::new("io", "disk error"))));
            }
            *seen += 1;
        }
        self.inner.read(caller, request)
    }

    fn write(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        assert!(!request.path.starts_with("C:/old-home"), "old files must never be written");
        self.inner.write(caller, request)
    }

    fn edit(&self, caller: Caller, request: Edit) -> BoxFuture<'_, Result<(), Failure>> {
        assert!(!request.path.starts_with("C:/old-home"), "old files must never be edited");
        self.inner.edit(caller, request)
    }

    fn undo(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<bool, Failure>> {
        self.inner.undo(caller, request)
    }

    fn append(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        assert!(!request.path.starts_with("C:/old-home"), "old files must never be appended");
        self.inner.append(caller, request)
    }

    fn list(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<Listing, Failure>> {
        let base = request.path.trim_end_matches('/').to_owned();
        let fut = self.inner.list(caller, request);
        Box::pin(async move {
            let mut listing = fut.await?;
            let mtimes = self.mtimes.lock().expect("mtimes");
            for entry in &mut listing.entries {
                let full = format!("{base}/{}", entry.name);
                if let Some(ms) = mtimes.get(&full) {
                    entry.modified_ms = Some(*ms);
                }
            }
            Ok(listing)
        })
    }

    fn stat(&self, caller: Caller, request: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> {
        let paths = request.paths.clone();
        let fut = self.inner.stat(caller, request);
        Box::pin(async move {
            let mut statuses = fut.await?;
            let mtimes = self.mtimes.lock().expect("mtimes");
            for (path, status) in paths.iter().zip(&mut statuses) {
                if let Some(ms) = mtimes.get(path) {
                    status.modified_ms = Some(*ms);
                }
            }
            Ok(statuses)
        })
    }

    fn create_dir(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        assert!(!request.path.starts_with("C:/old-home"), "old home must never be altered");
        self.inner.create_dir(caller, request)
    }

    fn rename(&self, caller: Caller, request: Rename) -> BoxFuture<'_, Result<(), Failure>> {
        assert!(!request.from.starts_with("C:/old-home") && !request.to.starts_with("C:/old-home"));
        self.inner.rename(caller, request)
    }

    fn remove(&self, caller: Caller, request: Remove) -> BoxFuture<'_, Result<(), Failure>> {
        assert!(!request.path.starts_with("C:/old-home"), "old files must never be removed");
        self.inner.remove(caller, request)
    }

    fn trash(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        assert!(!request.path.starts_with("C:/old-home"), "old files must never be trashed");
        self.inner.trash(caller, request)
    }

    fn known_dirs(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<KnownDirs, Failure>> {
        self.inner.known_dirs(caller, ())
    }
}

fn desk_with_timed_fs() -> (Desk, Arc<TimedFs>) {
    let desk = Desk::new();
    let timed = Arc::new(TimedFs::default());
    timed.inner.set_known(KnownDirs {
        pictures: Some("C:/Users/test/Pictures".to_owned()),
        ..KnownDirs::default()
    });
    desk.legacy.set_home(HOME);
    (desk, timed)
}

fn start_timed(desk: &Desk, timed: &Arc<TimedFs>) -> Fake<Screenshot> {
    desk.fake().serve::<FsV1>(timed.clone()).start()
}

fn history_json(fake: &Fake<Screenshot>) -> Vec<Value> {
    fake.saved()
        .and_then(|state| state["history"].as_array().cloned())
        .unwrap_or_default()
}

fn history_names(fake: &Fake<Screenshot>) -> Vec<String> {
    history_json(fake)
        .into_iter()
        .filter_map(|item| item["name"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn clean_computer_without_old_fuyu_marks_nothing() {
    let desk = Desk::new();
    let mut fake = desk.start();
    let state = fake.saved().unwrap_or_default();
    assert_eq!(state.get("imported"), None);
    assert!(!fake.wants_afresh());
    assert!(fake.rows(&page(), "history", 0, 10).is_empty());
}

#[test]
fn old_and_synced_settings_are_adopted_and_applied() {
    let desk = Desk::new();
    desk.legacy.set_home(HOME);
    desk.legacy.put(
        "fuyu-screenshot-settings",
        &json!({
            "shortcuts": { "region": "Alt+Q", "copy": "" },
            "printScreen": true,
            "delaySeconds": 10,
            "saveFolder": "  D:/Shots  ",
            "saveFormat": "webp",
            "fileName": "  {app}_{date}  ",
            "afterSelect": " toolbar ",
            "cardSeconds": 15,
            "historyDays": 30,
            "historyText": false,
            "restorePins": false,
            "askAi": true,
            "shortcutPanel": "collapsed",
            "shortcutCorner": "tr",
            "record": { "fps": 60, "format": "gif" }
        })
        .to_string(),
    );
    desk.legacy.put(
        "fuyu-screenshot-annotation",
        &json!({
            "color": "#0a84ff",
            "level": 2,
            "fill": "soft",
            "box": true,
            "recent": ["#123456"]
        })
        .to_string(),
    );
    desk.legacy.put("fuyu-settings", r#"{"screenshotGuides":false,"screenshotEnabled":true}"#);
    desk.legacy.put("fuyu-screenshot-beautify", r#"{"enabled":true,"background":"grape"}"#);
    desk.legacy.put("fuyu-screenshot-ask-consent", r#"["openai"]"#);

    let mut fake = desk.start();
    let carried = desk.legacy.carried();
    let expected = BTreeMap::from([
        ("boxed".to_owned(), json!(true)),
        ("cardSeconds".to_owned(), json!(15)),
        ("color".to_owned(), json!("007AFF")),
        ("delaySeconds".to_owned(), json!(10)),
        ("fileName".to_owned(), json!("{app}_{date}")),
        ("fill".to_owned(), json!("soft")),
        ("guides".to_owned(), json!(false)),
        ("historyDays".to_owned(), json!(30)),
        ("historyText".to_owned(), json!(false)),
        ("level".to_owned(), json!("thick")),
        ("printScreen".to_owned(), json!(true)),
        ("saveFolder".to_owned(), json!("D:/Shots")),
        ("saveFormat".to_owned(), json!("webp")),
        ("shortcutPanel".to_owned(), json!(true)),
    ]);
    assert_eq!(carried, expected);
    assert_eq!(desk.hotkey.held().len(), 1);
    assert_eq!(desk.hotkey.held()[0].accelerator, "PrintScreen");

    fake.command("region");
    let open = desk.pick.opens().remove(0);
    assert!(!open.guides, "guides came from fuyu-settings.screenshotGuides");
    assert!(!open.hints, "collapsed shortcutPanel starts hints hidden while keeping the setting on");
    assert_eq!(
        open.style,
        Some(Style {
            color: 0x0000_7aff,
            level: Level::Thick,
            fill: Fill::Soft,
            boxed: true,
        })
    );
    assert_eq!(fake.saved().expect("state")["imported"], json!(true));
    assert!(!fake.wants_afresh(), "settings without pictures do not ask for a restart");

    let pre_v2 = screenshot::old::carried(
        &BTreeMap::from([("fuyu-screenshot-settings".to_owned(), r#"{"cardSeconds":8,"afterSelect":"both"}"#.to_owned())]),
        false,
    );
    assert!(!pre_v2.settings.contains_key("cardSeconds"), "pre-v2 8 s default falls back to 3 s");
    assert_eq!(pre_v2.settings.get("afterSelect"), Some(&json!("both")));

    let explicit_v2 = screenshot::old::carried(
        &BTreeMap::from([("fuyu-screenshot-settings".to_owned(), r#"{"cardSeconds":8,"version":2}"#.to_owned())]),
        false,
    );
    assert_eq!(explicit_v2.settings.get("cardSeconds"), Some(&json!(8)));

    let custom = Desk::new();
    custom.legacy.set_home(HOME);
    custom.legacy.put(
        "fuyu-screenshot-annotation",
        &json!({ "color": "#12AB34", "level": 0 }).to_string(),
    );
    let mut custom_fake = custom.start();
    custom_fake.command("region");
    let custom_style = custom.pick.opens().remove(0).style.expect("style");
    assert_eq!((custom_style.color, custom_style.level), (0x0012_ab34, Level::Thin));
}

#[test]
fn newer_values_no_screenshot_history_beats_old_fallback_seven() {
    let desk = Desk::new();
    desk.legacy.set_home(HOME);
    desk.legacy.put("fuyu-screenshot-settings", r#"{"historyDays":7}"#);
    desk.fs.put(
        "C:/old-home/settings.json",
        json!({
            "app": "fuyu",
            "version": 1,
            "exportedAt": "2026-12-23T10:00:00.000Z",
            "keys": { "fuyu-screenshot-settings": "{\"historyDays\":7}" },
            "newerValues": {
                "exportedAt": "2026-12-22T10:00:00.000Z",
                "noScreenshotHistory": true
            }
        })
        .to_string(),
    );

    let mut fake = desk.start();
    assert_eq!(desk.legacy.carried().get("historyDays"), Some(&json!(0)));
    assert!(fake.texts(&page()).iter().any(|text| text == "没有保留截图历史"));
}

#[test]
fn old_history_kept_pictures_and_recognized_words_come_over_in_order() {
    let (desk, timed) = desk_with_timed_fs();
    let newest_png = make_png(800, 600, b"newest-data");
    let middle_png = make_png(640, 360, b"middle-data");
    let shared_png = make_png(400, 300, b"shared-kept-data");
    let old_kept_png = make_png(320, 240, b"old-kept-todo-image");
    let expired_png = make_png(200, 100, b"expired-ten-days-ago");
    let words_newest = r#"[[{"text":"Invoice","x":0.1,"y":0.1,"width":0.2,"height":0.1},{"text":"４２","x":0.4,"y":0.1,"width":0.1,"height":0.1}],[{"text":"第二行","x":0.1,"y":0.3,"width":0.3,"height":0.1}]]"#;

    timed.put_at("C:/old-home/screenshots/b_middle.png", middle_png.clone(), NOW - 2 * DAY_MS);
    timed.put("C:/old-home/screenshots/b_middle.words.json", "[]");
    timed.put("C:/old-home/screenshots/b_middle.thumb.txt", "data:image/png;base64,AAAA");

    timed.put_at("C:/old-home/screenshots/a_newest.png", newest_png.clone(), NOW - 1_000);
    timed.put("C:/old-home/screenshots/a_newest.words.json", words_newest);
    timed.put("C:/old-home/screenshots/a_newest.thumb.txt", "data:image/png;base64,BBBB");
    timed.put("C:/old-home/screenshots/orphan.thumb.txt", "data:image/png;base64,CCCC");
    timed.put("C:/old-home/screenshots/orphan.words.json", "[]");

    timed.put_at("C:/old-home/screenshots/c_shared.png", shared_png.clone(), NOW - 3 * DAY_MS);
    timed.put("C:/old-home/screenshots/c_shared.words.json", r#"[[{"text":"保留截图","x":0.0,"y":0.0,"width":0.5,"height":0.2}]]"#);
    timed.put_at("C:/old-home/screenshots/kept/c_shared.png", shared_png.clone(), NOW - DAY_MS);

    timed.put_at("C:/old-home/screenshots/kept/d_todo_old.png", old_kept_png.clone(), NOW - 25 * DAY_MS);

    timed.put_at("C:/old-home/screenshots/e_expired.png", expired_png.clone(), NOW - 10 * DAY_MS);
    timed.put("C:/old-home/screenshots/e_expired.words.json", r#"[[{"text":"过期","x":0.0,"y":0.0,"width":0.2,"height":0.2}]]"#);

    desk.ocr.set_text(fuyu_system_image::ocr::Recognized {
        text: "后台补识字".to_owned(),
        ..Default::default()
    });

    let mut fake = start_timed(&desk, &timed);
    assert!(fake.wants_afresh());
    assert_eq!(
        history_names(&fake),
        ["a_newest.png", "b_middle.png", "c_shared.png", "d_todo_old.png"]
    );

    let items = history_json(&fake);
    assert_eq!((items[0]["width"].as_u64(), items[0]["height"].as_u64()), (Some(800), Some(600)));
    assert_eq!(items[0]["text"], json!("Invoice４２\n第二行"));
    assert_eq!(items[0].get("kept"), None);

    assert_eq!(items[1]["text"], json!(""), "empty words.json stays empty without re-running OCR");
    assert_eq!(items[2]["text"], json!("保留截图"));
    assert_eq!(items[2]["kept"], json!(true));
    assert_eq!(items[2]["atMs"], json!(NOW - 3 * DAY_MS));

    assert_eq!(items[3]["kept"], json!(true), "kept pictures older than historyDays stay");
    assert_eq!(items[3]["text"], json!("后台补识字"), "pictures without words.json get read by background OCR");
    assert_eq!(desk.ocr.asked().len(), 1, "only the picture without words.json asked OCR");

    assert_eq!(timed.file("data/test-plugin/history/a_newest.png").as_deref(), Some(newest_png.as_slice()));
    assert_eq!(timed.file("data/test-plugin/history/b_middle.png").as_deref(), Some(middle_png.as_slice()));
    assert_eq!(timed.file("data/test-plugin/history/c_shared.png").as_deref(), Some(shared_png.as_slice()));
    assert_eq!(timed.file("data/test-plugin/history/d_todo_old.png").as_deref(), Some(old_kept_png.as_slice()));
    assert!(timed.file("data/test-plugin/history/e_expired.png").is_none());
    assert!(timed.file("data/test-plugin/history/a_newest.thumb.txt").is_none());

    assert_eq!(timed.file("C:/old-home/screenshots/a_newest.png").as_deref(), Some(newest_png.as_slice()));
    assert_eq!(timed.file("C:/old-home/screenshots/e_expired.png").as_deref(), Some(expired_png.as_slice()));
    assert_eq!(timed.read_count_for("e_expired.png"), 0, "expired files are never even read into memory");

    fake.type_into(&page(), "search", "invoice42");
    let matched: Vec<_> = fake.rows(&page(), "history", 0, 10).into_iter().map(|row| row.id).collect();
    assert_eq!(matched, ["a_newest.png"]);
}

#[test]
fn restarting_does_not_import_again_or_bring_back_deleted_items() {
    let (desk, timed) = desk_with_timed_fs();
    timed.put_at("C:/old-home/screenshots/one.png", make_png(100, 80, b"1"), NOW - 1_000);
    timed.put_at("C:/old-home/screenshots/two.png", make_png(100, 80, b"2"), NOW - 2_000);

    let mut fake = start_timed(&desk, &timed);
    assert_eq!(history_names(&fake), ["one.png", "two.png"]);
    act(&mut fake, &Act::Delete("one.png".to_owned()));
    assert_eq!(history_names(&fake), ["two.png"]);

    let saved = fake.stop();
    let again = desk.fake().serve::<FsV1>(timed.clone()).state(saved).start();
    assert_eq!(history_names(&again), ["two.png"]);
    assert!(!again.wants_afresh());
    assert!(timed.file("C:/old-home/screenshots/one.png").is_some());
}

#[test]
fn choices_already_made_in_new_version_are_not_overwritten() {
    let (desk, timed) = desk_with_timed_fs();
    desk.legacy.put(
        "fuyu-screenshot-settings",
        &json!({
            "saveFormat": "jpeg",
            "historyDays": 30,
            "shortcutPanel": "collapsed",
            "version": 2
        })
        .to_string(),
    );
    desk.legacy.put(
        "fuyu-screenshot-annotation",
        &json!({ "color": "#AF52DE", "level": 2 }).to_string(),
    );
    desk.legacy.choose("saveFormat");
    desk.legacy.choose("historyDays");
    desk.legacy.choose("color");

    timed.put_at("C:/old-home/screenshots/fresh.png", make_png(50, 50, b"fresh"), NOW - 1_000);
    timed.put_at("C:/old-home/screenshots/three_days.png", make_png(50, 50, b"old"), NOW - 3 * DAY_MS);

    let chosen_style = Style {
        color: 0x0034_c759,
        level: Level::Thin,
        fill: Fill::Solid,
        boxed: false,
    };
    let mut fake = desk
        .fake()
        .serve::<FsV1>(timed.clone())
        .setting("saveFormat", "webp")
        .setting("historyDays", 1)
        .setting("color", "34C759")
        .state(json!({ "hints": true, "style": chosen_style }))
        .start();

    let carried = desk.legacy.carried();
    assert!(!carried.contains_key("saveFormat"));
    assert!(!carried.contains_key("historyDays"));
    assert!(!carried.contains_key("color"));
    assert_eq!(carried.get("level"), Some(&json!("thick")));
    assert_eq!(history_names(&fake), ["fresh.png"], "new 1-day choice wins over old 30-day setting");

    fake.command("region");
    let open = desk.pick.opens().remove(0);
    assert!(open.hints, "existing user hints state is not overwritten by old collapsed panel");
    assert_eq!(open.style, Some(chosen_style));
}

#[test]
fn existing_new_history_merges_without_duplicating_or_overwriting() {
    let (desk, timed) = desk_with_timed_fs();
    let shared = make_png(120, 90, b"identical-bytes");
    let new_collision = make_png(200, 150, b"new-version-shot");
    let old_collision = make_png(160, 120, b"different-old-shot");
    let brand_new = make_png(300, 200, b"brand-new-shot");

    timed.put("data/test-plugin/history/shared.png", shared.clone());
    timed.put("data/test-plugin/history/clash.png", new_collision.clone());
    timed.put("data/test-plugin/history/brand_new.png", brand_new);

    timed.put_at("C:/old-home/screenshots/shared.png", shared, NOW - DAY_MS - 500);
    timed.put("C:/old-home/screenshots/shared.words.json", r#"[[{"text":"旧版文字","x":0.0,"y":0.0,"width":0.5,"height":0.2}]]"#);
    timed.put_at("C:/old-home/screenshots/clash.png", old_collision.clone(), NOW - 5_000);

    let initial = json!({
        "history": [
            { "name": "brand_new.png", "atMs": NOW - 1_000, "width": 300, "height": 200, "text": "最新" },
            { "name": "clash.png", "atMs": NOW - 2 * DAY_MS, "width": 200, "height": 150, "text": "新版的同名图" },
            { "name": "shared.png", "atMs": NOW - DAY_MS, "width": 120, "height": 90, "text": "新版改过的字" }
        ]
    });

    let mut fake = desk.fake().serve::<FsV1>(timed.clone()).state(initial).start();
    assert_eq!(
        history_names(&fake),
        ["brand_new.png", "clash_2.png", "shared.png", "clash.png"]
    );
    let items = history_json(&fake);
    let shared_entry = items.iter().find(|e| e["name"] == "shared.png").expect("shared");
    assert_eq!(shared_entry["text"], json!("新版改过的字"));
    assert_eq!(timed.file("data/test-plugin/history/clash.png").as_deref(), Some(new_collision.as_slice()));
    assert_eq!(timed.file("data/test-plugin/history/clash_2.png").as_deref(), Some(old_collision.as_slice()));
    let _ = fake.render(&page());
}

#[test]
fn interrupted_or_unreadable_migration_resumes_without_duplicates() {
    let (desk, timed) = desk_with_timed_fs();
    desk.legacy.put("fuyu-screenshot-settings", r#"{"historyDays":30,"version":2}"#);
    for index in 0..20_u64 {
        let name = format!("shot_{index:02}.png");
        let bytes = make_png(64, 64, format!("payload-{index}").as_bytes());
        timed.put_at(&format!("C:/old-home/screenshots/{name}"), bytes, NOW - (index + 1) * DAY_MS);
    }

    desk.legacy.set_incomplete(true);
    let half_settings = start_timed(&desk, &timed);
    assert!(history_names(&half_settings).is_empty());
    assert_eq!(half_settings.saved().unwrap_or_default().get("imported"), None);
    desk.legacy.set_incomplete(false);

    timed.fail_after(Some(10));
    let first_try = start_timed(&desk, &timed);
    let after_first = first_try.saved().expect("partial state").clone();
    assert_eq!(after_first.get("imported"), None, "I/O failure must not mark migration finished");
    let first_names = history_names(&first_try);
    assert_eq!(first_names.len(), 10);

    timed.fail_after(None);
    let resumed = desk.fake().serve::<FsV1>(timed.clone()).state(after_first).start();
    let final_state = resumed.saved().expect("final state");
    assert_eq!(final_state["imported"], json!(true));
    assert_eq!(final_state.get("importedFiles"), None);
    assert_eq!(final_state.get("pendingAdopted"), None);
    let all_names = history_names(&resumed);
    assert_eq!(all_names.len(), 20);
    assert_eq!(all_names.iter().collect::<BTreeSet<_>>().len(), 20);
    assert_eq!(timed.read_count_for("shot_00.png"), 1, "already imported files are not copied again on resume");
}

#[test]
fn large_batches_stream_in_pieces_and_yield_with_pace() {
    let (desk, timed) = desk_with_timed_fs();
    let big_payload = vec![0x5A_u8; 2 * (1 << 20) + 123_456];
    let big_png = make_png(1920, 1080, &big_payload);

    for index in 0..3_u64 {
        timed.put_at(
            &format!("C:/old-home/screenshots/big_{index}.png"),
            big_png.clone(),
            NOW - (index + 1) * 1_000,
        );
    }
    for index in 3..105_u64 {
        let small = make_png(32, 32, format!("s-{index}").as_bytes());
        timed.put_at(
            &format!("C:/old-home/screenshots/item_{index:03}.png"),
            small,
            NOW - (index + 1) * 1_000,
        );
    }

    let fake = start_timed(&desk, &timed);
    assert_eq!(history_names(&fake).len(), 100, "capped at 100 regular screenshots");
    assert!(timed.file("data/test-plugin/history/item_104.png").is_none(), "beyond 100th was never copied");
    assert_eq!(
        timed.file("data/test-plugin/history/big_0.png").as_deref(),
        Some(big_png.as_slice()),
        "multi-MiB screenshot streamed across write + append chunks intact"
    );
    let expected_waits = 100 / 8 + 3 * (big_png.len() / (1 << 20));
    assert!(
        desk.timer.waits().len() >= expected_waits && TURN_BYTES > 0,
        "Pace yielded {} times",
        desk.timer.waits().len()
    );
}

#[test]
fn damaged_pictures_and_words_are_skipped_without_crashing() {
    let desk = Desk::new();
    desk.legacy.set_home(HOME);
    desk.legacy.put("fuyu-screenshot-settings", "{not valid json");
    desk.legacy.put("fuyu-screenshot-annotation", "[]");

    desk.fs.put("C:/old-home/screenshots/Fuyu_2027-01-15_07-50-00.png", Vec::new());
    desk.fs.put("C:/old-home/screenshots/Fuyu_2027-01-15_07-51-00.png", b"not an image".to_vec());
    desk.fs.put("C:/old-home/screenshots/Fuyu_2027-01-15_07-52-00.png", b"\x89PNG\r\n\x1a\nbroken".to_vec());

    let good = make_png(300, 200, b"good");
    desk.fs.put("C:/old-home/screenshots/Fuyu_2027-01-15_07-55-00.png", good.clone());
    desk.fs.put("C:/old-home/screenshots/Fuyu_2027-01-15_07-55-00.words.json", b"{corrupt words".to_vec());

    desk.ocr.set_text(fuyu_system_image::ocr::Recognized {
        text: "重新识别成功".to_owned(),
        ..Default::default()
    });

    let mut fake = desk.start();
    assert_eq!(fake.saved().expect("state")["imported"], json!(true));
    assert_eq!(history_names(&fake), ["Fuyu_2027-01-15_07-55-00.png"]);
    assert_eq!(history_json(&fake)[0]["text"], json!("重新识别成功"));
    assert_eq!(
        desk.fs.file("data/test-plugin/history/Fuyu_2027-01-15_07-55-00.png").as_deref(),
        Some(good.as_slice())
    );
    assert_eq!(fake.rows(&page(), "history", 0, 10).len(), 1);
}
