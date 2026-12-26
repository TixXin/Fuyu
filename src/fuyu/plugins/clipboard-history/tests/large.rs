use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use clipboard_history::book::lock;
use clipboard_history::{History, store};
use fuyu_plugin::api::{BoxFuture, Caller, Failure, Out};
use fuyu_plugin::fake::Fake;
use fuyu_system_base::blob::FakeBlob;
use fuyu_system_data::db::{Changes, Close, Db, DbV1, Execute, FakeDb, Open, Opened, Page, Query, Statement, Transaction, Value};
use fuyu_system_data::fs::FakeFs;
use fuyu_system_input::clipboard::{
    Borrow, Borrowed, Change, Clipboard, ClipboardV1, Content, Current, Data, FakeClipboard, Formats, GiveBack, Kind, Owner, Read, Write,
};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use serde_json::json;

#[allow(dead_code)]
mod support;
use support::*;

const MB: usize = 1 << 20;

type Side = (Option<String>, Option<String>);

#[derive(Default)]
struct Shelf {
    inner: FakeDb,
    pieces: Mutex<BTreeMap<(i64, i64), String>>,
    texts: Mutex<BTreeMap<String, Side>>,
    items: Mutex<BTreeMap<String, String>>,
    left: AtomicUsize,
}

fn words(value: &Value) -> Option<String> {
    if let Value::Text(text) = value { Some(text.clone()) } else { None }
}

fn part(whole: &str, params: &[Value]) -> Value {
    let [_, Value::Integer(from), Value::Integer(length)] = params else { panic!("a range") };
    let from = usize::try_from(*from).unwrap() - 1;
    let until = whole.len().min(from + usize::try_from(*length).unwrap());
    Value::Blob(whole.as_bytes()[from..until].to_vec())
}

fn size(text: &Option<String>) -> Value {
    text.as_ref().map_or(Value::Null, |text| Value::Integer(i64::try_from(text.len()).unwrap()))
}

impl Shelf {
    fn run(&self, statement: &Statement) {
        let (sql, params) = (statement.sql.as_str(), &statement.params);
        let mut pieces = self.pieces.lock().unwrap();
        if sql == "DELETE FROM pieces" {
            pieces.clear();
        } else if sql.starts_with("INSERT INTO pieces") {
            let [Value::Integer(side), Value::Integer(n), Value::Text(body)] = params.as_slice() else { panic!("a piece") };
            pieces.insert((*side, *n), body.clone());
        } else if sql.starts_with("INSERT OR REPLACE INTO texts") {
            let joined = |side: i64| {
                let found: Vec<&str> = pieces.range((side, 0)..(side + 1, 0)).map(|(_, body)| body.as_str()).collect();
                (!found.is_empty()).then(|| found.concat())
            };
            let side = if sql.contains("group_concat") { (joined(0), joined(1)) } else { (words(&params[1]), words(&params[2])) };
            self.texts.lock().unwrap().insert(words(&params[0]).unwrap(), side);
        }
    }

    fn room(&self) -> Result<(), Failure> {
        match self.left.load(Ordering::SeqCst) {
            0 => Ok(()),
            1 => Err(Failure::new("disk-full", "no room")),
            left => {
                self.left.store(left - 1, Ordering::SeqCst);
                Ok(())
            }
        }
    }

    fn rows(&self, statement: &Statement) -> Vec<Vec<Value>> {
        let (sql, params) = (statement.sql.as_str(), &statement.params);
        let items = self.items.lock().unwrap();
        let field = |body: &str, name: &str| {
            let body: serde_json::Value = serde_json::from_str(body).unwrap();
            body[name].as_str().map(str::to_owned)
        };
        if sql.starts_with("SELECT id, CASE WHEN json_valid(body)") {
            let row = |(id, body): (&String, &String)| {
                let mut rest: serde_json::Value = serde_json::from_str(body).unwrap();
                rest.as_object_mut().unwrap().retain(|key, _| key != "text" && key != "html");
                vec![Value::Text(id.clone()), Value::Text(rest.to_string()), size(&field(body, "text")), size(&field(body, "html"))]
            };
            return items.iter().map(row).collect();
        }
        let id = params.first().and_then(words).unwrap_or_default();
        if sql.contains("FROM items WHERE id") {
            let name = if sql.contains("'$.text'") { "text" } else { "html" };
            return items.get(&id).map(|body| vec![part(&field(body, name).unwrap(), params)]).into_iter().collect();
        }
        let texts = self.texts.lock().unwrap();
        let Some((text, html)) = texts.get(&id) else { return Vec::new() };
        let row = if sql.starts_with("SELECT text, html") {
            let [_, Value::Integer(most)] = params.as_slice() else { panic!("a limit") };
            let whole = [text, html].into_iter().flatten().map(String::len).sum::<usize>();
            if whole > usize::try_from(*most).unwrap() {
                return Vec::new();
            }
            [text, html].map(|side| side.clone().map_or(Value::Null, Value::Text)).to_vec()
        } else if sql.starts_with("SELECT octet_length(text)") {
            vec![size(text), size(html)]
        } else if sql.contains("CAST(text") {
            vec![part(text.as_deref().unwrap(), params)]
        } else {
            vec![part(html.as_deref().unwrap(), params)]
        };
        vec![row]
    }
}

impl Db for Shelf {
    fn open(&self, caller: Caller, request: Open) -> BoxFuture<'_, Result<Opened, Failure>> {
        self.inner.open(caller, request)
    }

    fn execute(&self, caller: Caller, request: Execute) -> BoxFuture<'_, Result<Changes, Failure>> {
        if let Err(failure) = self.room() {
            return Box::pin(async { Err(failure) });
        }
        self.run(&request.statement);
        self.inner.execute(caller, request)
    }

    fn transaction(&self, caller: Caller, request: Transaction) -> BoxFuture<'_, Result<Vec<Changes>, Failure>> {
        if let Err(failure) = self.room() {
            return Box::pin(async { Err(failure) });
        }
        request.statements.iter().for_each(|statement| self.run(statement));
        self.inner.transaction(caller, request)
    }

    fn close(&self, caller: Caller, request: Close) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.close(caller, request)
    }

    fn query(&self, caller: Caller, request: Query, out: Out<Page>) -> BoxFuture<'_, Result<(), Failure>> {
        let rows = self.rows(&request.statement);
        if rows.is_empty() {
            return self.inner.query(caller, request, out);
        }
        Box::pin(async move { out.send(&Page { columns: Vec::new(), rows }) })
    }
}

#[derive(Default)]
struct Board {
    inner: FakeClipboard,
    fs: Arc<FakeFs>,
    took: Mutex<Vec<(String, usize)>>,
}

impl Clipboard for Board {
    fn read(&self, caller: Caller, request: Read) -> BoxFuture<'_, Result<Current, Failure>> {
        self.inner.read(caller, request)
    }

    fn write(&self, caller: Caller, request: Write) -> BoxFuture<'_, Result<(), Failure>> {
        for data in [&request.content.text, &request.content.html].into_iter().flatten() {
            let (whole, inline) = match data {
                Data::Inline(text) => (text.clone(), text.len()),
                Data::Path(path) => (String::from_utf8(self.fs.file(&format!("data/{OWN}/{path}")).expect("it is there")).unwrap(), 0),
                Data::Blob(_) => panic!("not lent"),
            };
            self.took.lock().unwrap().push((whole, inline));
        }
        self.inner.write(caller, request)
    }

    fn formats(&self, caller: Caller, request: ()) -> BoxFuture<'_, Result<Formats, Failure>> {
        self.inner.formats(caller, request)
    }

    fn owner(&self, caller: Caller, request: ()) -> BoxFuture<'_, Result<Owner, Failure>> {
        self.inner.owner(caller, request)
    }

    fn borrow(&self, caller: Caller, request: Borrow) -> BoxFuture<'_, Result<Borrowed, Failure>> {
        self.inner.borrow(caller, request)
    }

    fn give_back(&self, caller: Caller, request: GiveBack) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.give_back(caller, request)
    }
}

fn png(bytes: usize) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend([0, 0, 15, 0, 0, 0, 8, 112, 8, 6, 0, 0, 0]);
    png.resize(bytes, 7);
    png
}

fn lent(blob: &FakeBlob, bytes: Vec<u8>) -> Option<Data> {
    Some(Data::Blob(blob.put(OWN, bytes)))
}

fn picture(world: &mut World, fake: &mut Fake<History>, bytes: usize) {
    let content = Content { image: lent(&world.blob, png(bytes)), ..Content::default() };
    world.copy(fake, Change { kinds: vec![Kind::Image], content, ..Change::default() });
}

fn copied(world: &mut World, fake: &mut Fake<History>, text: &str, html: Option<&str>) {
    let html = html.and_then(|html| lent(&world.blob, html.into()));
    let content = Content { text: lent(&world.blob, text.into()), html, ..Content::default() };
    world.copy(fake, Change { kinds: vec![Kind::Text, Kind::Html], content, ..Change::default() });
}

fn says(fake: &mut Fake<History>, part: &str) -> bool {
    fake.texts(&page()).iter().any(|text| text.contains(part))
}

fn now<T>(work: impl Future<Output = T>) -> T {
    match std::pin::pin!(work).poll(&mut std::task::Context::from_waker(std::task::Waker::noop())) {
        std::task::Poll::Ready(value) => value,
        std::task::Poll::Pending => panic!("the made-up services answer at once"),
    }
}

#[test]
fn large_pictures_and_texts_are_kept_with_the_settings_as_they_come() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    for bytes in [5 * MB, 10 * MB] {
        picture(&mut world, &mut fake, bytes);
    }
    assert_eq!((ids(&mut fake).len(), world.blob.saved().len()), (2, 2));
    copied(&mut world, &mut fake, &"x".repeat(4 * MB), None);
    copied(&mut world, &mut fake, &"y".repeat(2_800_000), Some(&"z".repeat(2 * MB)));
    let full_of_marks = "\"\n\u{1b}".repeat(MB / 3);
    copied(&mut world, &mut fake, &full_of_marks, Some(&"<a b=\"c\">".repeat(MB / 9)));
    assert_eq!(ids(&mut fake).len(), 5);
    assert!(!says(&mut fake, "没有记下"));
    let book = lock(&fake.plugin().book);
    let cut: Vec<bool> = book.items.iter().map(|item| item.truncated).collect();
    assert_eq!(cut, [false, true, true, false, false]);
}

#[test]
fn a_key_inside_a_long_text_is_found_wherever_it_stands_and_the_text_is_still_copied_back() {
    let key = "sk-abcdefghij0123456789ABCD";
    for text in [format!("{key} {}", "词 word ".repeat(100_000)), format!("{}token={key}", "词 word ".repeat(100_000))] {
        assert!(clipboard_history::secrets::hidden(&text).is_some_and(|shown| !shown.contains(key) && shown.contains("sk-a")));
        let mut world = World::new();
        let (db, board) = (Arc::new(Shelf::default()), Arc::new(Board { fs: world.fs.clone(), ..Board::default() }));
        let mut fake = world.fake().serve::<DbV1>(db).serve::<ClipboardV1>(board.clone()).start();
        copied(&mut world, &mut fake, &text, None);
        let id = ids(&mut fake).remove(0);
        assert!(lock(&fake.plugin().book).items[0].masked);
        fake.tap(&page(), &id);
        assert!(*board.took.lock().unwrap() == [(text, 0)]);
    }
}

#[test]
fn a_picture_past_the_limit_is_said_to_be_too_large_until_the_next_copy() {
    let mut world = World::new();
    let mut fake = world.fake().start();
    fake.show(&page());
    picture(&mut world, &mut fake, 10 * MB + 1);
    assert!(ids(&mut fake).is_empty() && says(&mut fake, "刚复制的图太大，没有记下"));
    picture(&mut world, &mut fake, 9 * MB);
    assert!(ids(&mut fake).len() == 1 && !says(&mut fake, "没有记下"));
}

#[test]
fn a_text_of_eight_megabytes_is_stored_whole_and_copied_back_whole() {
    let mut world = World::new();
    let (db, board) = (Arc::new(Shelf::default()), Arc::new(Board { fs: world.fs.clone(), ..Board::default() }));
    let mut fake = world.fake().setting("maxTextKb", 0).serve::<DbV1>(db.clone()).serve::<ClipboardV1>(board.clone()).start();
    let text = "长的\"文字\"\n".repeat(8 * MB / 15);
    let html = "<b>\"é\"</b>\t".repeat(4 * MB / 13);
    copied(&mut world, &mut fake, &text, Some(&html));
    let id = ids(&mut fake).remove(0);
    let stored = now(store::side(&*db, 1, &id)).unwrap().unwrap();
    assert!(stored == (Some(text.clone()), Some(html.clone())));
    assert!(db.pieces.lock().unwrap().is_empty());

    fake.tap(&page(), &id);
    let took = std::mem::take(&mut *board.took.lock().unwrap());
    assert!(took == [(text, 0), (html, 0)]);
    let Some(Data::Path(path)) = board.inner.content().text else { panic!("handed over as a file") };
    assert!(world.fs.file(&format!("data/{OWN}/{path}")).is_none(), "cleared away");

    copied(&mut world, &mut fake, "short", None);
    let id = ids(&mut fake).remove(0);
    fake.tap(&page(), &id);
    assert_eq!(*board.took.lock().unwrap(), [("short".to_owned(), 5)]);
}

#[test]
fn a_long_text_cut_short_on_its_way_to_the_disk_is_written_whole_later() {
    let mut world = World::new();
    let db = Arc::new(Shelf::default());
    let mut fake = world.fake().setting("maxTextKb", 4096).serve::<DbV1>(db.clone()).start();
    let text = "word ".repeat(600_000);
    db.left.store(5, Ordering::SeqCst);
    copied(&mut world, &mut fake, &text, None);
    let id = ids(&mut fake).remove(0);
    assert!(db.texts.lock().unwrap().is_empty() && !db.pieces.lock().unwrap().is_empty());
    assert!(!db.inner.ran().iter().any(|one| one.sql.contains("INTO items")));
    db.left.store(0, Ordering::SeqCst);
    ring(&mut fake, "save");
    assert!(now(store::side(&*db, 1, &id)).unwrap() == Some((Some(text), None)));
    assert!(db.inner.ran().iter().any(|one| one.sql.contains("INTO items")));
}

#[test]
fn a_long_entry_of_the_old_version_comes_over_whole() {
    let world = World::new();
    let db = Arc::new(Shelf::default());
    let text = "旧的一段\"话\"\n".repeat(300_000);
    let html = "<b>旧</b>".repeat(100_000);
    let body = json!({ "id": "n1", "kind": "text", "hash": "h1", "copiedAt": 7, "preview": "旧的", "note": "记着", "text": text, "html": html });
    let body = body.to_string();
    assert!(body.len() > 4 * MB);
    db.items.lock().unwrap().insert("n1".to_owned(), body);
    world.fs.put("C:/old-home/clipboard-history.db", b"sqlite".to_vec());
    for cells in [vec![], vec![], vec!["1"], vec![]] {
        let rows = cells.into_iter().map(|cell: &str| vec![Value::Text(cell.to_owned())]).collect();
        db.inner.answer(Page { columns: Vec::new(), rows });
    }
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home("C:\\old-home");
    let mut fake = world.fake().serve::<DbV1>(db.clone()).serve::<LegacyV1>(legacy).start();
    assert_eq!(ids(&mut fake), ["n1"]);
    assert_eq!(lock(&fake.plugin().book).items[0].note, "记着");
    assert!(now(store::side(&*db, 1, "n1")).unwrap() == Some((Some(text), Some(html))));
}
