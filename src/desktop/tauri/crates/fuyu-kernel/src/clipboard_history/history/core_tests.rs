use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Barrier, Mutex, OnceLock, PoisonError, Weak,
    },
    time::{Duration, Instant},
};

use serde_json::Value;

use super::{Captured, HistoryCore, HistoryHost, CAPTURED_HOST_EVENT, CHANGED_HOST_EVENT, HISTORY_CHANGED_EVENT};
use crate::{
    clipboard_history::{
        capture::ClipboardCapture,
        current_unix_millis,
        edit::text_hash,
        favorites_sync::{is_syncable_text, to_sync_doc},
        secrets::looks_like_secret,
        store::{open::open_history, preview_text, HISTORY_FILE_NAME, IMAGE_DIRECTORY_NAME},
        ClipboardHistoryItem, ClipboardHistorySettings, SecretHandling,
    },
    events::{EventSink, Target},
    reminders::RecordedReminders,
    runtime::{KernelEnv, KernelHooks},
    settings::MemorySettings,
};

const SYNC: &str = "sync";
const LONG: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Shell {
    core: OnceLock<Weak<HistoryCore>>,
    log: Mutex<Vec<(Target, String, Value)>>,
    sent_while_locked: AtomicUsize,
    flush_on_captured: AtomicBool,
    on_disk_when_announced: Mutex<Vec<String>>,
    history_path: PathBuf,
}

impl Shell {
    fn core(&self) -> Option<Arc<HistoryCore>> {
        self.core.get().and_then(Weak::upgrade)
    }

    fn record(&self, target: Target, name: &str, payload: Value) {
        if let Some(core) = self.core() {
            if core.state.try_lock().is_err() || core.last_edit.try_lock().is_err() {
                self.sent_while_locked.fetch_add(1, Ordering::SeqCst);
            }
            if name == CAPTURED_HOST_EVENT && self.flush_on_captured.load(Ordering::SeqCst) {
                core.flush().expect("flush");
                *self.on_disk_when_announced.lock().unwrap_or_else(PoisonError::into_inner) = ids_on_disk(&self.history_path);
            }
        }
        self.log.lock().unwrap_or_else(PoisonError::into_inner).push((target, name.to_owned(), payload));
    }

    fn take(&self) -> Vec<(Target, String, Value)> {
        std::mem::take(&mut *self.log.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn names(&self) -> Vec<String> {
        self.take().into_iter().map(|(_, name, _)| name).collect()
    }
}

struct Events(Arc<Shell>);

impl EventSink for Events {
    fn send(&self, target: Target, name: &str, payload: Value) {
        self.0.record(target, name, payload);
    }
}

struct Hooks(Arc<Shell>);

impl KernelHooks for Hooks {
    fn notify_sync_change(&self) {
        self.0.record(Target::Everywhere, SYNC, Value::Null);
    }
}

struct Host;

impl HistoryHost for Host {
    fn watching_changes(&self) -> bool {
        true
    }
}

struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Home {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fuyu-clip-core-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(IMAGE_DIRECTORY_NAME)).expect("temp dir");
        Self(dir)
    }

    fn history_path(&self) -> PathBuf {
        self.0.join(HISTORY_FILE_NAME)
    }

    fn open(&self, debounce: Duration) -> (Arc<HistoryCore>, Arc<Shell>) {
        let shell = Arc::new(Shell { history_path: self.history_path(), ..Shell::default() });
        let env = KernelEnv::new(
            Arc::new(Events(Arc::clone(&shell))),
            Arc::new(MemorySettings::new()),
            Arc::new(RecordedReminders::default()),
            Arc::new(Hooks(Arc::clone(&shell))),
        );
        let core = HistoryCore::new(env, Arc::new(Host), self.history_path(), self.0.join(IMAGE_DIRECTORY_NAME), debounce);
        core.ensure_loaded();
        let _ = shell.core.set(Arc::downgrade(&core));
        (core, shell)
    }

    fn files_hold(&self, needle: &str) -> bool {
        fn holds(dir: &Path, needle: &[u8]) -> bool {
            fs::read_dir(dir).expect("read dir").flatten().any(|entry| {
                let path = entry.path();
                if path.is_dir() {
                    return holds(&path, needle);
                }
                fs::read(&path).is_ok_and(|bytes| bytes.windows(needle.len()).any(|window| window == needle))
            })
        }
        holds(&self.0, needle.as_bytes())
    }
}

fn ids_on_disk(path: &Path) -> Vec<String> {
    open_history(path, current_unix_millis()).history.items.into_iter().map(|item| item.id).collect()
}

fn text(text: &str) -> ClipboardCapture {
    ClipboardCapture::Text { hash: text_hash(text), preview: preview_text(text), text: text.to_owned(), html: None }
}

fn image(side: usize, shade: u8) -> ClipboardCapture {
    let rgba = vec![shade; side * side * 4];
    ClipboardCapture::Image { hash: crate::clipboard_history::edit_image::image_hash(side, side, &rgba), width: side, height: side, rgba }
}

fn add(core: &HistoryCore, value: &str) -> String {
    core.insert_capture(text(value), None, false).expect("insert").expect("stored").id
}

fn items(core: &HistoryCore) -> Vec<ClipboardHistoryItem> {
    core.read(|state| state.items.clone()).expect("state")
}

fn ids(core: &HistoryCore) -> Vec<String> {
    items(core).into_iter().map(|item| item.id).collect()
}

fn secrets() -> Vec<String> {
    vec![
        ["gh", "p_", "aBcDeFgHiJkLmNoPqRsTuVwXyZ012345"].concat(),
        "Q3x9Lm2Pz7Rt5Wv8Ny4Bk6Hj1Df0Gs3Ac".to_owned(),
        "4111 1111 1111 1111".to_owned(),
    ]
}

#[test]
fn a_skipped_secret_reaches_neither_the_files_nor_an_event_nor_the_caller() {
    let home = Home::new("skip");
    let (core, shell) = home.open(LONG);
    add(&core, "ordinary text");
    shell.take();
    for secret in secrets() {
        assert!(looks_like_secret(&secret));
        assert_eq!(core.capture(text(&secret), None, false, false, SecretHandling::Skip), Ok(Captured::Skipped));
        assert!(shell.take().is_empty());
        core.checkpoint().expect("checkpoint");
        assert!(!home.files_hold(&secret));
        assert!(!serde_json::to_string(&core.snapshot().expect("snapshot")).expect("json").contains(&secret));
    }
    assert!(home.files_hold("ordinary text"));
    core.shutdown();
}

#[test]
fn a_masked_secret_is_masked_before_it_is_stored_announced_or_offered_to_other_devices() {
    let home = Home::new("mask");
    let (core, shell) = home.open(LONG);
    for secret in secrets() {
        let stored = core.capture(text(&secret), None, false, false, SecretHandling::Mask).expect("capture");
        let Captured::Stored { inserted: Some(inserted), shared: None } = stored else { panic!("a secret must be stored masked and never shared") };
        let item = core.find_item(&inserted.id).expect("item");
        assert!(item.masked);
        assert!(!item.preview.contains(&secret));
        assert_eq!(item.text.as_deref(), Some(secret.as_str()));
        assert!(!is_syncable_text(&item));
        core.toggle_favorite(&inserted.id).expect("favorite");
        let (all, tombstones) = core.favorites_for_sync().expect("favorites");
        assert!(to_sync_doc(&all, &tombstones, "device").entries.is_empty());
        let events = shell.take();
        assert!(events.iter().any(|(_, name, payload)| name == CAPTURED_HOST_EVENT && payload["masked"] == true));
        assert!(events.iter().all(|(_, name, _)| name != SYNC));
        assert!(events.iter().all(|(_, _, payload)| !payload.to_string().contains(&secret)));
    }
    core.shutdown();
}

#[test]
fn ordinary_text_is_offered_to_other_devices_only_when_it_is_neither_private_nor_remote() {
    let home = Home::new("offer");
    let (core, shell) = home.open(LONG);
    let shared = |value: &str, private: bool, remote: bool| match core.capture(text(value), None, private, remote, SecretHandling::Mask) {
        Ok(Captured::Stored { shared, .. }) => shared,
        other => panic!("not stored: {other:?}"),
    };
    assert_eq!(shared("plain", false, false).as_deref(), Some("plain"));
    assert_eq!(shared("private", true, false), None);
    assert_eq!(shared("remote", false, true), None);
    let announced = shell.take().into_iter().filter(|(_, name, _)| name == CAPTURED_HOST_EVENT).count();
    assert_eq!(announced, 2);
    core.shutdown();
}

#[test]
fn a_capture_is_queued_for_disk_before_it_is_announced() {
    let home = Home::new("order");
    let (core, shell) = home.open(LONG);
    shell.flush_on_captured.store(true, Ordering::SeqCst);
    let id = add(&core, "first things first");
    assert_eq!(*shell.on_disk_when_announced.lock().unwrap(), [id]);
    let sent: Vec<(Target, String)> = shell.take().into_iter().map(|(target, name, _)| (target, name)).collect();
    assert_eq!(
        sent,
        [
            (Target::PluginHost, CAPTURED_HOST_EVENT.to_owned()),
            (Target::Everywhere, HISTORY_CHANGED_EVENT.to_owned()),
            (Target::PluginHost, CHANGED_HOST_EVENT.to_owned()),
        ]
    );
    core.shutdown();
}

#[test]
fn a_flushed_change_survives_a_reopen_and_an_unflushed_one_lands_after_the_debounce() {
    let home = Home::new("reopen");
    let (core, _) = home.open(LONG);
    let id = add(&core, "kept by flush");
    core.set_note(&id, "note #tag").expect("note");
    core.flush().expect("flush");
    assert_eq!(ids_on_disk(&home.history_path()), [id.as_str()]);
    core.shutdown();
    drop(core);

    let (core, _) = home.open(Duration::from_millis(100));
    let reopened = core.find_item(&id).expect("item");
    assert_eq!((reopened.text.as_deref(), reopened.note.as_str(), reopened.tags.clone()), (Some("kept by flush"), "note", vec!["tag".to_owned()]));
    let later = add(&core, "kept by the debounce");
    let deadline = Instant::now() + Duration::from_secs(10);
    while ids_on_disk(&home.history_path()).len() < 2 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(ids_on_disk(&home.history_path()), [later, id]);
    core.shutdown();
}

#[test]
fn a_capture_that_comes_before_the_load_is_added_to_the_stored_history() {
    let home = Home::new("early");
    let (core, _) = home.open(LONG);
    let stored = add(&core, "from last time");
    core.shutdown();
    let core = HistoryCore::new(core.env.clone(), Arc::new(Host), home.history_path(), home.0.join(IMAGE_DIRECTORY_NAME), LONG);
    let early = add(&core, "copied right away");
    assert!(core.is_loaded());
    core.flush().expect("flush");
    assert_eq!(ids(&core), [early.clone(), stored.clone()]);
    assert_eq!(ids_on_disk(&home.history_path()), [early, stored]);
    core.shutdown();
}

#[test]
fn a_change_made_after_shutdown_is_still_written() {
    let home = Home::new("closed");
    let (core, _) = home.open(LONG);
    let first = add(&core, "before");
    core.shutdown();
    assert_eq!(ids_on_disk(&home.history_path()), [first.as_str()]);
    let second = add(&core, "after");
    assert_eq!(ids_on_disk(&home.history_path()), [second, first]);
}

#[test]
fn nothing_is_announced_while_a_lock_is_held_and_sync_hears_last() {
    let home = Home::new("locks");
    let (core, shell) = home.open(LONG);
    let id = add(&core, "one");
    let other = add(&core, "two");
    shell.take();
    let changed = [HISTORY_CHANGED_EVENT, CHANGED_HOST_EVENT];
    let synced = [HISTORY_CHANGED_EVENT, CHANGED_HOST_EVENT, SYNC];

    core.toggle_favorite(&id).expect("favorite");
    assert_eq!(shell.names(), synced);
    core.set_note(&id, "n").expect("note");
    assert_eq!(shell.names(), synced);
    core.set_pin_key(&id, Some("K".into())).expect("pin");
    assert_eq!(shell.names(), synced);
    core.set_pin_order(std::slice::from_ref(&id)).expect("order");
    assert_eq!(shell.names(), synced);
    core.edit_text(&id, "one, edited").expect("edit");
    assert_eq!(shell.names(), synced);
    core.undo_edit(&id).expect("undo");
    assert_eq!(shell.names(), synced);
    core.delete_items(std::slice::from_ref(&id)).expect("delete");
    assert_eq!(shell.names(), synced);
    core.restore_items(std::slice::from_ref(&id)).expect("restore");
    assert_eq!(shell.names(), synced);
    core.delete_items(std::slice::from_ref(&other)).expect("delete");
    assert_eq!(shell.names(), changed);
    let snapshot = core.save_snippet(None, "title", "snippet").expect("snippet");
    assert_eq!(shell.names(), synced);
    core.delete_snippet(&snapshot.snippets[0].id).expect("delete snippet");
    assert_eq!(shell.names(), synced);
    core.delete_snippet("gone").expect("nothing to delete");
    assert_eq!(shell.names(), changed);
    core.apply_settings(ClipboardHistorySettings::default()).expect("settings");
    assert!(shell.names().is_empty());
    core.mirror_enabled(false);
    assert_eq!(shell.names(), changed);
    let picture = core.insert_capture(image(4, 10), None, false).expect("image").expect("stored").id;
    shell.take();
    core.replace_image(&picture, 5, 5, vec![20; 100]).expect("replace");
    assert_eq!(shell.names(), changed);
    core.clear().expect("clear");
    assert_eq!(shell.names(), changed);
    assert_eq!(shell.sent_while_locked.load(Ordering::SeqCst), 0);
    core.shutdown();
}

#[test]
fn the_files_of_a_deleted_image_stay_until_the_undo_is_over() {
    let home = Home::new("undo");
    let (core, _) = home.open(LONG);
    let id = core.insert_capture(image(6, 90), None, false).expect("image").expect("stored").id;
    let picture = core.find_item(&id).expect("item").image.expect("image");
    let there = || Path::new(&picture.original_path).exists() && Path::new(&picture.thumbnail_path).exists();
    let generation = || core.delete_generation.load(Ordering::SeqCst);

    core.delete_items(std::slice::from_ref(&id)).expect("delete");
    let first = generation();
    assert!(there());
    core.restore_items(std::slice::from_ref(&id)).expect("restore");
    core.forget_deleted(first);
    assert_eq!(ids(&core), [id.as_str()]);
    assert!(there());

    core.delete_items(std::slice::from_ref(&id)).expect("delete again");
    core.forget_deleted(first);
    assert!(there());
    core.forget_deleted(generation());
    assert!(!there());
    core.restore_items(&[id]).expect("too late");
    assert!(ids(&core).is_empty());
    core.shutdown();
}

#[test]
fn copying_the_same_thing_again_moves_it_up_instead_of_adding_it() {
    let home = Home::new("again");
    let (core, _) = home.open(LONG);
    let first = add(&core, "first");
    let second = add(&core, "second");
    assert_eq!(core.insert_capture(text("second"), None, false).expect("repeat"), None);
    assert_eq!(add(&core, "first"), first);
    assert_eq!(ids(&core), [first.clone(), second.clone()]);
    let item = core.find_item(&second).expect("item");
    core.note_copied(&item).expect("copied");
    assert_eq!(ids(&core), [second, first]);
    core.shutdown();
}

#[test]
fn captures_deletions_edits_and_sync_at_the_same_time_lose_and_repeat_nothing() {
    const WRITERS: usize = 3;
    const EACH: usize = 60;
    let home = Home::new("together");
    let (core, _) = home.open(Duration::from_millis(5));
    core.apply_settings(ClipboardHistorySettings { max_items: 500, retention_days: 0, ..ClipboardHistorySettings::default() }).expect("settings");
    let doomed: Vec<String> = (0..40).map(|index| add(&core, &format!("doomed {index}"))).collect();
    let starred: Vec<String> = (0..20).map(|index| add(&core, &format!("starred {index}"))).collect();
    let start = Barrier::new(WRITERS + 3);
    let writing = AtomicUsize::new(WRITERS);
    let merged = AtomicUsize::new(0);

    let captured: Vec<String> = std::thread::scope(|scope| {
        let writers: Vec<_> = (0..WRITERS)
            .map(|writer| {
                let (core, start, writing) = (&core, &start, &writing);
                scope.spawn(move || {
                    start.wait();
                    let stored: Vec<String> = (0..EACH).map(|index| add(core, &format!("writer {writer} item {index}"))).collect();
                    writing.fetch_sub(1, Ordering::SeqCst);
                    stored
                })
            })
            .collect();
        scope.spawn(|| {
            start.wait();
            for ids in doomed.chunks(2) {
                core.delete_items(ids).expect("delete");
            }
        });
        scope.spawn(|| {
            start.wait();
            for id in &starred {
                core.toggle_favorite(id).expect("favorite");
                core.set_note(id, "kept").expect("note");
            }
        });
        scope.spawn(|| {
            start.wait();
            loop {
                let last = writing.load(Ordering::SeqCst) == 0;
                let (items, tombstones) = core.favorites_for_sync().expect("load");
                let doc = to_sync_doc(&items, &tombstones, "device");
                let seen: Vec<_> = items.iter().map(|item| (item.id.clone(), item.favorite, item.updated_at.clone())).collect();
                if core.replace_favorites_from_sync(&seen, &tombstones, &doc).is_ok() {
                    merged.fetch_add(1, Ordering::SeqCst);
                    if last {
                        break;
                    }
                }
            }
        });
        writers.into_iter().flat_map(|writer| writer.join().expect("writer")).collect()
    });

    assert!(merged.load(Ordering::SeqCst) > 0);
    core.flush().expect("flush");
    let expected: HashSet<String> = captured.iter().chain(&starred).cloned().collect();
    assert_eq!(expected.len(), WRITERS * EACH + starred.len());
    for left in [ids(&core), ids_on_disk(&home.history_path())] {
        assert_eq!(left.len(), expected.len());
        assert_eq!(left.into_iter().collect::<HashSet<_>>(), expected);
    }
    let on_disk = open_history(&home.history_path(), current_unix_millis()).history;
    for id in &starred {
        let item = on_disk.items.iter().find(|item| item.id == *id).expect("starred");
        assert!(item.favorite);
        assert_eq!(item.note, "kept");
    }
    core.shutdown();
}

#[test]
fn a_sync_result_computed_from_an_older_list_is_refused() {
    let home = Home::new("stale");
    let (core, _) = home.open(LONG);
    let id = add(&core, "before the merge");
    let (items, tombstones) = core.favorites_for_sync().expect("load");
    let doc = to_sync_doc(&items, &tombstones, "device");
    let seen: Vec<_> = items.iter().map(|item| (item.id.clone(), item.favorite, item.updated_at.clone())).collect();
    let late = add(&core, "copied during the merge");
    assert!(core.replace_favorites_from_sync(&seen, &tombstones, &doc).is_err());
    assert_eq!(ids(&core), [late, id]);
    core.shutdown();
}

#[test]
fn expired_secrets_and_cleared_entries_leave_but_favorites_stay() {
    let home = Home::new("expire");
    let (core, _) = home.open(LONG);
    let mut settings = ClipboardHistorySettings::default();
    settings.privacy.secret_expiry_minutes = 10;
    core.apply_settings(settings).expect("settings");
    let [gone, kept, _] = <[String; 3]>::try_from(secrets()).expect("three secrets").map(|secret| core.insert_capture(text(&secret), None, true).expect("insert").expect("stored").id);
    core.toggle_favorite(&kept).expect("favorite");
    let plain = add(&core, "plain");
    let now = current_unix_millis();
    core.expire_secrets(now);
    assert!(ids(&core).contains(&gone));
    core.expire_secrets(now + 11 * 60_000);
    assert_eq!(ids(&core), [plain.clone(), kept.clone()]);
    core.forget_cleared(now);
    assert_eq!(ids(&core), [kept.as_str()]);
    core.forget_cleared(now);
    assert_eq!(ids(&core), [kept]);
    core.shutdown();
}

#[test]
fn an_export_can_be_imported_into_an_empty_history_without_repeats() {
    let source = Home::new("export");
    let (core, _) = source.open(LONG);
    let written = add(&core, "exported");
    let picture = core.insert_capture(image(8, 30), None, false).expect("image").expect("stored").id;
    core.save_snippet(None, "", "a snippet").expect("snippet");
    let file = core.export(Some(source.0.clone())).expect("export");
    assert_eq!(core.export(None).expect_err("no folder").code(), "file.noDownloads");
    core.shutdown();

    let target = Home::new("import");
    let (core, _) = target.open(LONG);
    let content = fs::read_to_string(file).expect("exported file");
    let report = core.import(&content).expect("import");
    assert_eq!((report.items, report.snippets), (2, 1));
    let again = core.import(&content).expect("import again");
    assert_eq!((again.items, again.snippets), (0, 0));
    assert_eq!(ids(&core).into_iter().collect::<HashSet<_>>(), HashSet::from([written, picture.clone()]));
    let image = core.find_item(&picture).expect("picture").image.expect("image");
    assert!(Path::new(&image.original_path).starts_with(&target.0));
    assert!(Path::new(&image.original_path).exists());
    assert_eq!(ids_on_disk(&target.history_path()).len(), 2);
    core.shutdown();
}

#[test]
fn startup_image_sweep_keeps_newly_persisted_images_while_removing_prior_orphans() {
    let home = Home::new("sweep-race");
    let (first, _) = home.open(LONG);
    let kept_id = first.insert_capture(image(4, 10), None, false).expect("image").expect("stored").id;
    let kept_img = first.find_item(&kept_id).expect("item").image.expect("image");
    first.flush().expect("flush");
    first.shutdown();

    let image_dir = home.0.join(IMAGE_DIRECTORY_NAME);
    let orphan = image_dir.join("orphan-from-last-run.png");
    fs::write(&orphan, b"stale").expect("write orphan");
    let old_time = std::time::SystemTime::now() - Duration::from_secs(60);
    for path in [&orphan, Path::new(&kept_img.original_path), Path::new(&kept_img.thumbnail_path)] {
        fs::OpenOptions::new()
            .write(true)
            .open(path)
            .expect("open for mtime")
            .set_modified(old_time)
            .expect("set old mtime");
    }

    let shell = Arc::new(Shell { history_path: home.history_path(), ..Shell::default() });
    let env = KernelEnv::new(
        Arc::new(Events(Arc::clone(&shell))),
        Arc::new(MemorySettings::new()),
        Arc::new(RecordedReminders::default()),
        Arc::new(Hooks(Arc::clone(&shell))),
    );
    let second = HistoryCore::new(env, Arc::new(Host), home.history_path(), image_dir, LONG);
    let fresh_img = second
        .persist_image("freshcapture123456789012", 2, 2, vec![255; 16])
        .expect("persist fresh image");
    second.ensure_loaded();

    let deadline = Instant::now() + Duration::from_secs(5);
    while orphan.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!orphan.exists(), "prior orphan image should be swept");
    assert!(Path::new(&kept_img.original_path).exists());
    assert!(Path::new(&kept_img.thumbnail_path).exists());
    assert!(Path::new(&fresh_img.original_path).exists(), "newly persisted image was deleted by startup sweep");
    assert!(Path::new(&fresh_img.thumbnail_path).exists(), "newly persisted thumbnail was deleted by startup sweep");
    second.shutdown();
}

#[test]
fn plugin_favorite_and_remove_are_idempotent_emit_changed_and_protect_masked_entries() {
    let home = Home::new("plugin-write");
    let (core, shell) = home.open(LONG);
    let plain = add(&core, "hello plugin");
    let secret = core.insert_capture(text("hunter2"), None, true).expect("insert").expect("stored").id;
    let img = core.insert_capture(image(4, 20), None, false).expect("image").expect("stored").id;
    let img_hash = core.find_item(&img).expect("img item").hash;
    assert_eq!(core.find_id_by_hash(&img_hash).as_deref(), Some(img.as_str()));

    let events_before = shell.log.lock().expect("events").len();
    core.set_favorite_for_plugin(&plain, true).expect("favorite on");
    assert!(core.find_item(&plain).expect("plain").favorite);
    let events_after_first = shell.log.lock().expect("events").len();
    assert!(events_after_first > events_before);

    core.set_favorite_for_plugin(&plain, true).expect("idempotent favorite on");
    assert_eq!(shell.log.lock().expect("events").len(), events_after_first);

    core.set_favorite_for_plugin(&plain, false).expect("favorite off");
    assert!(!core.find_item(&plain).expect("plain").favorite);

    assert_eq!(core.set_favorite_for_plugin(&secret, true).err().map(|e| e.code).as_deref(), Some("masked"));
    assert_eq!(core.set_favorite_for_plugin("missing-id", true).err().map(|e| e.code).as_deref(), Some("not-found"));
    assert_eq!(core.remove_for_plugin(&secret).err().map(|e| e.code).as_deref(), Some("masked"));
    assert_eq!(core.remove_for_plugin("missing-id").err().map(|e| e.code).as_deref(), Some("not-found"));

    core.remove_for_plugin(&plain).expect("remove plain");
    assert!(core.find_item(&plain).is_err());
    assert!(core.find_item(&secret).is_ok());
    core.shutdown();
}

#[test]
fn plugin_remove_rejects_favorite_entries_while_island_delete_still_removes_them() {
    let home = Home::new("plugin-remove-favorite");
    let (core, _) = home.open(LONG);
    let fav_plugin = add(&core, "keep favorite from plugin");
    let fav_island = add(&core, "delete favorite from island");
    core.set_favorite_for_plugin(&fav_plugin, true).expect("favorite plugin item");
    core.set_favorite_for_plugin(&fav_island, true).expect("favorite island item");

    assert_eq!(core.remove_for_plugin(&fav_plugin).err().map(|e| e.code).as_deref(), Some("favorite"));
    assert!(core.find_item(&fav_plugin).is_ok());

    core.set_favorite_for_plugin(&fav_plugin, false).expect("unfavorite plugin item");
    core.remove_for_plugin(&fav_plugin).expect("remove after unfavorite");
    assert!(core.find_item(&fav_plugin).is_err());

    core.delete_items(std::slice::from_ref(&fav_island)).expect("island delete favorite");
    assert!(core.find_item(&fav_island).is_err());
    core.shutdown();
}

#[test]
fn a_sync_round_puts_snippets_on_disk_before_it_remembers_them_as_synced() {
    use crate::{
        events::RecordedEvents,
        sync::{
            base,
            categories::{snippets::Snippets, Category},
            config::{self, SyncBackendKind, SyncCategory, SyncConfig},
            engine::{SyncService, SyncServiceConfig},
            platform::SyncPlatform,
            status::SyncPhase,
        },
    };

    struct OnlySnippets(Arc<HistoryCore>);

    impl SyncPlatform for OnlySnippets {
        fn build_categories(&self, _home: &Path, _data_home: &Path, device_id: &str, _config: &SyncConfig) -> Vec<Box<dyn Category>> {
            let core = Arc::clone(&self.0);
            vec![Box::new(Snippets::new(Box::new(move || Ok(Arc::clone(&core))), device_id))]
        }
    }

    let home = Home::new("sync-flush");
    let (core, _) = home.open(LONG);
    core.save_snippet(None, "", "typed just now").expect("snippet");
    let (cloud, sync_home) = (home.0.join("cloud"), home.0.join("sync"));
    for dir in [&cloud, &sync_home] {
        fs::create_dir_all(dir).expect("dir");
    }
    let config = SyncConfig { backend: Some(SyncBackendKind::Folder), folder: Some(cloud.to_string_lossy().into_owned()), categories: vec![SyncCategory::Snippets], ..SyncConfig::default() };
    config::save(&sync_home, &config).expect("config");
    let service = SyncService::new(
        SyncServiceConfig { home: sync_home.clone(), data_home: home.0.clone(), app_version: "1.0.0".into(), device_id: Some("devicea".into()) },
        Arc::new(RecordedEvents::default()),
        Arc::new(OnlySnippets(Arc::clone(&core))),
    );
    assert_eq!(service.run_round_blocking().expect("round").phase, SyncPhase::Idle);
    assert!(base::load(&sync_home.join(base::DIR_NAME), "snippets").expect("base").is_some());
    let on_disk = open_history(&home.history_path(), current_unix_millis()).history.snippets;
    assert_eq!(on_disk.iter().map(|snippet| snippet.text.as_str()).collect::<Vec<_>>(), ["typed just now"]);
    core.shutdown();
}

#[test]
fn the_limit_neither_removes_favorites_nor_keeps_new_copies_out() {
    let home = Home::new("limit");
    let (core, _) = home.open(LONG);
    let starred: Vec<String> = (0..7).map(|index| add(&core, &format!("starred {index}"))).collect();
    for id in &starred {
        core.toggle_favorite(id).expect("favorite");
    }
    core.apply_settings(ClipboardHistorySettings { max_items: 5, ..ClipboardHistorySettings::default() }).expect("settings");
    let plain: Vec<String> = (0..6).map(|index| add(&core, &format!("plain {index}"))).collect();
    let expected: Vec<String> = plain[1..].iter().rev().chain(starred.iter().rev()).cloned().collect();
    assert_eq!(ids(&core), expected);
    core.shutdown();
}

#[test]
fn an_image_copied_again_after_it_was_deleted_keeps_its_files() {
    let home = Home::new("recopied");
    let (core, _) = home.open(LONG);
    let copy = || core.insert_capture(image(6, 90), None, false).expect("image").expect("stored").id;
    let there = |id: &str| {
        let picture = core.find_item(id).expect("item").image.expect("image");
        Path::new(&picture.original_path).exists() && Path::new(&picture.thumbnail_path).exists()
    };

    let first = copy();
    add(&core, "in between");
    core.delete_items(&[first]).expect("delete");
    std::thread::sleep(Duration::from_millis(5));
    let second = copy();
    core.forget_deleted(core.delete_generation.load(Ordering::SeqCst));
    assert!(there(&second));

    add(&core, "in between again");
    core.delete_items(&[second]).expect("delete again");
    std::thread::sleep(Duration::from_millis(5));
    let third = copy();
    let text = add(&core, "unrelated");
    core.delete_items(&[text]).expect("delete something else");
    assert!(there(&third));
    core.shutdown();
}

#[test]
fn copying_an_image_whose_files_are_gone_writes_them_again() {
    let home = Home::new("repair");
    let (core, _) = home.open(LONG);
    let id = core.insert_capture(image(6, 90), None, false).expect("image").expect("stored").id;
    let picture = core.find_item(&id).expect("item").image.expect("image");
    fs::remove_file(&picture.original_path).expect("remove the image");
    add(&core, "in between");
    let again = core.insert_capture(image(6, 90), None, false).expect("image").expect("stored").id;
    assert_eq!(again, id);
    assert!(Path::new(&picture.original_path).exists());
    core.shutdown();
}

#[test]
fn importing_the_original_of_an_edited_entry_gives_it_an_id_of_its_own() {
    let home = Home::new("import-edited");
    let (core, _) = home.open(LONG);
    let id = add(&core, "before the edit");
    let file = core.export(Some(home.0.clone())).expect("export");
    core.edit_text(&id, "after the edit").expect("edit");
    let report = core.import(&fs::read_to_string(file).expect("exported file")).expect("import");
    assert_eq!(report.items, 1);
    assert_eq!(ids_on_disk(&home.history_path()).len(), 2);
    core.delete_items(&[id]).expect("delete");
    let left: Vec<_> = items(&core).into_iter().map(|item| item.text).collect();
    assert_eq!(left, [Some("before the edit".to_owned())]);
    core.shutdown();
}
