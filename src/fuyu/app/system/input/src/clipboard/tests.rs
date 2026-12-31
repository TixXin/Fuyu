use std::{fs, path::Path, sync::Arc};

use app_system_base::contract::{BoxFuture, Caller, Failure};
use app_system_base::{
    Code,
    clock::{Clock, ManualClock},
    flow::{Heard, begin},
    oneshot,
    place::Places,
    test_dir::TestDir,
    trace::{Trace, What},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_system_input::clipboard::{
    BUDGET_MS, BUDGET_WINDOW_MS, Borrowed, Clipboard as Contract, GiveBack, INLINE_LIMIT,
    KEEP_CHANGES, KEEP_MS, Kind, LOAN_COST_MS, MAIN_PROGRAM, MAX_LOAN_MS, Program,
};
use serde_json::{Value, json};

use super::content::{
    MAC_FILE, MAC_HTML, MAC_PNG, MAC_REMOTE, MAC_TEXT, WIN_DIBV5, WIN_FILES, WIN_HTML, WIN_PNG,
    WIN_TEXT,
};
use super::*;

const START: i64 = 1_800_000_000_000;
const PLUGIN: &str = "history";
const SECRET: &str = "hunter2-very-secret";

#[derive(Default)]
struct State {
    items: Items,
    version: u64,
    busy: bool,
    shifting: usize,
    refused_writes: usize,
    network: Vec<String>,
    unreadable: Vec<String>,
    read: Vec<String>,
    watchers: Vec<(u64, Changed)>,
    next: u64,
}

#[derive(Clone)]
struct Fake {
    dialect: Dialect,
    state: Arc<Mutex<State>>,
}

struct FakeSession<'a>(&'a mut State);

impl Session for FakeSession<'_> {
    fn version(&self) -> u64 {
        self.0.version
    }

    fn kinds(&self) -> Vec<Vec<String>> {
        let kinds = |item: &Vec<(String, Vec<u8>)>| item.iter().map(|one| one.0.clone()).collect();
        self.0.items.iter().map(kinds).collect()
    }

    fn data(&mut self, item: usize, kind: &str) -> Option<Vec<u8>> {
        self.0.read.push(kind.to_owned());
        if self.0.shifting > 0 {
            self.0.shifting -= 1;
            self.0.version += 1;
        }
        if self.0.unreadable.iter().any(|name| name == kind) {
            return None;
        }
        let entry = self.0.items.get(item)?.iter().find(|one| one.0 == kind)?;
        Some(entry.1.clone())
    }

    fn program(&self) -> Option<Program> {
        Some(Program::new()
            .with_name("editor.exe".to_owned())
            .with_path("C:/editor.exe".to_owned())
            .with_guessed(false))
    }

    fn replace(&mut self, items: &Items) -> Result<()> {
        if self.0.refused_writes > 0 {
            self.0.refused_writes -= 1;
            return Err(Error::failed("refused"));
        }
        self.0.items = items.clone();
        self.0.version += 1;
        Ok(())
    }
}

impl Pasteboard for Fake {
    fn dialect(&self) -> Dialect {
        self.dialect
    }

    fn version(&self) -> u64 {
        lock(&self.state).version
    }

    fn is_network(&self, path: &str) -> bool {
        lock(&self.state).network.iter().any(|known| known == path)
    }

    fn with_open(&self, _access: Access, work: &mut dyn FnMut(&mut dyn Session)) -> Result<()> {
        let watchers = {
            let mut state = lock(&self.state);
            if state.busy {
                return Err(Error::busy("another program holds it"));
            }
            let before = state.items.clone();
            work(&mut FakeSession(&mut state));
            (state.items != before).then(|| watchers(&state))
        };
        watchers.into_iter().flatten().for_each(|changed| changed());
        Ok(())
    }

    fn watch(&self, changed: Changed) -> Result<Subscription> {
        let mut state = lock(&self.state);
        state.next += 1;
        let id = state.next;
        state.watchers.push((id, changed));
        let shared = Arc::clone(&self.state);
        Ok(Subscription::new(move || {
            lock(&shared).watchers.retain(|one| one.0 != id);
        }))
    }
}

fn watchers(state: &State) -> Vec<Changed> {
    state
        .watchers
        .iter()
        .map(|one| Arc::clone(&one.1))
        .collect()
}

impl Fake {
    fn new(dialect: Dialect) -> Self {
        Self {
            dialect,
            state: Arc::default(),
        }
    }

    fn put(&self, items: Items) {
        let watchers = {
            let mut state = lock(&self.state);
            state.items = items;
            state.version += 1;
            watchers(&state)
        };
        watchers.into_iter().for_each(|changed| changed());
    }

    fn copy(&self, parts: &[(&str, &[u8])]) {
        let item = parts
            .iter()
            .map(|(kind, data)| ((*kind).to_owned(), data.to_vec()))
            .collect();
        self.put(vec![item]);
    }

    fn copy_text(&self, text: &str) {
        match self.dialect {
            Dialect::Windows => self.copy(&[(WIN_TEXT, &payload::wide_text(text))]),
            Dialect::Mac => self.copy(&[(MAC_TEXT, text.as_bytes())]),
        }
    }

    fn items(&self) -> Items {
        lock(&self.state).items.clone()
    }

    fn listeners(&self) -> usize {
        lock(&self.state).watchers.len()
    }
}

struct Rig {
    dir: TestDir,
    fake: Fake,
    blobs: Blobs,
    clock: Arc<ManualClock>,
    traced: Arc<Mutex<Vec<Trace>>>,
    clipboard: Clipboard,
}

fn build(
    dir: &TestDir,
    fake: &Fake,
    clock: &Arc<ManualClock>,
    traced: &Arc<Mutex<Vec<Trace>>>,
) -> (Clipboard, Blobs) {
    let data = dir.join("data");
    let places = Places::new(
        Arc::new(move |plugin: &str| data.join(plugin)),
        app_system_base::trace::silent(),
    );
    let blobs = Blobs::new(dir.join("spill"), places);
    let heard = Arc::clone(traced);
    let clipboard = Clipboard::new(
        Arc::new(fake.clone()),
        dir.join("kept"),
        blobs.clone(),
        clock.clone(),
        Poller::default(),
        Arc::new(move |trace| lock(&heard).push(trace)),
    );
    (clipboard, blobs)
}

fn rig_of(dialect: Dialect) -> Rig {
    let dir = TestDir::new("clipboard");
    let fake = Fake::new(dialect);
    let clock = Arc::new(ManualClock::starting_at(START));
    let traced = Arc::default();
    let (clipboard, blobs) = build(&dir, &fake, &clock, &traced);
    Rig {
        dir,
        fake,
        blobs,
        clock,
        traced,
        clipboard,
    }
}

fn rig() -> Rig {
    rig_of(Dialect::Windows)
}

struct Seen {
    heard: Heard,
    flow: Flow,
}

impl Seen {
    fn of(clipboard: &Clipboard, owner: &str, after: Option<u64>) -> Self {
        let heard = Heard::default();
        let mut flow = clipboard.watch(owner, Watch::new().with_after(after), heard.out());
        assert!(begin(&mut flow).is_pending());
        clipboard.settle();
        Self { heard, flow }
    }

    fn take(&self, clipboard: &Clipboard) -> Vec<Value> {
        clipboard.settle();
        self.heard.take()
    }

    fn texts(&self, clipboard: &Clipboard) -> Vec<String> {
        let changes = self.take(clipboard);
        changes.iter().map(text_of).collect()
    }
}

fn text_of(change: &Value) -> String {
    change["text"]["inline"].as_str().unwrap_or("").to_owned()
}

fn seq_of(change: &Value) -> u64 {
    change["seq"].as_u64().expect("seq")
}

fn code<T: std::fmt::Debug>(result: Result<T>) -> Code {
    result.expect_err("an error").code
}

fn wait<T: Send + 'static>(
    call: BoxFuture<'_, std::result::Result<T, Failure>>,
) -> std::result::Result<T, Failure> {
    oneshot::wait(call)
}

fn saved_bytes(folder: &Path) -> Vec<u8> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    files
        .flat_map(|file| fs::read(file.path()).unwrap_or_default())
        .collect()
}

fn holds(bytes: &[u8], wanted: &str) -> bool {
    let wide: Vec<u8> = wanted.encode_utf16().flat_map(u16::to_le_bytes).collect();
    bytes
        .windows(wanted.len())
        .any(|part| part == wanted.as_bytes())
        || bytes.windows(wide.len()).any(|part| part == wide)
}

fn kept_files(dir: &TestDir) -> usize {
    let files = fs::read_dir(dir.join("kept"))
        .into_iter()
        .flatten()
        .flatten();
    files
        .filter(|file| file.path().extension().is_some_and(|found| found == "clip"))
        .count()
}

#[test]
fn every_change_is_numbered_and_carries_what_was_copied() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    assert!(seen.take(&rig.clipboard).is_empty());
    rig.fake.copy_text("one");
    rig.clipboard.settle();
    rig.fake.copy(&[
        (WIN_TEXT, &payload::wide_text("two")),
        (WIN_HTML, &payload::cf_html("<b>two</b>")),
        (WIN_DIBV5, b"a picture beside text is not asked for"),
    ]);
    let changes = seen.take(&rig.clipboard);
    assert_eq!(changes.len(), 2);
    assert_eq!(seq_of(&changes[1]), seq_of(&changes[0]) + 1);
    assert_eq!(text_of(&changes[0]), "one");
    assert_eq!(changes[0]["atMs"], json!(START));
    assert_eq!(changes[0]["writtenBy"], Value::Null);
    assert_eq!(changes[0]["program"]["name"], json!("editor.exe"));
    assert_eq!(changes[1]["kinds"], json!(["text", "html", "image"]));
    assert_eq!(changes[1]["html"]["inline"], json!("<b>two</b>"));
    assert_eq!(changes[1]["image"], Value::Null);
    assert!(
        !lock(&rig.fake.state)
            .read
            .iter()
            .any(|kind| kind == WIN_DIBV5)
    );
    rig.fake.put(Vec::new());
    let cleared = seen.take(&rig.clipboard);
    assert_eq!(
        (cleared[0]["kinds"].clone(), text_of(&cleared[0])),
        (json!([]), String::new())
    );
}

#[test]
fn pictures_long_text_and_files_reach_the_plugin_as_blobs_and_paths() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    let dib = picture::dib_of_png(&picture::sample_png(4, 3)).expect("dib");
    rig.fake.copy(&[(WIN_DIBV5, &dib)]);
    let picture = seen.take(&rig.clipboard).remove(0);
    let blob = picture["image"]["blob"].as_u64().expect("blob");
    assert!(picture::is_png(
        &rig.blobs.bytes(PLUGIN, blob).expect("png")
    ));
    let long = "长".repeat(INLINE_LIMIT);
    rig.fake.copy_text(&long);
    let change = seen.take(&rig.clipboard).remove(0);
    let blob = change["text"]["blob"].as_u64().expect("blob");
    assert_eq!(
        *rig.blobs.bytes(PLUGIN, blob).expect("text"),
        long.as_bytes()
    );
    let paths = vec!["C:/a/one.txt".to_owned(), "C:/a/two.txt".to_owned()];
    rig.fake.copy(&[
        (WIN_FILES, &payload::drop_files(&paths)),
        (WIN_TEXT, &payload::wide_text("ignored beside files")),
    ]);
    let files = seen.take(&rig.clipboard).remove(0);
    assert_eq!(
        (files["files"].clone(), files["text"].clone()),
        (json!(paths), Value::Null)
    );
}

#[test]
fn content_from_another_device_says_so_and_names_no_program() {
    let rig = rig_of(Dialect::Mac);
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake
        .copy(&[(MAC_TEXT, b"from the phone"), (MAC_REMOTE, b"")]);
    let change = seen.take(&rig.clipboard).remove(0);
    assert_eq!(
        (change["remote"].clone(), change["program"].clone()),
        (json!(true), Value::Null)
    );
    assert_eq!(text_of(&change), "from the phone");
    assert!(
        rig.clipboard
            .read(PLUGIN, &Read::default())
            .expect("read")
            .remote
    );
    rig.fake.copy_text("here");
    let change = seen.take(&rig.clipboard).remove(0);
    assert_eq!(change["remote"], json!(false));
}

fn fill_up(blobs: &Blobs, owner: &str) -> Vec<u64> {
    std::iter::from_fn(|| blobs.put(owner, Vec::new()).ok()).collect()
}

fn kept_change(seq: u64) -> Read {
    Read::new().with_seq(Some(seq)).with_include_private(true)
}

#[test]
fn a_change_whose_content_finds_no_room_says_so_and_can_be_asked_again() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    let filled = fill_up(&rig.blobs, PLUGIN);
    let long = "x".repeat(INLINE_LIMIT + 1);
    let png = picture::sample_png(3, 2);
    rig.fake.copy(&[
        (WIN_TEXT, &payload::wide_text(&long)),
        (WIN_HTML, &payload::cf_html("<b>short</b>")),
    ]);
    let first = seen.take(&rig.clipboard).remove(0);
    assert_eq!(first["missing"], json!(["text"]));
    assert_eq!(first["text"], Value::Null);
    assert_eq!(first["html"]["inline"], json!("<b>short</b>"));
    rig.fake.copy(&[(WIN_PNG, &png)]);
    let second = seen.take(&rig.clipboard).remove(0);
    assert_eq!(second["missing"], json!(["image"]));
    assert_eq!(second["image"], Value::Null);
    let newest = kept_change(seq_of(&second));
    assert_eq!(code(rig.clipboard.read(PLUGIN, &newest)), Code::Busy);
    assert_eq!(
        code(rig.clipboard.read(PLUGIN, &Read::default())),
        Code::Busy
    );
    for id in &filled[..20] {
        assert!(rig.blobs.remove(PLUGIN, *id));
    }
    let again = rig
        .clipboard
        .read(PLUGIN, &kept_change(seq_of(&first)))
        .expect("earlier");
    let Some(Data::Blob(blob)) = again.content.text else {
        panic!("no text");
    };
    assert_eq!(
        *rig.blobs.bytes(PLUGIN, blob).expect("text"),
        long.as_bytes()
    );
    assert_eq!(again.kinds, [Kind::Text, Kind::Html]);
    assert!(rig.blobs.remove(PLUGIN, blob));
    let later = rig.clipboard.read(PLUGIN, &newest).expect("later");
    assert!(matches!(later.content.image, Some(Data::Blob(_))));
}

#[test]
fn a_read_that_finds_room_for_only_part_keeps_none_of_it() {
    let rig = rig();
    let filled = fill_up(&rig.blobs, PLUGIN);
    for id in &filled[..20] {
        assert!(rig.blobs.remove(PLUGIN, *id));
    }
    let long = "x".repeat(INLINE_LIMIT + 1);
    rig.fake.copy(&[
        (WIN_TEXT, &payload::wide_text(&long)),
        (WIN_HTML, &payload::cf_html(&long)),
    ]);
    assert_eq!(
        code(rig.clipboard.read(PLUGIN, &Read::default())),
        Code::Busy
    );
    let only = Read::new().with_kinds(vec![Kind::Text]);
    rig.clipboard
        .read(PLUGIN, &only)
        .expect("the part that fits");
}

#[test]
fn only_a_kept_change_can_be_read_by_its_number() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.copy_text("public");
    let public = seq_of(&seen.take(&rig.clipboard)[0]);
    rig.fake.copy(&[
        (WIN_TEXT, &payload::wide_text(SECRET)),
        ("CanIncludeInClipboardHistory", &[0; 4]),
    ]);
    let private = seq_of(&seen.take(&rig.clipboard)[0]);
    let found = rig
        .clipboard
        .read(PLUGIN, &kept_change(public))
        .expect("kept");
    assert_eq!(found.content.text, Some(Data::Inline("public".into())));
    assert_eq!(
        code(rig.clipboard.read(PLUGIN, &kept_change(private))),
        Code::NotFound
    );
    rig.clock.pass(KEEP_MS);
    assert_eq!(
        code(rig.clipboard.read(PLUGIN, &kept_change(public))),
        Code::NotFound
    );
}

#[test]
fn a_late_subscriber_is_given_what_it_missed_and_then_what_comes() {
    let rig = rig();
    let listening = rig.clipboard.keep_listening().expect("listening");
    let first = Seen::of(&rig.clipboard, "other", None);
    rig.fake.copy_text("one");
    rig.clipboard.settle();
    rig.fake.copy_text("two");
    let numbers: Vec<u64> = first.take(&rig.clipboard).iter().map(seq_of).collect();
    let late = Seen::of(&rig.clipboard, PLUGIN, Some(numbers[0]));
    let fresh = Seen::of(&rig.clipboard, "new only", None);
    let everything = Seen::of(&rig.clipboard, "all", Some(0));
    assert_eq!(late.texts(&rig.clipboard), ["two"]);
    assert_eq!(everything.texts(&rig.clipboard), ["one", "two"]);
    rig.fake.copy_text("three");
    assert_eq!(late.texts(&rig.clipboard), ["three"]);
    assert_eq!(fresh.texts(&rig.clipboard), ["three"]);
    drop(listening);
}

#[test]
fn a_restarted_main_program_goes_on_where_it_stopped() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.copy_text("before");
    let last = seq_of(&seen.take(&rig.clipboard)[0]);
    let dead = rig.clipboard.clone();
    std::mem::forget(seen.flow);
    std::mem::forget(dead);
    lock(&rig.fake.state).watchers.clear();
    rig.fake.copy_text("while it was down");
    let (again, _) = build(&rig.dir, &rig.fake, &rig.clock, &rig.traced);
    let back = Seen::of(&again, PLUGIN, Some(last - 1));
    let changes = back.take(&again);
    let texts: Vec<String> = changes.iter().map(text_of).collect();
    assert_eq!(texts, ["before", "while it was down"]);
    assert_eq!((seq_of(&changes[0]), seq_of(&changes[1])), (last, last + 1));
}

#[test]
fn what_was_copied_while_nobody_listened_is_not_picked_up_after_a_clean_stop() {
    let rig = rig();
    assert_eq!(rig.fake.listeners(), 0);
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    let second = Seen::of(&rig.clipboard, "other", None);
    assert_eq!(rig.fake.listeners(), 1);
    drop(seen.flow);
    assert_eq!(rig.fake.listeners(), 1);
    drop(second.flow);
    assert_eq!(rig.fake.listeners(), 0);
    rig.fake.copy_text("nobody was listening");
    let (again, _) = build(&rig.dir, &rig.fake, &rig.clock, &rig.traced);
    let back = Seen::of(&again, PLUGIN, Some(0));
    assert!(back.take(&again).is_empty());
}

type Marked = (&'static str, Vec<(String, Vec<u8>)>);

fn marked(dialect: Dialect) -> Vec<Marked> {
    let text = match dialect {
        Dialect::Windows => (WIN_TEXT.to_owned(), payload::wide_text(SECRET)),
        Dialect::Mac => (MAC_TEXT.to_owned(), SECRET.as_bytes().to_vec()),
    };
    let marks: Vec<(&'static str, Vec<u8>)> = match dialect {
        Dialect::Windows => vec![
            ("ExcludeClipboardContentFromMonitorProcessing", Vec::new()),
            ("Clipboard Viewer Ignore", Vec::new()),
            ("clipboard viewer ignore", vec![1, 0, 0, 0]),
            ("CanIncludeInClipboardHistory", vec![0, 0, 0, 0]),
            ("CanIncludeInClipboardHistory", vec![1]),
            ("CanUploadToCloudClipboard", vec![0, 0, 0, 0]),
        ],
        Dialect::Mac => marks::PRIVATE_TYPES
            .iter()
            .map(|kind| (*kind, Vec::new()))
            .collect(),
    };
    marks
        .into_iter()
        .map(|(kind, data)| (kind, vec![text.clone(), (kind.to_owned(), data)]))
        .collect()
}

#[test]
fn content_marked_not_to_be_recorded_is_announced_and_then_kept_nowhere() {
    for dialect in [Dialect::Windows, Dialect::Mac] {
        for (mark, item) in marked(dialect) {
            let rig = rig_of(dialect);
            let seen = Seen::of(&rig.clipboard, PLUGIN, None);
            rig.fake.put(vec![item]);
            let changes = seen.take(&rig.clipboard);
            assert_eq!(changes.len(), 1, "{mark}");
            assert_says_only_that_it_is_private(&changes[0], mark);
            let asked = lock(&rig.fake.state).read.clone();
            assert!(
                asked.iter().all(|kind| marks::is_mark(dialect, kind)),
                "{mark}: {asked:?}"
            );
            assert_eq!(kept_files(&rig.dir), 0, "{mark}");
            assert!(
                !holds(&saved_bytes(&rig.dir.join("kept")), SECRET),
                "{mark}"
            );
            let again = Seen::of(&rig.clipboard, "second", Some(0));
            assert!(again.take(&rig.clipboard).is_empty(), "{mark}");
            let (restarted, _) = build(&rig.dir, &rig.fake, &rig.clock, &rig.traced);
            let after = Seen::of(&restarted, PLUGIN, Some(0));
            assert!(after.take(&restarted).is_empty(), "{mark}");
        }
    }
}

fn assert_says_only_that_it_is_private(change: &Value, mark: &str) {
    assert_eq!(change["private"], json!(true), "{mark}");
    assert!(!change.to_string().contains(SECRET), "{mark}");
    for (field, value) in change.as_object().expect("a change") {
        let says_nothing = *value == Value::Null || *value == json!(false) || *value == json!([]);
        let is_allowed = ["seq", "atMs", "private"].contains(&field.as_str());
        assert!(is_allowed || says_nothing, "{mark}: {field} = {value}");
    }
}

#[test]
fn a_private_change_makes_no_blob_and_names_nothing() {
    let rig = rig_of(Dialect::Mac);
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    let long = SECRET.repeat(INLINE_LIMIT);
    let before = rig.blobs.put(PLUGIN, vec![0]).expect("blob");
    rig.fake.copy(&[
        (MAC_TEXT, long.as_bytes()),
        (MAC_PNG, &picture::sample_png(3, 3)),
        (MAC_REMOTE, b""),
        (marks::CONCEALED, b""),
    ]);
    let change = seen.take(&rig.clipboard).remove(0);
    assert_says_only_that_it_is_private(&change, "with everything");
    let current = rig.clipboard.read(PLUGIN, &Read::default()).expect("read");
    assert_eq!(current.content, Content::default());
    assert_eq!(rig.blobs.put(PLUGIN, vec![0]).expect("blob"), before + 1);
}

#[test]
fn private_content_is_read_only_on_request_and_the_request_is_logged() {
    let rig = rig();
    rig.fake.copy(&[
        (WIN_TEXT, &payload::wide_text(SECRET)),
        ("CanIncludeInClipboardHistory", &[0; 4]),
    ]);
    let plain = rig.clipboard.read(PLUGIN, &Read::default()).expect("read");
    assert_eq!((plain.private, plain.content), (true, Content::default()));
    assert!(
        !lock(&rig.fake.state)
            .read
            .iter()
            .any(|kind| kind == WIN_TEXT)
    );
    assert!(lock(&rig.traced).is_empty());
    let asked = Read::new().with_include_private(true);
    let given = rig.clipboard.read(PLUGIN, &asked).expect("read");
    assert_eq!(given.content.text, Some(Data::Inline(SECRET.into())));
    let own = rig.clipboard.read("", &asked).expect("read");
    assert_eq!(own.content.text, Some(Data::Inline(SECRET.into())));
    let traced = lock(&rig.traced);
    assert_eq!(traced.len(), 1);
    assert_eq!(
        (traced[0].plugin.as_str(), traced[0].what),
        (PLUGIN, What::Clipboard)
    );
    assert!(!traced[0].detail.contains(SECRET));
}

#[test]
fn a_mark_that_cannot_be_read_hides_and_a_yes_does_not() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    let text = payload::wide_text("open");
    rig.fake.copy(&[
        (WIN_TEXT, &text),
        ("CanIncludeInClipboardHistory", &[1, 0, 0, 0]),
    ]);
    assert_eq!(seen.take(&rig.clipboard)[0]["private"], json!(false));
    lock(&rig.fake.state).unreadable = vec!["CanUploadToCloudClipboard".to_owned()];
    rig.fake.copy(&[
        (WIN_TEXT, &text),
        ("CanUploadToCloudClipboard", &[1, 0, 0, 0]),
    ]);
    assert_eq!(seen.take(&rig.clipboard)[0]["private"], json!(true));
}

#[test]
fn the_kept_changes_are_bounded_by_number_size_and_age() {
    let rig = rig();
    let listening = rig.clipboard.keep_listening().expect("listening");
    for number in 0..KEEP_CHANGES + 3 {
        rig.fake.copy_text(&format!("number {number}"));
        rig.clipboard.settle();
    }
    let all = Seen::of(&rig.clipboard, PLUGIN, Some(0));
    let texts = all.texts(&rig.clipboard);
    assert_eq!((texts.len(), texts[0].as_str()), (KEEP_CHANGES, "number 3"));
    assert_eq!(kept_files(&rig.dir), KEEP_CHANGES);
    rig.clock.pass(KEEP_MS);
    let later = Seen::of(&rig.clipboard, "later", Some(0));
    assert!(later.take(&rig.clipboard).is_empty());
    assert_eq!(kept_files(&rig.dir), 0);
    let big = "x".repeat(30 << 20);
    for _ in 0..3 {
        rig.fake.copy_text(&big);
        rig.clipboard.settle();
    }
    assert_eq!(kept_files(&rig.dir), 2);
    drop(listening);
}

#[test]
fn a_damaged_or_expired_file_is_dropped_when_loading() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.copy_text("good");
    let good = seq_of(&seen.take(&rig.clipboard)[0]);
    let folder = rig.dir.join("kept");
    let whole = fs::read(folder.join(format!("{good}.clip"))).expect("read");
    fs::write(folder.join("8.clip"), &whole[..whole.len() - 1]).expect("write");
    fs::write(folder.join("9.clip"), b"nonsense").expect("write");
    let (again, _) = build(&rig.dir, &rig.fake, &rig.clock, &rig.traced);
    assert_eq!(kept_files(&rig.dir), 1);
    rig.clock.pass(KEEP_MS);
    let (_later, _) = build(&rig.dir, &rig.fake, &rig.clock, &rig.traced);
    assert_eq!(kept_files(&rig.dir), 0);
    drop(again);
}

#[test]
fn what_the_main_program_writes_says_whom_it_was_for() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    let request = Write::new(Content::new()
            .with_text(Some(Data::Inline("plain".into())))
            .with_html(Some(Data::Inline("<i>plain</i>".into())))
            .with_image(Some(Data::Inline(STANDARD.encode(picture::sample_png(2, 2)))))
            .with_files(Vec::new()))
        .with_unrecorded(false);
    rig.clipboard.write("translator", request).expect("written");
    let changes = seen.take(&rig.clipboard);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0]["writtenBy"], json!("translator"));
    assert_eq!(text_of(&changes[0]), "plain");
    let kinds: Vec<String> = rig.fake.items()[0]
        .iter()
        .map(|one| one.0.clone())
        .collect();
    assert_eq!(kinds, [WIN_TEXT, WIN_HTML, WIN_PNG, WIN_DIBV5]);
    rig.clipboard
        .write(
            "",
            Write::new(Content::text("own")).with_unrecorded(false),
        )
        .expect("written");
    assert_eq!(
        seen.take(&rig.clipboard)[0]["writtenBy"],
        json!(MAIN_PROGRAM)
    );
    assert_eq!(
        rig.clipboard.owner().expect("owner").written_by.as_deref(),
        Some(MAIN_PROGRAM)
    );
    rig.fake.copy_text("someone else");
    assert_eq!(seen.take(&rig.clipboard)[0]["writtenBy"], Value::Null);
    assert_eq!(rig.clipboard.owner().expect("owner").written_by, None);
}

mod late;
mod writes;
