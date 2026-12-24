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
        Some(Program {
            name: "editor.exe".to_owned(),
            path: "C:/editor.exe".to_owned(),
            guessed: false,
        })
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
        let mut flow = clipboard.watch(owner, Watch { after }, heard.out());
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
    Read {
        seq: Some(seq),
        include_private: true,
        ..Read::default()
    }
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
    let only = Read {
        kinds: vec![Kind::Text],
        ..Read::default()
    };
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
    let asked = Read {
        include_private: true,
        ..Read::default()
    };
    let given = rig.clipboard.read(PLUGIN, &asked).expect("read");
    assert_eq!(given.content.text, Some(Data::Inline(SECRET.into())));
    let own = rig.clipboard.read("", &asked).expect("read");
    assert_eq!(own.content.text, Some(Data::Inline(SECRET.into())));
    let traced = lock(&rig.traced);
    assert_eq!(traced.len(), 1);
    assert_eq!(
        (traced[0].plugin.as_str(), traced[0].what),
        (PLUGIN, What::OtherSecret)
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
    seen.take(&rig.clipboard);
    fs::write(rig.dir.join("kept").join("9.clip"), b"nonsense").expect("write");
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
    let request = Write {
        content: Content {
            text: Some(Data::Inline("plain".into())),
            html: Some(Data::Inline("<i>plain</i>".into())),
            image: Some(Data::Inline(STANDARD.encode(picture::sample_png(2, 2)))),
            files: Vec::new(),
        },
        unrecorded: false,
    };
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
            Write {
                content: Content::text("own"),
                unrecorded: false,
            },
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

#[test]
fn an_unrecorded_write_is_marked_for_both_systems_and_not_kept() {
    for (dialect, mark) in [
        (Dialect::Windows, "CanUploadToCloudClipboard"),
        (Dialect::Mac, marks::CONCEALED),
    ] {
        let rig = rig_of(dialect);
        let seen = Seen::of(&rig.clipboard, PLUGIN, None);
        let request = Write {
            content: Content::text(SECRET),
            unrecorded: true,
        };
        rig.clipboard.write("vault", request).expect("written");
        let change = seen.take(&rig.clipboard).remove(0);
        assert_says_only_that_it_is_private(&change, mark);
        assert!(rig.fake.items()[0].iter().any(|one| one.0 == mark));
        assert_eq!(kept_files(&rig.dir), 0);
        let asked = Read {
            include_private: true,
            ..Read::default()
        };
        let current = rig.clipboard.read("vault", &asked).expect("read");
        assert_eq!(
            (current.private, current.written_by.as_deref()),
            (true, Some("vault"))
        );
        assert_eq!(current.content.text, Some(Data::Inline(SECRET.into())));
    }
}

#[test]
fn a_mac_write_puts_every_file_in_its_own_item() {
    let rig = rig_of(Dialect::Mac);
    let file = |name: &str| {
        let path = rig.dir.join(name);
        fs::write(&path, b"x").expect("file");
        app_system_base::path::to_slash(&path)
    };
    let files = vec![file("a b.txt"), file("c.txt")];
    let content = Content {
        text: Some(Data::Inline("two files".into())),
        html: Some(Data::Inline("<b>two</b>".into())),
        image: Some(Data::Inline(STANDARD.encode(picture::sample_png(1, 1)))),
        files: files.clone(),
    };
    rig.clipboard
        .write(
            "p",
            Write {
                content,
                unrecorded: false,
            },
        )
        .expect("written");
    let items = rig.fake.items();
    let kinds: Vec<&str> = items[0].iter().map(|one| one.0.as_str()).collect();
    assert_eq!(kinds, [MAC_TEXT, MAC_HTML, MAC_PNG, MAC_FILE]);
    assert_eq!(items.len(), 2);
    if cfg!(not(windows)) {
        assert_eq!(
            rig.clipboard
                .read("p", &Read::default())
                .expect("read")
                .content
                .files,
            files
        );
    }
}

#[test]
fn a_write_that_cannot_be_done_says_why_and_changes_nothing() {
    let rig = rig();
    rig.fake.copy_text("untouched");
    let before = rig.fake.items();
    let write = |content: Content| {
        rig.clipboard.write(
            "p",
            Write {
                content,
                unrecorded: false,
            },
        )
    };
    assert_eq!(code(write(Content::default())), Code::Invalid);
    let html = Content {
        html: Some(Data::Inline("<b/>".into())),
        ..Content::default()
    };
    assert_eq!(code(write(html)), Code::Invalid);
    let image = |data| Content {
        image: Some(data),
        ..Content::default()
    };
    assert_eq!(
        code(write(image(Data::Inline("***".into())))),
        Code::Invalid
    );
    assert_eq!(
        code(write(image(Data::Inline(STANDARD.encode("not a png"))))),
        Code::Invalid
    );
    assert_eq!(code(write(image(Data::Blob(99)))), Code::NotFound);
    assert_eq!(
        code(write(image(Data::Path("relative.png".into())))),
        Code::Invalid
    );
    let gone = app_system_base::path::to_slash(&rig.dir.join("gone.png"));
    assert_eq!(code(write(image(Data::Path(gone.clone())))), Code::NotFound);
    let files = Content {
        files: vec![gone],
        ..Content::default()
    };
    assert_eq!(code(write(files)), Code::NotFound);
    let relative = Content {
        files: vec!["a.txt".into()],
        ..Content::default()
    };
    assert_eq!(code(write(relative)), Code::Invalid);
    let not_text = rig.blobs.put("p", vec![0xff, 0xfe]).expect("blob");
    let text = Content {
        text: Some(Data::Blob(not_text)),
        ..Content::default()
    };
    assert_eq!(code(write(text)), Code::Invalid);
    let theirs = rig.blobs.put("other", b"x".to_vec()).expect("blob");
    let stolen = Content {
        text: Some(Data::Blob(theirs)),
        ..Content::default()
    };
    assert_eq!(code(write(stolen)), Code::NotFound);
    assert_eq!(rig.fake.items(), before);
    lock(&rig.fake.state).busy = true;
    assert_eq!(code(write(Content::text("x"))), Code::Busy);
    lock(&rig.fake.state).busy = false;
    lock(&rig.fake.state).refused_writes = 1;
    assert_eq!(code(write(Content::text("x"))), Code::Failed);
}

#[test]
fn text_and_pictures_can_come_from_blobs_and_files_and_reading_a_file_is_traced() {
    let rig = rig();
    let path = rig.dir.join("note.txt");
    fs::write(&path, "from a file").expect("file");
    let path = app_system_base::path::to_slash(&path);
    let blob = rig.blobs.put("p", picture::sample_png(2, 1)).expect("blob");
    let content = Content {
        text: Some(Data::Path(path.clone())),
        image: Some(Data::Blob(blob)),
        ..Content::default()
    };
    rig.clipboard
        .write(
            "p",
            Write {
                content,
                unrecorded: false,
            },
        )
        .expect("written");
    let current = rig.clipboard.read("p", &Read::default()).expect("read");
    assert_eq!(
        current.content.text,
        Some(Data::Inline("from a file".into()))
    );
    assert!(matches!(current.content.image, Some(Data::Blob(_))));
    let traced = lock(&rig.traced);
    let detail = format!("read {path}");
    assert_eq!(
        (traced[0].what, &traced[0].detail),
        (What::OutsideFile, &detail)
    );
}

#[test]
fn reading_gives_only_what_is_asked_for_and_reports_a_busy_clipboard() {
    let rig = rig();
    rig.fake.copy(&[
        (WIN_TEXT, &payload::wide_text("words")),
        (WIN_HTML, &payload::cf_html("<p>words</p>")),
    ]);
    let only = Read {
        kinds: vec![Kind::Html],
        ..Read::default()
    };
    let current = rig.clipboard.read(PLUGIN, &only).expect("read");
    assert_eq!(current.kinds, [Kind::Text, Kind::Html]);
    assert_eq!(current.content.text, None);
    assert_eq!(
        current.content.html,
        Some(Data::Inline("<p>words</p>".into()))
    );
    let formats = rig.clipboard.formats().expect("formats");
    assert_eq!(formats.names, [WIN_TEXT, WIN_HTML]);
    assert!(!formats.private);
    assert_eq!(
        rig.clipboard
            .owner()
            .expect("owner")
            .program
            .expect("program")
            .name,
        "editor.exe"
    );
    lock(&rig.fake.state).busy = true;
    assert_eq!(code(rig.clipboard.read(PLUGIN, &only)), Code::Busy);
    assert_eq!(code(rig.clipboard.formats()), Code::Busy);
    assert_eq!(code(rig.clipboard.owner()), Code::Busy);
}

#[test]
fn a_clipboard_that_changes_under_the_reader_is_read_again() {
    let rig = rig();
    rig.fake.copy_text("settles");
    lock(&rig.fake.state).shifting = 2;
    let current = rig.clipboard.read(PLUGIN, &Read::default()).expect("read");
    assert_eq!(current.content.text, Some(Data::Inline("settles".into())));
    lock(&rig.fake.state).shifting = usize::MAX;
    assert_eq!(
        code(rig.clipboard.read(PLUGIN, &Read::default())),
        Code::Busy
    );
}

fn original() -> Vec<(String, Vec<u8>)> {
    vec![
        (WIN_TEXT.to_owned(), payload::wide_text("mine")),
        ("Rich Text Format".to_owned(), b"{rtf}".to_vec()),
    ]
}

#[test]
fn a_borrowed_clipboard_comes_back_and_nothing_in_between_is_announced() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.put(vec![original()]);
    assert_eq!(seen.texts(&rig.clipboard), ["mine"]);
    let loan = rig.clipboard.borrow("paste").expect("borrowed");
    assert_eq!(code(rig.clipboard.borrow("second")), Code::Busy);
    assert_eq!(
        code(rig.clipboard.write(
            "other",
            Write {
                content: Content::text("x"),
                unrecorded: false
            }
        )),
        Code::Busy
    );
    loan.write(Write {
        content: Content::text("temporary"),
        unrecorded: false,
    })
    .expect("written");
    rig.fake.copy_text("the target answers");
    assert!(seen.take(&rig.clipboard).is_empty());
    loan.give_back().expect("given back");
    assert_eq!(rig.fake.items(), vec![original()]);
    assert!(seen.take(&rig.clipboard).is_empty());
    rig.fake.copy_text("after");
    assert_eq!(seen.texts(&rig.clipboard), ["after"]);
}

#[test]
fn a_change_made_just_before_borrowing_is_still_announced() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    {
        let mut state = lock(&rig.fake.state);
        state.items = vec![original()];
        state.version += 1;
    }
    let loan = rig.clipboard.borrow("paste").expect("borrowed");
    drop(loan);
    assert_eq!(seen.texts(&rig.clipboard), ["mine"]);
}

#[test]
fn a_loan_can_be_kept_when_someone_else_has_copied_meanwhile() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.put(vec![original()]);
    seen.take(&rig.clipboard);
    let loan = rig.clipboard.borrow("selection").expect("borrowed");
    loan.write(Write {
        content: Content::text("temporary"),
        unrecorded: false,
    })
    .expect("written");
    let mine = loan.version();
    rig.fake.copy_text("the user copied");
    assert!(!loan.give_back_if_still(mine).expect("kept"));
    assert_eq!(seen.texts(&rig.clipboard), ["the user copied"]);
}

#[test]
fn a_clipboard_that_cannot_be_saved_is_left_alone() {
    let rig = rig();
    rig.fake.put(vec![original()]);
    lock(&rig.fake.state).unreadable = vec![WIN_TEXT.to_owned(), "Rich Text Format".to_owned()];
    assert_eq!(code(rig.clipboard.borrow("p")), Code::Failed);
    assert_eq!(rig.fake.items(), vec![original()]);
    lock(&rig.fake.state).unreadable.clear();
    lock(&rig.fake.state).busy = true;
    assert_eq!(code(rig.clipboard.borrow("p")), Code::Busy);
}

#[test]
fn putting_back_is_tried_again_when_the_clipboard_refuses() {
    let rig = rig();
    rig.fake.put(vec![original()]);
    let loan = rig.clipboard.borrow("p").expect("borrowed");
    loan.write(Write {
        content: Content::text("temporary"),
        unrecorded: false,
    })
    .expect("written");
    lock(&rig.fake.state).refused_writes = 2;
    loan.give_back().expect("given back");
    assert_eq!(rig.fake.items(), vec![original()]);
    let loan = rig.clipboard.borrow("p").expect("borrowed");
    loan.write(Write {
        content: Content::text("temporary"),
        unrecorded: false,
    })
    .expect("written");
    lock(&rig.fake.state).refused_writes = usize::MAX;
    assert_eq!(code(loan.give_back()), Code::Failed);
    lock(&rig.fake.state).refused_writes = 0;
    rig.clipboard
        .borrow("p")
        .expect("free again")
        .give_back()
        .expect("given back");
}

fn put_temporary(rig: &Rig, owner: &str) {
    let request = Write {
        content: Content::text("temporary"),
        unrecorded: false,
    };
    rig.clipboard.write(owner, request).expect("written");
}

#[test]
fn a_plugin_gives_its_own_loan_back_and_a_late_or_stopped_one_is_returned_for_it() {
    let rig = rig();
    rig.fake.put(vec![original()]);
    let loan = rig
        .clipboard
        .lend("p", Borrow::default())
        .expect("lent")
        .loan;
    put_temporary(&rig, "p");
    assert_eq!(code(rig.clipboard.give_back("other", loan)), Code::NotFound);
    rig.clipboard.give_back("p", loan).expect("given back");
    assert_eq!(rig.fake.items(), vec![original()]);
    assert_eq!(code(rig.clipboard.give_back("p", loan)), Code::NotFound);
    rig.clipboard.lend("p", Borrow::default()).expect("lent");
    put_temporary(&rig, "p");
    rig.clipboard.release("other");
    assert_ne!(rig.fake.items(), vec![original()]);
    rig.clipboard.release("p");
    assert_eq!(rig.fake.items(), vec![original()]);
    rig.clipboard
        .lend("p", Borrow { limit_ms: Some(20) })
        .expect("lent");
    put_temporary(&rig, "p");
    let started = std::time::Instant::now();
    while rig.fake.items() != vec![original()] && started.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(rig.fake.items(), vec![original()]);
}

fn lend(rig: &Rig, owner: &str, limit_ms: u32) -> Result<Borrowed> {
    let request = Borrow {
        limit_ms: Some(limit_ms),
    };
    rig.clipboard.lend(owner, request)
}

fn hold_for(rig: &Rig, owner: &str, held_ms: i64) {
    let lent = lend(rig, owner, MAX_LOAN_MS).expect("lent");
    rig.clock.pass(held_ms);
    rig.clipboard
        .give_back(owner, lent.loan)
        .expect("given back");
}

#[test]
fn a_plugin_can_hold_the_clipboard_only_so_long_each_minute() {
    let rig = rig();
    rig.fake.put(vec![original()]);
    hold_for(&rig, "greedy", 7_000);
    let lent = lend(&rig, "greedy", MAX_LOAN_MS).expect("what is left");
    assert_eq!(lent.limit_ms, BUDGET_MS - 7_000);
    rig.clock.pass(i64::from(lent.limit_ms));
    rig.clipboard
        .give_back("greedy", lent.loan)
        .expect("given back");
    assert_eq!(code(lend(&rig, "greedy", 1)), Code::Busy);
    hold_for(&rig, "modest", 100);
    rig.clipboard
        .borrow("greedy")
        .expect("the main program")
        .give_back()
        .expect("back");
    rig.clipboard
        .lend("", Borrow::default())
        .map(|lent| rig.clipboard.give_back("", lent.loan))
        .expect("own")
        .expect("back");
    rig.clock.pass(i64::from(BUDGET_WINDOW_MS));
    assert_eq!(
        lend(&rig, "greedy", 1_000).expect("a new minute").limit_ms,
        1_000
    );
    let traced = lock(&rig.traced);
    assert_eq!(traced.len(), 4);
    assert!(
        traced
            .iter()
            .all(|one| one.what == What::OtherSecret && !one.plugin.is_empty())
    );
}

#[test]
fn quick_loans_count_too_and_so_does_one_that_is_taken_back() {
    let rig = rig();
    rig.fake.put(vec![original()]);
    for _ in 0..(BUDGET_MS / LOAN_COST_MS) - 1 {
        hold_for(&rig, "quick", 0);
    }
    lend(&rig, "quick", 100).expect("the last one");
    rig.clipboard.release("quick");
    assert_eq!(code(lend(&rig, "quick", 1)), Code::Busy);
}

#[test]
fn what_is_set_aside_can_be_put_back_again_and_again_without_a_word() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    put_temporary(&rig, "author");
    rig.fake.put(vec![original()]);
    put_temporary(&rig, "author");
    seen.take(&rig.clipboard);
    let saved = rig.fake.items();
    let aside = rig.clipboard.set_aside().expect("set aside");
    assert_eq!(aside.version(), lock(&rig.fake.state).version);
    for round in ["the selection", "a late copy"] {
        rig.fake.copy_text(round);
        assert!(!aside.put_back(Some(aside.version() - 1)).expect("moved on"));
        assert_ne!(rig.fake.items(), saved);
        assert!(aside.put_back(Some(aside.version())).expect("put back"));
        assert_eq!(rig.fake.items(), saved);
        let version = aside.version();
        assert!(aside.put_back(None).expect("nothing to do"));
        assert_eq!(aside.version(), version);
        assert_eq!(
            rig.clipboard.owner().expect("owner").written_by.as_deref(),
            Some("author")
        );
    }
    drop(aside);
    assert!(seen.take(&rig.clipboard).is_empty());
    assert_eq!(rig.fake.items(), saved);
    rig.fake.copy_text("after");
    assert_eq!(seen.texts(&rig.clipboard), ["after"]);
}

#[test]
fn dropping_what_was_set_aside_only_lets_go() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.put(vec![original()]);
    seen.take(&rig.clipboard);
    let aside = rig.clipboard.set_aside().expect("set aside");
    rig.fake.copy_text("left there");
    drop(aside);
    assert!(seen.take(&rig.clipboard).is_empty());
    assert_eq!(
        rig.clipboard
            .read("", &Read::default())
            .expect("read")
            .content
            .text,
        Some(Data::Inline("left there".into()))
    );
    rig.clipboard
        .borrow("p")
        .expect("free again")
        .give_back()
        .expect("back");
}

#[test]
fn setting_aside_and_borrowing_shut_each_other_out() {
    let rig = rig();
    rig.fake.put(vec![original()]);
    let aside = rig.clipboard.set_aside().expect("set aside");
    assert_eq!(code(rig.clipboard.set_aside()), Code::Busy);
    assert_eq!(code(rig.clipboard.borrow("p")), Code::Busy);
    assert_eq!(code(lend(&rig, "p", 100)), Code::Busy);
    drop(aside);
    let loan = rig.clipboard.borrow("p").expect("free");
    assert_eq!(code(rig.clipboard.set_aside()), Code::Busy);
    drop(loan);
    rig.clipboard.set_aside().expect("free");
}

fn put(rig: &Rig, writer: &str, text: &str, unrecorded: bool) {
    let request = Write {
        content: Content::text(text),
        unrecorded,
    };
    rig.clipboard.write(writer, request).expect("written");
}

#[test]
fn what_is_written_while_set_aside_goes_into_the_history_as_usual() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.put(vec![original()]);
    seen.take(&rig.clipboard);
    let aside = rig.clipboard.set_aside().expect("set aside");
    let before = aside.version();
    rig.fake.copy_text("the selection");
    assert!(seen.take(&rig.clipboard).is_empty());
    put(&rig, "command", "upper case", false);
    let change = seen.take(&rig.clipboard).remove(0);
    assert_eq!(
        (text_of(&change).as_str(), &change["writtenBy"]),
        ("upper case", &json!("command"))
    );
    assert!(!aside.put_back(Some(before)).expect("written over since"));
    put(&rig, "", "own", false);
    assert_eq!(
        seen.take(&rig.clipboard)[0]["writtenBy"],
        json!(MAIN_PROGRAM)
    );
    put(&rig, "command", SECRET, true);
    assert_says_only_that_it_is_private(&seen.take(&rig.clipboard)[0], "unrecorded");
    rig.clipboard.hush(Duration::from_millis(100));
    put(&rig, "command", "hushed", false);
    assert!(seen.take(&rig.clipboard).is_empty());
    thread::sleep(Duration::from_millis(150));
    rig.fake.copy_text("someone else again");
    assert!(seen.take(&rig.clipboard).is_empty());
    drop(aside);
    assert!(seen.take(&rig.clipboard).is_empty());
    let all = Seen::of(&rig.clipboard, "late", Some(0));
    assert_eq!(all.texts(&rig.clipboard), ["mine", "upper case", "own"]);
}

#[test]
fn what_someone_else_wrote_meanwhile_can_become_what_is_put_back() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.put(vec![original()]);
    seen.take(&rig.clipboard);
    let aside = rig.clipboard.set_aside().expect("set aside");
    let theirs = vec![
        (WIN_TEXT.to_owned(), payload::wide_text(SECRET)),
        ("CanIncludeInClipboardHistory".to_owned(), vec![0; 4]),
    ];
    rig.fake.put(vec![theirs.clone()]);
    assert!(aside.retake(aside.version()).expect("taken"));
    rig.fake.copy_text("temporary");
    assert!(aside.put_back(Some(aside.version())).expect("put back"));
    assert_eq!(rig.fake.items(), vec![theirs]);
    drop(aside);
    assert!(seen.take(&rig.clipboard).is_empty());
    assert!(!holds(&saved_bytes(&rig.dir.join("kept")), SECRET));
    assert!(rig.clipboard.formats().expect("formats").private);
}

#[test]
fn a_retake_that_cannot_be_done_leaves_what_was_set_aside() {
    let rig = rig();
    rig.fake.put(vec![original()]);
    let aside = rig.clipboard.set_aside().expect("set aside");
    rig.fake.copy_text("theirs");
    assert!(!aside.retake(aside.version() - 1).expect("another version"));
    lock(&rig.fake.state).unreadable = vec![WIN_TEXT.to_owned()];
    assert_eq!(code(aside.retake(aside.version())), Code::Failed);
    lock(&rig.fake.state).unreadable.clear();
    lock(&rig.fake.state).busy = true;
    assert_eq!(code(aside.retake(aside.version())), Code::Busy);
    lock(&rig.fake.state).busy = false;
    assert!(aside.put_back(None).expect("put back"));
    assert_eq!(rig.fake.items(), vec![original()]);
}

#[test]
fn a_retake_follows_windows_rendering_the_content_and_not_a_mac_change() {
    for (dialect, expected) in [(Dialect::Windows, true), (Dialect::Mac, false)] {
        let rig = rig_of(dialect);
        rig.fake.copy_text("mine");
        let aside = rig.clipboard.set_aside().expect("set aside");
        rig.fake.copy_text("theirs");
        lock(&rig.fake.state).shifting = 1;
        assert_eq!(aside.retake(aside.version()).expect("asked"), expected);
    }
}

#[test]
fn what_cannot_be_saved_or_put_back_is_said() {
    let rig = rig();
    rig.fake.put(vec![original()]);
    lock(&rig.fake.state).unreadable = vec![WIN_TEXT.to_owned(), "Rich Text Format".to_owned()];
    assert_eq!(code(rig.clipboard.set_aside()), Code::Failed);
    lock(&rig.fake.state).unreadable.clear();
    lock(&rig.fake.state).shifting = 1;
    let aside = rig.clipboard.set_aside().expect("saved on the second look");
    rig.fake.copy_text("temporary");
    lock(&rig.fake.state).refused_writes = usize::MAX;
    assert_eq!(code(aside.put_back(None)), Code::Failed);
    lock(&rig.fake.state).refused_writes = 0;
    assert!(aside.put_back(None).expect("put back"));
    assert_eq!(rig.fake.items(), vec![original()]);
}

#[test]
fn quitting_deletes_what_was_kept_and_returns_what_was_borrowed() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.copy_text(SECRET);
    let last = seq_of(&seen.take(&rig.clipboard)[0]);
    assert_eq!(kept_files(&rig.dir), 1);
    fs::write(rig.dir.join("kept").join("3.tmp"), SECRET).expect("write");
    let original = rig.fake.items();
    lend(&rig, "p", 5_000).expect("lent");
    put_temporary(&rig, "p");
    rig.clipboard.close();
    assert_eq!(rig.fake.items(), original);
    assert_eq!(rig.fake.listeners(), 0);
    assert!(!holds(&saved_bytes(&rig.dir.join("kept")), SECRET));
    assert_eq!(code(rig.clipboard.keep_listening().map(drop)), Code::Failed);
    assert_eq!(code(rig.clipboard.borrow("p")), Code::Failed);
    assert_eq!(code(rig.clipboard.set_aside()), Code::Failed);
    rig.clipboard.close();
    drop(seen.flow);
    rig.fake.copy_text("while quit");
    let (again, _) = build(&rig.dir, &rig.fake, &rig.clock, &rig.traced);
    let back = Seen::of(&again, PLUGIN, Some(0));
    assert!(back.take(&again).is_empty());
    rig.fake.copy_text("new");
    assert_eq!(seq_of(&back.take(&again)[0]), last + 1);
}

#[test]
fn a_network_path_put_on_the_clipboard_is_logged_and_allowed() {
    let rig = rig();
    let file = |name: &str| {
        let path = rig.dir.join(name);
        fs::write(&path, b"x").expect("file");
        app_system_base::path::to_slash(&path)
    };
    let (near, far) = (file("near.txt"), file("far.txt"));
    lock(&rig.fake.state).network = vec![far.clone()];
    let content = Content {
        files: vec![near, far.clone()],
        ..Content::default()
    };
    for writer in ["p", ""] {
        let request = Write {
            content: content.clone(),
            unrecorded: false,
        };
        rig.clipboard.write(writer, request).expect("written");
    }
    let traced = lock(&rig.traced);
    assert_eq!(traced.len(), 1);
    assert_eq!(
        (traced[0].plugin.as_str(), traced[0].what, &traced[0].detail),
        ("p", What::OutsideFile, &format!("read {far}"))
    );
}

#[test]
fn a_hush_keeps_changes_to_itself() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.clipboard.hush(Duration::from_millis(150));
    rig.fake.copy_text("copied for a selection");
    assert!(seen.take(&rig.clipboard).is_empty());
    thread::sleep(Duration::from_millis(200));
    rig.fake.copy_text("later");
    assert_eq!(seen.texts(&rig.clipboard), ["later"]);
}

#[test]
fn the_service_answers_each_method_and_names_its_errors() {
    let rig = rig();
    let service = ClipboardService(rig.clipboard.clone());
    let caller = || Caller::of(&Arc::from("p"));
    let write = Write {
        content: Content::text("by service"),
        unrecorded: false,
    };
    wait(service.write(caller(), write)).expect("written");
    let current = wait(service.read(caller(), Read::default())).expect("read");
    assert_eq!(
        (current.written_by.as_deref(), current.kinds),
        (Some("p"), vec![Kind::Text])
    );
    assert_eq!(
        wait(service.formats(caller(), ())).expect("formats").kinds,
        [Kind::Text]
    );
    assert_eq!(
        wait(service.owner(caller(), ()))
            .expect("owner")
            .written_by
            .as_deref(),
        Some("p")
    );
    let loan = wait(service.borrow(caller(), Borrow::default()))
        .expect("lent")
        .loan;
    let busy = wait(service.borrow(caller(), Borrow::default())).expect_err("busy");
    assert_eq!(busy.code, "busy");
    wait(service.give_back(caller(), GiveBack { loan })).expect("given back");
    let gone = wait(service.give_back(caller(), GiveBack { loan })).expect_err("gone");
    assert_eq!(gone.code, "not-found");
    let empty = wait(service.write(caller(), Write::default())).expect_err("invalid");
    assert_eq!(empty.code, "bad-params");
    lock(&rig.fake.state).busy = true;
    for code in [
        wait(service.read(caller(), Read::default()))
            .expect_err("busy")
            .code,
        wait(service.formats(caller(), ())).expect_err("busy").code,
        wait(service.owner(caller(), ())).expect_err("busy").code,
    ] {
        assert_eq!(code, "busy");
    }
}

#[test]
fn a_busy_clipboard_is_read_once_it_is_free() {
    let rig = rig();
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    lock(&rig.fake.state).busy = true;
    rig.fake.copy_text("waited for");
    thread::sleep(Duration::from_millis(250));
    lock(&rig.fake.state).busy = false;
    let started = std::time::Instant::now();
    let mut texts = Vec::new();
    while texts.is_empty() && started.elapsed() < Duration::from_secs(5) {
        thread::sleep(Duration::from_millis(20));
        texts = seen.texts(&rig.clipboard);
    }
    assert_eq!(texts, ["waited for"]);
}

#[test]
fn the_fake_of_the_contract_behaves_like_the_real_one() {
    use fuyu_system_input::clipboard::FakeClipboard;
    let fake = FakeClipboard::default();
    let caller = || Caller::of(&Arc::from("p"));
    let empty = wait(fake.write(caller(), Write::default())).expect_err("nothing");
    assert_eq!(empty.code, "bad-params");
    fake.copy(Content::text("theirs"), false);
    let loan = wait(fake.borrow(caller(), Borrow::default()))
        .expect("lent")
        .loan;
    let busy = wait(fake.borrow(caller(), Borrow::default())).expect_err("busy");
    assert_eq!(busy.code, "busy");
    wait(fake.write(
        caller(),
        Write {
            content: Content::text("mine"),
            unrecorded: true,
        },
    ))
    .expect("written");
    let current = wait(fake.read(caller(), Read::default())).expect("read");
    assert_eq!(
        (current.private, current.written_by.as_deref()),
        (true, Some("p"))
    );
    assert_eq!(current.content, Content::default());
    let asked = Read {
        include_private: true,
        ..Read::default()
    };
    let current = wait(fake.read(caller(), asked)).expect("read");
    assert_eq!(current.content, Content::text("mine"));
    wait(fake.give_back(caller(), GiveBack { loan })).expect("back");
    assert_eq!(fake.content(), Content::text("theirs"));
    let gone = wait(fake.give_back(caller(), GiveBack { loan })).expect_err("gone");
    assert_eq!(gone.code, "not-found");
    assert_eq!(
        wait(fake.formats(caller(), ())).expect("formats").kinds,
        [Kind::Text]
    );
    assert_eq!(
        wait(fake.owner(caller(), ())).expect("owner").written_by,
        None
    );
}

#[test]
fn the_clock_of_a_change_is_the_main_programs() {
    let rig = rig();
    rig.clock.pass(5);
    assert_eq!(rig.clock.wall_ms(), START + 5);
    let seen = Seen::of(&rig.clipboard, PLUGIN, None);
    rig.fake.copy_text("x");
    let change = seen.take(&rig.clipboard).remove(0);
    assert_eq!(change["atMs"], json!(START + 5));
    assert!(seq_of(&change) > START as u64);
}
