use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fuyu_contracts_search::source::{FakeSources, SearchSourceV1};
use fuyu_contracts_sync::data::{FakeSyncData, SyncDataV1};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::Action;
use fuyu_plugin::{Failure, Point, Surface, api::UserAct};
use fuyu_plugin::api::{BoxFuture, Caller, Out};
use fuyu_system_base::blob::{BlobV1, FakeBlob};
use fuyu_system_base::timer::{Due, FakeTimer, TimerV1};
use fuyu_system_data::db::{Changes, Close, Db, DbV1, Execute, FakeDb, Open, Opened, Page, Query, Statement, Transaction, Value};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_input::clipboard::{Change, ClipboardV1, Content, Data, FakeClipboard, Kind};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use snippets::{Act, LINK_LIST, PHRASE_LIST, Snippets};

pub const MANIFEST: &str = include_str!("../../Cargo.toml");
pub const HOME: &str = "C:/old";
pub const DOWNLOADS: &str = "C:/Users/me/Downloads";

#[derive(Default)]
pub struct World {
    pub clipboard: Arc<FakeClipboard>,
    pub blob: Arc<FakeBlob>,
    pub fs: Arc<FakeFs>,
    pub db: Arc<FakeDb>,
    pub legacy: Arc<FakeLegacy>,
    pub shell: Arc<FakeShellIntegration>,
    pub search: Arc<FakeSources>,
    pub sync: Arc<FakeSyncData>,
    pub timer: Arc<FakeTimer>,
    pub broken: Arc<Broken>,
    pub seq: u64,
}

#[derive(Default)]
pub struct Broken {
    pub reads: AtomicBool,
    pub writes: AtomicBool,
}

struct Flaky {
    db: Arc<FakeDb>,
    broken: Arc<Broken>,
}

fn failed<'a, T: Send + 'a>() -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async { Err(Failure::new("internal", "the disk is not there")) })
}

impl Db for Flaky {
    fn open(&self, caller: Caller, request: Open) -> BoxFuture<'_, Result<Opened, Failure>> {
        self.db.open(caller, request)
    }

    fn execute(&self, caller: Caller, request: Execute) -> BoxFuture<'_, Result<Changes, Failure>> {
        self.db.execute(caller, request)
    }

    fn transaction(&self, caller: Caller, request: Transaction) -> BoxFuture<'_, Result<Vec<Changes>, Failure>> {
        let writes = request.statements.iter().any(|one| !one.sql.starts_with("CREATE"));
        if writes && self.broken.writes.load(Ordering::SeqCst) {
            return failed();
        }
        self.db.transaction(caller, request)
    }

    fn close(&self, caller: Caller, request: Close) -> BoxFuture<'_, Result<(), Failure>> {
        self.db.close(caller, request)
    }

    fn query(&self, caller: Caller, request: Query, out: Out<Page>) -> BoxFuture<'_, Result<(), Failure>> {
        if self.broken.reads.load(Ordering::SeqCst) {
            return failed();
        }
        self.db.query(caller, request, out)
    }
}

pub fn ring(fake: &mut Fake<Snippets>) {
    let now = i64::try_from(fake.now()).unwrap();
    let due = Due { id: "save".to_owned(), seq: 1, due_ms: now, fired_ms: now, missed: false };
    fake.emit(TimerV1::due(), &due);
}

pub fn page(columns: &[&str], rows: Vec<Vec<String>>) -> Page {
    Page {
        columns: columns.iter().map(|one| (*one).to_owned()).collect(),
        rows: rows.into_iter().map(|row| row.into_iter().map(Value::Text).collect()).collect(),
    }
}

impl World {
    pub fn new() -> Self {
        let world = Self::default();
        world.fs.set_known(KnownDirs { downloads: Some(DOWNLOADS.to_owned()), ..KnownDirs::default() });
        world
    }

    pub fn fake(&self) -> Fake<Snippets> {
        Fake::new()
            .manifest(MANIFEST)
            .serve::<ClipboardV1>(self.clipboard.clone())
            .serve::<BlobV1>(self.blob.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<DbV1>(Arc::new(Flaky { db: self.db.clone(), broken: self.broken.clone() }))
            .serve::<TimerV1>(self.timer.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<ShellIntegrationV1>(self.shell.clone())
            .serve::<SearchSourceV1>(self.search.clone())
            .serve::<SyncDataV1>(self.sync.clone())
    }

    pub fn start(&self) -> Fake<Snippets> {
        self.fake().start()
    }

    pub fn copy(&mut self, fake: &mut Fake<Snippets>, change: Change) {
        self.seq += 1;
        let change = Change { seq: self.seq, at_ms: i64::try_from(fake.now()).unwrap(), ..change };
        assert_eq!(fake.emit(ClipboardV1::watch(), &change), 1, "the plugin listens to the clipboard");
    }

    pub fn kept(&self) -> BTreeMap<String, String> {
        let mut kept = BTreeMap::new();
        for Statement { sql, params } in self.db.ran() {
            let mut cells = params.into_iter().filter_map(|value| match value {
                Value::Text(text) => Some(text),
                _ => None,
            });
            if sql.starts_with("INSERT INTO kept") {
                kept.insert(cells.next().unwrap(), cells.next().unwrap());
            } else if sql.starts_with("DELETE FROM kept") {
                kept.remove(&cells.next().unwrap());
            }
        }
        kept
    }

    pub fn restarted(&self) -> (World, Fake<Snippets>) {
        let world = World::new();
        let rows = self.kept().into_iter().map(|(key, value)| vec![key, value]).collect();
        world.db.answer(page(&["key", "value"], rows));
        let fake = world.start();
        (world, fake)
    }
}

pub fn text_change(text: &str) -> Change {
    Change { kinds: vec![Kind::Text], content: Content::text(text), ..Change::default() }
}

pub fn blob_change(id: u64) -> Change {
    let content = Content { image: Some(Data::Blob(id)), ..Content::default() };
    Change { kinds: vec![Kind::Image], content, ..Change::default() }
}

pub fn main_page() -> Surface {
    Surface::page("main")
}

pub fn banner() -> Surface {
    Surface::new(Point::Banner, "link")
}

pub fn act(fake: &mut Fake<Snippets>, act: &Act, value: Option<serde_json::Value>) {
    let act = UserAct { action: Action::of(act), value, ..UserAct::default() };
    fake.act(&main_page(), act);
}

pub fn titles(fake: &mut Fake<Snippets>, list: &str) -> Vec<String> {
    fake.rows(&main_page(), list, 0, 2_000)
        .iter()
        .map(|row| row.title.iter().map(|span| span.text.as_str()).collect())
        .collect()
}

pub fn ids(fake: &mut Fake<Snippets>, list: &str) -> Vec<String> {
    fake.rows(&main_page(), list, 0, 2_000).into_iter().map(|row| row.id).collect()
}

pub fn add_phrase(fake: &mut Fake<Snippets>, key: u64, title: &str, text: &str) {
    fake.click(&main_page(), "新建常用语");
    fake.type_into(&main_page(), &format!("title-{key}"), title);
    fake.type_into(&main_page(), &format!("text-{key}"), text);
    fake.click(&main_page(), "保存");
}

pub fn phrases(fake: &mut Fake<Snippets>) -> Vec<String> {
    titles(fake, PHRASE_LIST)
}

pub fn links(fake: &mut Fake<Snippets>) -> Vec<String> {
    ids(fake, LINK_LIST)
}

pub fn show_links(fake: &mut Fake<Snippets>) {
    act(fake, &Act::Tab, Some("links".into()));
}

pub fn bookmark(world: &mut World, fake: &mut Fake<Snippets>, url: &str) {
    world.copy(fake, text_change(url));
    fake.click(&banner(), "收藏");
}
