use std::sync::Arc;

use clipboard_history::{Act, History, LIST};
use fuyu_contracts_clipboard::HistoryV1;
use fuyu_plugin::api::{Contract, Inbound, raw};
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::{Plugin, Point, Surface};
use fuyu_system_base::blob::{BlobV1, FakeBlob};
use fuyu_system_base::timer::{Due, FakeTimer, TimerV1};
use fuyu_system_data::db::{DbV1, FakeDb, Page, Value};
use fuyu_contracts_search::source::{Asked, FakeSources, Look, Run, SearchSourceV1, Who};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_input::clipboard::{Change, ClipboardV1, Content, Current, Data, FakeClipboard, Kind, Program};
use fuyu_system_input::paste::{App, FakePasting, Paste, PasteV1, Pasted};
use serde_json::json;

const MANIFEST: &str = include_str!("../Cargo.toml");
const OLD: &str = include_str!("samples/old-items.json");
const OWN: &str = "test-plugin";

#[derive(Default)]
struct World {
    clipboard: Arc<FakeClipboard>,
    blob: Arc<FakeBlob>,
    fs: Arc<FakeFs>,
    db: Arc<FakeDb>,
    timer: Arc<FakeTimer>,
    paste: Arc<FakePasting>,
    seq: u64,
}

fn clipboard_with_nothing() -> Arc<FakeClipboard> {
    Arc::new(FakeClipboard::default())
}

impl World {
    fn new() -> Self {
        Self { clipboard: clipboard_with_nothing(), ..Self::default() }
    }

    fn fake(&self) -> Fake<History> {
        Fake::new()
            .manifest(MANIFEST)
            .setting("copyCardContent", true)
            .serve::<ClipboardV1>(self.clipboard.clone())
            .serve::<BlobV1>(self.blob.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<DbV1>(self.db.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<PasteV1>(self.paste.clone())
    }

    fn copy(&mut self, fake: &mut Fake<History>, change: Change) {
        self.seq += 1;
        let change = Change { seq: self.seq, at_ms: i64::try_from(fake.now()).unwrap(), ..change };
        assert_eq!(fake.emit(ClipboardV1::watch(), &change), 1, "the plugin listens to the clipboard");
        fake.pass(3_000);
    }

    fn text(&mut self, fake: &mut Fake<History>, text: &str) {
        self.copy(fake, text_change(text));
    }

    fn stored(&self) -> String {
        let cells = self.db.ran().into_iter().flat_map(|statement| statement.params);
        cells
            .filter_map(|value| match value {
                Value::Text(text) => Some(text),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn released(&self, id: u64) -> bool {
        let again = fuyu_system_base::blob::Id { id };
        let owner = fuyu_plugin::api::Caller::of(&Arc::from(OWN));
        let mut size = fuyu_system_base::blob::Blob::size(&*self.blob, owner, again);
        let waker = std::task::Waker::noop();
        matches!(size.as_mut().poll(&mut std::task::Context::from_waker(waker)), std::task::Poll::Ready(Err(_)))
    }
}

fn text_change(text: &str) -> Change {
    Change { kinds: vec![Kind::Text], content: Content::text(text), ..Change::default() }
}

fn page() -> Surface {
    Surface::page("main")
}

fn titles(fake: &mut Fake<History>) -> Vec<String> {
    fake.rows(&page(), LIST, 0, 60)
        .iter()
        .map(|row| row.title.iter().map(|span| span.text.as_str()).collect())
        .collect()
}

fn ids(fake: &mut Fake<History>) -> Vec<String> {
    fake.rows(&page(), LIST, 0, 60).into_iter().map(|row| row.id).collect()
}

fn ring(fake: &mut Fake<History>, id: &str) {
    let now = i64::try_from(fake.now()).unwrap();
    let due = Due { id: id.to_owned(), seq: 1, due_ms: now, fired_ms: now, missed: false };
    fake.emit(TimerV1::due(), &due);
}

fn act(fake: &mut Fake<History>, act: &Act, value: Option<&str>) {
    let action = fuyu_plugin::view::Action::of(act);
    let act = fuyu_plugin::api::UserAct { action, value: value.map(Into::into), ..Default::default() };
    fake.act(&page(), act);
}

#[test]
fn both_languages_say_the_same_things() {
    assert_texts(History::TEXT);
}

#[test]
fn what_is_copied_is_listed_stored_and_flashed_on_the_island() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "hello\n  world");
    world.text(&mut fake, "second");
    assert_eq!(titles(&mut fake), ["second", "hello world"]);
    assert!(world.stored().contains("hello\\n  world"));
    assert_eq!(fake.trail("copied").map(|trail| trail.text), Some("second".to_owned()));
    assert_eq!(fake.saved().and_then(|state| state["seen"].as_u64()), Some(2));
    let secure = world.db.ran().iter().any(|statement| statement.sql == "PRAGMA secure_delete=ON");
    assert!(secure);
}

#[test]
fn the_same_text_again_moves_up_instead_of_doubling() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "one");
    world.text(&mut fake, "two");
    world.text(&mut fake, "one");
    assert_eq!(titles(&mut fake), ["one", "two"]);
}

#[test]
fn what_is_marked_not_to_be_recorded_is_never_kept_whatever_the_settings_say() {
    let mut world = World::new();
    let mut fake = world
        .fake()
        .setting("secrets", "keep")
        .setting("skipSensitive", false)
        .setting("excludedApps", json!([]))
        .start();
    world.text(&mut fake, "before");

    world.copy(&mut fake, Change { private: true, ..Change::default() });

    let blob = world.blob.put(OWN, b"blob-password".to_vec());
    let content = Content { text: Some(Data::Inline("hunter2-password".to_owned())), html: Some(Data::Blob(blob)), ..Content::default() };
    world.copy(&mut fake, Change { private: true, kinds: vec![Kind::Text], content, ..Change::default() });

    ring(&mut fake, "forget");
    assert_eq!(titles(&mut fake), ["before"], "a private copy is neither listed nor taken for a cleared clipboard");
    let kept = world.stored();
    assert!(!kept.contains("hunter2") && !kept.contains("blob-password"));
    assert!(!fake.saved().map(ToString::to_string).unwrap_or_default().contains("hunter2"));
    assert_eq!(fake.trail("copied").map(|trail| trail.text), Some("before".to_owned()));
    assert!(world.released(blob));
}

#[test]
fn a_secret_is_masked_by_default_and_skipped_when_asked() {
    let key = "ghp_aBcDeFgHiJkLmNoPqRsTuVwXyZ012345";
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, key);
    assert_eq!(titles(&mut fake), ["ghp_••••••••"]);
    assert_eq!(fake.trail("copied").map(|trail| trail.text), Some("ghp_••••••••".to_owned()));
    let id = ids(&mut fake).remove(0);
    fake.tap(&page(), &id);
    assert_eq!(world.clipboard.content(), Content::text(key));
    let formats = world.clipboard_private();
    assert!(formats, "copying a secret back marks it not to be recorded");

    let mut world = World::new();
    let mut fake = world.fake().setting("secrets", "skip").start();
    world.text(&mut fake, key);
    assert!(ids(&mut fake).is_empty());
    assert!(!world.stored().contains(key));
}

impl World {
    fn clipboard_private(&self) -> bool {
        let mut formats = fuyu_system_input::clipboard::Clipboard::formats(&*self.clipboard, Default::default(), ());
        let waker = std::task::Waker::noop();
        match formats.as_mut().poll(&mut std::task::Context::from_waker(waker)) {
            std::task::Poll::Ready(Ok(formats)) => formats.private,
            _ => panic!("the fake answers at once"),
        }
    }
}

#[test]
fn nothing_is_recorded_while_off_paused_excluded_or_unwanted() {
    let mut world = World::new();
    let mut fake = world
        .fake()
        .setting("excludedApps", json!(["KeePass.exe"]))
        .setting("recordRemote", false)
        .start();

    let program = Program { name: "KeePass".to_owned(), path: "C:/Apps/KeePass/keepass.EXE".to_owned(), guessed: false };
    let blob = world.blob.put(OWN, b"from-excluded".to_vec());
    let content = Content { text: Some(Data::Blob(blob)), ..Content::default() };
    world.copy(&mut fake, Change { program: Some(program), kinds: vec![Kind::Text], content, ..Change::default() });
    world.copy(&mut fake, Change { remote: true, ..text_change("from-the-phone") });
    fake.command("pause");
    world.text(&mut fake, "while-paused");
    assert!(ids(&mut fake).is_empty());
    assert!(world.released(blob));

    fake.command("pause");
    world.text(&mut fake, "after");
    assert_eq!(titles(&mut fake), ["after"]);

    fake.change_settings([("enabled".to_owned(), json!(false))].into());
    world.text(&mut fake, "while-off");
    assert_eq!(titles(&mut fake), ["after"]);
    assert_eq!(fake.trail("copied"), None);
    let kept = world.stored();
    assert!(!["from-excluded", "from-the-phone", "while-paused", "while-off"].iter().any(|word| kept.contains(word)));
}

#[test]
fn long_text_arrives_as_a_blob_is_parked_beside_the_entry_and_released() {
    let mut world = World::new();
    let mut fake = world.fake().setting("maxTextKb", 256).start();
    let long = "长".repeat(100_000);
    let blob = world.blob.put(OWN, long.clone().into_bytes());
    let html = world.blob.put(OWN, vec![b'h'; 300 * 1024]);
    let content = Content { text: Some(Data::Blob(blob)), html: Some(Data::Blob(html)), ..Content::default() };
    world.copy(&mut fake, Change { kinds: vec![Kind::Text, Kind::Html], content, ..Change::default() });

    assert_eq!(ids(&mut fake).len(), 1);
    assert!(world.released(blob) && world.released(html));
    let side = world.db.ran().into_iter().find(|statement| statement.sql.contains("INTO texts")).expect("parked");
    let Value::Text(full) = &side.params[1] else { panic!("text") };
    assert_eq!(full.len(), 256 * 1024 / 3 * 3, "cut at the limit, on a character");
    assert_eq!(side.params[2], Value::Null, "HTML of a cut text is dropped");
}

#[test]
fn a_picture_is_saved_under_its_hash_and_its_blob_released() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend([0, 0, 0, 2, 0, 0, 0, 3, 8, 6, 0, 0, 0]);
    let blob = world.blob.put(OWN, png);
    let content = Content { image: Some(Data::Blob(blob)), ..Content::default() };
    world.copy(&mut fake, Change { kinds: vec![Kind::Image], content, ..Change::default() });

    assert_eq!(titles(&mut fake), ["图片 2×3"]);
    let saved = world.blob.saved();
    assert_eq!(saved.len(), 1);
    assert!(saved[0].path.starts_with("images/") && saved[0].path.ends_with(".png"));
    assert!(world.released(blob));

    let id = ids(&mut fake).remove(0);
    fake.tap(&page(), &id);
    assert_eq!(world.clipboard.content().image, Some(Data::Path(saved[0].path.clone())));
}

fn asked(fake: &Fake<History>) -> Vec<(u64, serde_json::Value)> {
    let reads = fake.calls().iter().filter(|call| call.method == "read" && call.service == ClipboardV1::NAME);
    reads.map(|call| (call.id, call.body.clone())).collect()
}

#[test]
fn what_found_no_room_in_the_blobs_is_asked_for_again_after_releasing() {
    let mut world = World::new();
    let mut fake = Fake::<History>::new()
        .manifest(MANIFEST)
        .serve::<BlobV1>(world.blob.clone())
        .serve::<FsV1>(world.fs.clone())
        .serve::<DbV1>(world.db.clone())
        .serve::<TimerV1>(world.timer.clone())
        .start();
    let first = world.blob.put(OWN, b"long words".to_vec());
    let content = Content { text: Some(Data::Blob(first)), ..Content::default() };
    let kinds = vec![Kind::Text, Kind::Html];
    let missing = vec![Kind::Html];
    world.copy(&mut fake, Change { kinds, missing, content, ..Change::default() });

    assert!(world.released(first), "room is made before asking");
    let (call, request) = asked(&fake).remove(0);
    assert_eq!(request["seq"], 1);
    assert_ne!(request["includePrivate"], true);
    assert!(ids(&mut fake).is_empty());

    let second = world.blob.put(OWN, b"long words".to_vec());
    let content = Content {
        text: Some(Data::Blob(second)),
        html: Some(Data::Inline("<i>long words</i>".to_owned())),
        ..Content::default()
    };
    fake.reply(call, &Current { kinds: vec![Kind::Text, Kind::Html], content, ..Current::default() });
    assert_eq!(titles(&mut fake), ["long words"]);
    assert!(world.released(second));
    assert!(world.stored().contains("<i>long words</i>"));

    let missing = vec![Kind::Text];
    world.copy(&mut fake, Change { kinds: vec![Kind::Text], missing, ..Change::default() });
    let (call, _) = asked(&fake).remove(0);
    fake.fail(call, "not-found", "no longer kept");
    assert_eq!(titles(&mut fake), ["long words"]);
    world.text(&mut fake, "the next one still arrives");
    assert_eq!(titles(&mut fake), ["the next one still arrives", "long words"]);
}

#[test]
fn a_cleared_clipboard_takes_the_entry_just_recorded_after_half_a_second() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "kept");
    world.text(&mut fake, "regretted");
    world.copy(&mut fake, Change::default());
    assert_eq!(ids(&mut fake).len(), 2, "not before the clearing has lasted");
    ring(&mut fake, "forget");
    assert_eq!(titles(&mut fake), ["kept"]);

    world.text(&mut fake, "stays");
    world.copy(&mut fake, Change::default());
    world.text(&mut fake, "set again at once");
    ring(&mut fake, "forget");
    assert_eq!(titles(&mut fake), ["set again at once", "stays", "kept"]);
}

#[test]
fn removing_can_be_undone_for_ten_seconds_and_favorites_stay() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "one");
    world.text(&mut fake, "two");
    let both = ids(&mut fake);

    act(&mut fake, &Act::Favorite(both[1].clone()), None);
    act(&mut fake, &Act::Remove(both[1].clone()), None);
    assert_eq!(ids(&mut fake).len(), 2, "a favorite is not removed");

    act(&mut fake, &Act::Remove(both[0].clone()), None);
    assert_eq!(titles(&mut fake), ["one"]);
    let offer = format!("removed-{}", fake.now() + 10_000);
    fake.undo(&page(), &offer);
    assert_eq!(titles(&mut fake), ["one", "two"]);

    act(&mut fake, &Act::Remove(both[0].clone()), None);
    fake.pass(10_001);
    ring(&mut fake, "undo");
    assert!(!fake.texts(&popup()).contains(&"撤销".to_owned()));
    act(&mut fake, &Act::Undo, None);
    assert_eq!(titles(&mut fake), ["one"]);
    assert!(world.db.ran().iter().any(|statement| statement.sql.starts_with("DELETE FROM items")));
    assert!(world.db.ran().iter().any(|statement| statement.sql == "PRAGMA wal_checkpoint(TRUNCATE)"));
}

#[test]
fn clearing_asks_first_and_keeps_favorites() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "one");
    world.text(&mut fake, "two");
    let both = ids(&mut fake);
    act(&mut fake, &Act::Favorite(both[1].clone()), None);
    fake.click(&page(), "清空");
    assert_eq!(ids(&mut fake).len(), 2);
    fake.click(&page(), "确认清空");
    assert_eq!(titles(&mut fake), ["one"]);
}

#[test]
fn the_limit_counts_what_is_not_a_favorite() {
    let mut world = World::new();
    let mut fake = world.fake().setting("maxItems", 5).start();
    world.text(&mut fake, "keep me");
    let id = ids(&mut fake).remove(0);
    act(&mut fake, &Act::Favorite(id), None);
    for number in 0..8 {
        world.text(&mut fake, &format!("entry {number}"));
    }
    let all = titles(&mut fake);
    assert_eq!(all.len(), 6);
    assert_eq!(all[0], "keep me", "favorites are on top");
    assert_eq!(all[1], "entry 7");
}

#[test]
fn searching_and_notes_and_tags() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "meeting at noon");
    world.text(&mut fake, "https://example.com/a");
    let both = ids(&mut fake);
    act(&mut fake, &Act::Note(both[1].clone()), Some("lunch #work"));
    fake.type_into(&page(), "search", "lunch");
    assert_eq!(titles(&mut fake), ["meeting at noon"]);
    fake.type_into(&page(), "search", "/link");
    assert_eq!(titles(&mut fake), ["https://example.com/a"]);
    fake.type_into(&page(), "search", "#work noon");
    assert_eq!(titles(&mut fake), ["meeting at noon"]);
    fake.type_into(&page(), "search", "nothing like it");
    assert!(fake.texts(&page()).iter().all(|text| text != "meeting at noon"));
}

#[test]
fn old_entries_are_read_in_and_private_ones_are_left_out() {
    let world = World::new();
    let old: Vec<serde_json::Value> = serde_json::from_str(OLD).unwrap();
    let rows = old.iter().map(|item| vec![Value::Text(item.to_string())]).collect();
    world.db.answer(Page { columns: vec!["body".to_owned()], rows });
    let mut fake = world.fake().setting("maxItems", 500).start();

    assert_eq!(titles(&mut fake), ["old favorite", "old rich", "report.pdf"]);
    let ran = world.db.ran();
    let gone = ran.iter().any(|statement| {
        statement.sql.starts_with("DELETE FROM items") && statement.params == [Value::Text("1783000000000-bbbbbbbbbbbb".to_owned())]
    });
    assert!(gone);
    let parked = ran.iter().find(|statement| statement.sql.contains("INTO texts")).expect("the HTML moves beside the entry");
    assert_eq!(parked.params[2], Value::Text("<b>old rich</b>".to_owned()));
}

#[test]
fn other_plugins_can_remove_but_not_a_favorite() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "one");
    world.text(&mut fake, "two");
    assert!(fake.serves().iter().any(|name| name == HistoryV1::NAME));
    let both = ids(&mut fake);
    act(&mut fake, &Act::Favorite(both[1].clone()), None);

    let body = raw(&json!({ "ids": both })).unwrap();
    fake.send(Inbound::Call {
        id: 9_000,
        service: HistoryV1::NAME.to_owned(),
        method: "remove".to_owned(),
        body,
        caller: vec!["@someone/else".to_owned()],
    });
    assert_eq!(titles(&mut fake), ["one"]);
}

#[test]
fn a_picture_copied_again_after_it_was_removed_keeps_its_file() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend([0, 0, 0, 4, 0, 0, 0, 4, 8, 6, 0, 0, 0]);
    let copy = |world: &mut World, fake: &mut Fake<History>| {
        let blob = world.blob.put(OWN, png.clone());
        let content = Content { image: Some(Data::Blob(blob)), ..Content::default() };
        world.copy(fake, Change { kinds: vec![Kind::Image], content, ..Change::default() });
        format!("data/{OWN}/{}", world.blob.saved().last().expect("saved").path)
    };
    let forget = |fake: &mut Fake<History>| {
        let id = ids(fake).remove(0);
        act(fake, &Act::Remove(id), None);
    };
    let settle = |fake: &mut Fake<History>| {
        fake.pass(10_001);
        ring(fake, "undo");
    };

    let file = copy(&mut world, &mut fake);
    world.fs.put(&file, b"picture".to_vec());
    forget(&mut fake);
    copy(&mut world, &mut fake);
    settle(&mut fake);
    assert!(world.fs.file(&file).is_some());

    forget(&mut fake);
    settle(&mut fake);
    assert!(world.fs.file(&file).is_none());
}

#[test]
fn a_history_file_that_cannot_be_opened_does_not_stop_the_recording() {
    let mut world = World::new();
    let mut fake = Fake::<History>::new()
        .manifest(MANIFEST)
        .serve::<ClipboardV1>(world.clipboard.clone())
        .serve::<TimerV1>(world.timer.clone())
        .start();
    let opens = |fake: &Fake<History>| {
        let calls = fake.calls().iter().filter(|call| call.method == "open");
        calls.map(|call| call.id).collect::<Vec<_>>()
    };
    assert_eq!(fake.emit(ClipboardV1::watch(), &text_change("too early")), 0, "not before the history is read");
    let first = opens(&fake);
    fake.fail(first[0], "busy", "the disk is full");

    world.text(&mut fake, "still kept");
    assert_eq!(titles(&mut fake), ["still kept"]);
    fake.show(&page());
    assert_eq!(opens(&fake).len(), 1, "opening is tried again");
}

fn popup() -> Surface {
    Surface::new(Point::Window, "popup")
}

fn card(fake: &Fake<History>) -> String {
    fake.trail("copied").map(|trail| trail.text).unwrap_or_default()
}

fn aimed(file: &str) -> Option<App> {
    Some(App { name: file.to_owned(), file: file.to_owned(), path: format!("C:/{file}"), own: false })
}

#[test]
fn picking_in_the_popup_writes_the_clipboard_and_pastes_it() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "first");
    world.text(&mut fake, "second");
    let both = ids(&mut fake);

    fake.tap(&popup(), &both[1]);
    assert_eq!(world.clipboard.content(), Content::text("first"));
    assert_eq!(world.paste.asked(), [Paste { enter: false }]);
    assert_eq!(card(&fake), "已粘贴 · first");
    assert_eq!(titles(&mut fake), ["first", "second"], "what was used is on top");

    act(&mut fake, &Act::Show(both[0].clone()), None);
    fake.click(&popup(), "粘贴并回车");
    assert_eq!(world.paste.asked()[1], Paste { enter: true });
    assert_eq!(world.clipboard.content(), Content::text("second"));
}

#[test]
fn the_island_page_and_auto_paste_off_only_copy() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "words");
    let id = ids(&mut fake).remove(0);
    fake.tap(&page(), &id);
    assert_eq!(world.clipboard.content(), Content::text("words"));

    fake.change_settings([("autoPaste".to_owned(), json!(false))].into());
    fake.tap(&popup(), &id);
    assert!(world.paste.asked().is_empty());
    assert_eq!(card(&fake), "已复制 · words");
}

#[test]
fn a_paste_that_does_not_happen_leaves_the_clipboard_and_says_why() {
    let mut world = World::new();
    let mut fake = world.fake().setting("copyCardSeconds", 0).start();
    world.text(&mut fake, "words");
    let id = ids(&mut fake).remove(0);
    for (answer, said) in [(Pasted::Elevated, "管理员身份"), (Pasted::Unpermitted, "辅助功能")] {
        world.paste.answer(answer);
        fake.tap(&popup(), &id);
        assert!(card(&fake).contains(said), "{answer:?}: {}", card(&fake));
        assert_eq!(world.clipboard.content(), Content::text("words"));
    }

    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "words");
    let id = ids(&mut fake).remove(0);
    world.paste.answer(Pasted::NoTarget);
    fake.tap(&popup(), &id);
    assert_eq!(card(&fake), "已复制 · words");
}

#[test]
fn nothing_is_pasted_when_the_clipboard_could_not_be_written() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    let content = Content { files: vec!["C:/work/report.pdf".to_owned()], ..Content::default() };
    world.copy(&mut fake, Change { kinds: vec![Kind::Files], content, ..Change::default() });
    let id = ids(&mut fake).remove(0);
    fake.tap(&popup(), &id);
    assert!(world.paste.asked().is_empty(), "the file is gone");
    assert!(fake.texts(&page()).contains(&"源文件已不在".to_owned()));
    assert_eq!(world.clipboard.content(), Content::default());

    world.fs.put("C:/work/report.pdf", b"here".to_vec());
    fake.tap(&popup(), &id);
    assert_eq!(world.paste.asked().len(), 1);
    assert_eq!(card(&fake), "已粘贴 report.pdf");
}

#[test]
fn a_terminal_gets_a_path_for_a_picture_and_one_line_for_a_split_command() {
    let mut world = World::new();
    let mut fake = world.fake().setting("flattenTerminalCommands", true).start();
    let split = "cargo test \\\n  --quiet";
    world.text(&mut fake, split);
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend([0, 0, 0, 5, 0, 0, 0, 5, 8, 6, 0, 0, 0]);
    let blob = world.blob.put(OWN, png);
    let content = Content { image: Some(Data::Blob(blob)), ..Content::default() };
    world.copy(&mut fake, Change { kinds: vec![Kind::Image], content, ..Change::default() });
    let both = ids(&mut fake);
    let saved = world.blob.saved()[0].path.clone();

    world.paste.aim(aimed("Code.exe"));
    fake.tap(&popup(), &both[0]);
    assert_eq!(world.clipboard.content().image, Some(Data::Path(saved.clone())));
    fake.tap(&popup(), &both[1]);
    assert_eq!(world.clipboard.content(), Content::text(split));

    world.paste.aim(aimed("WindowsTerminal.exe"));
    fake.tap(&popup(), &both[0]);
    assert_eq!(world.clipboard.content(), Content::text(format!("\"{saved}\"")));
    assert!(world.clipboard_private(), "a path written for a paste is not a new entry");
    fake.tap(&popup(), &both[1]);
    assert_eq!(world.clipboard.content(), Content::text("cargo test --quiet"));

    fake.tap(&page(), &both[0]);
    assert_eq!(world.clipboard.content().image, Some(Data::Path(saved)), "only a paste changes what is written");
}

#[test]
fn what_the_plugin_writes_itself_is_not_recorded_or_flashed_again() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "one");
    world.text(&mut fake, "two");
    let both = ids(&mut fake);
    fake.tap(&popup(), &both[1]);
    let own = Some("@fuyu/clipboard-history".to_owned());
    world.copy(&mut fake, Change { written_by: own, ..text_change("one") });
    assert_eq!(card(&fake), "已粘贴 · one");
    assert_eq!(titles(&mut fake), ["one", "two"]);
}

#[test]
fn the_popup_can_undo_too_and_a_dismissed_toast_makes_the_removal_final() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "one");
    world.text(&mut fake, "two");
    let both = ids(&mut fake);

    fake.pick_row(&popup(), LIST, &[&both[0]], "删除");
    fake.click(&popup(), "撤销");
    assert_eq!(titles(&mut fake), ["two", "one"]);

    fake.pick_row(&page(), LIST, &[&both[0]], "删除");
    let offer = format!("removed-{}", fake.now() + 10_000);
    fake.expire(&page(), &offer);
    act(&mut fake, &Act::Undo, None);
    assert_eq!(titles(&mut fake), ["one"]);
}

#[test]
fn the_row_menu_pastes_only_in_the_popup() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "words");
    let id = ids(&mut fake).remove(0);
    let offered = |fake: &mut Fake<History>, surface: &Surface| {
        let menu = fake.rows(surface, LIST, 0, 1).remove(0).menu.expect("menu");
        menu.find(|item| item.label == "粘贴").is_some()
    };
    assert!(offered(&mut fake, &popup()));
    assert!(!offered(&mut fake, &page()));
    fake.pick_row(&popup(), LIST, &[&id], "粘贴并回车");
    assert_eq!(world.paste.asked(), [Paste { enter: true }]);
}

#[test]
fn holding_space_shows_the_row_until_it_is_let_go() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "a line\nand another");
    let id = ids(&mut fake).remove(0);
    let shown = "a line\nand another".to_owned();
    fake.peek(&popup(), LIST, &id, true);
    assert!(fake.texts(&popup()).contains(&shown));
    fake.peek(&popup(), LIST, &id, false);
    assert!(!fake.texts(&popup()).contains(&shown));
}

#[test]
fn text_can_be_edited_and_saved_but_not_emptied() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "teh words");
    let id = ids(&mut fake).remove(0);
    fake.pick_row(&page(), LIST, &[&id], "编辑文字");
    fake.type_into(&page(), "edit", "   ");
    fake.click(&page(), "保存");
    assert!(fake.texts(&page()).contains(&"没有可保存的内容".to_owned()));

    fake.type_into(&page(), "edit", "the words");
    fake.click(&page(), "保存");
    fake.click(&page(), "返回");
    assert_eq!(titles(&mut fake), ["the words"]);
    fake.tap(&page(), &id);
    assert_eq!(world.clipboard.content(), Content::text("the words"));
    assert!(world.stored().contains("the words"));
}

#[test]
fn a_long_text_is_edited_whole_and_a_secret_is_not_offered() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    let long = "x y ".repeat(6_000);
    world.text(&mut fake, &long);
    let id = ids(&mut fake).remove(0);
    let cells = vec![Value::Text(long.clone()), Value::Null];
    world.db.answer(Page { columns: vec!["text".to_owned(), "html".to_owned()], rows: vec![cells] });
    act(&mut fake, &Act::Edit(id), None);
    assert!(fake.texts(&page()).contains(&long), "the whole text is edited, not only what is kept in memory");
    fake.submit(&page(), "edit", &format!("{long}end"));
    assert!(world.stored().contains(&format!("{long}end")));
    act(&mut fake, &Act::Back, None);

    let key = "ghp_aBcDeFgHiJkLmNoPqRsTuVwXyZ012345";
    world.text(&mut fake, key);
    let menu = fake.rows(&page(), LIST, 0, 1).remove(0).menu.expect("menu");
    assert!(menu.find(|item| item.label == "编辑文字").is_none());
}

#[test]
fn the_card_says_nothing_of_what_was_copied_unless_asked() {
    let mut world = World::new();
    let mut fake = world.fake().setting("copyCardContent", false).start();
    world.text(&mut fake, "private words");
    assert_eq!(card(&fake), "复制了一条");
    let id = ids(&mut fake).remove(0);
    fake.tap(&page(), &id);
    assert!(!card(&fake).contains("private"), "{}", card(&fake));
}

#[test]
fn a_key_in_the_middle_of_a_sentence_is_blanked() {
    let key = "ghp_aBcDeFgHiJkLmNoPqRsTuVwXyZ012345";
    let text = format!("令牌是TOKEN={key}，别外传.");
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, &text);
    assert_eq!(titles(&mut fake), ["令牌是TOKEN=ghp_••••••••，别外传."]);
    assert!(!card(&fake).contains("aBcD"), "{}", card(&fake));
    let id = ids(&mut fake).remove(0);
    fake.tap(&page(), &id);
    assert_eq!(world.clipboard.content(), Content::text(&text));
}

#[test]
fn old_copies_of_a_damaged_history_go_with_the_clean_up_days() {
    let day = 86_400_000_i64;
    for (days, left) in [(0, true), (7, false)] {
        let world = World::new();
        let fake = world.fake().setting("retentionDays", days);
        let now = i64::try_from(fake.now()).unwrap();
        let old = format!("data/{OWN}/clipboard-history.db.bad-{}", now - 8 * day);
        let side = format!("{old}-wal");
        let fresh = format!("data/{OWN}/clipboard-history.db.bad-{}", now - day);
        for name in [&old, &side, &fresh] {
            world.fs.put(name, b"broken".to_vec());
        }
        let _running = fake.start();
        assert_eq!(world.fs.file(&old).is_some(), left, "{days}");
        assert_eq!(world.fs.file(&side).is_some(), left, "{days}");
        assert!(world.fs.file(&fresh).is_some());
    }
}

#[test]
fn the_history_answers_the_search_and_a_pick_copies_it() {
    let mut world = World::new();
    let search = Arc::new(FakeSources::default());
    let mut fake = world.fake().serve::<SearchSourceV1>(search.clone()).start();
    assert_eq!(search.sources()[0].id, "history");
    world.text(&mut fake, "quarterly report");
    world.text(&mut fake, "lunch");
    let me = "@fuyu/clipboard-history";
    let look = Look { query: 7, text: "report".into(), who: vec![Who { plugin: me.into(), source: "history".into() }] };
    fake.emit(SearchSourceV1::asked(), &Asked::Look(look));
    let answer = search.answers().pop().expect("an answer");
    assert_eq!(answer.query, 7);
    let titles: Vec<&str> = answer.items.iter().map(|found| found.item.title.as_str()).collect();
    assert_eq!(titles, ["quarterly report"]);
    let run = Run { run: 3, plugin: me.into(), source: "history".into(), item: answer.items[0].item.id.clone(), ..Run::default() };
    fake.emit(SearchSourceV1::run(), &run);
    assert_eq!(world.clipboard.content(), Content::text("quarterly report"));
    assert_eq!(search.ran().pop().map(|ran| (ran.run, ran.problem)), Some((3, None)));
}

#[test]
fn copied_files_can_be_dragged_out_of_their_row() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    world.text(&mut fake, "words");
    let files = vec!["C:/work/report.pdf".to_owned()];
    let content = Content { files: files.clone(), ..Content::default() };
    world.copy(&mut fake, Change { kinds: vec![Kind::Files], content, ..Change::default() });
    let rows = fake.rows(&page(), LIST, 0, 10);
    assert_eq!(rows[0].files, files);
    assert!(rows[1].files.is_empty());
}
