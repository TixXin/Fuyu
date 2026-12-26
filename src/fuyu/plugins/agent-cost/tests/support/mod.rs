#![allow(dead_code)]

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use agent_cost::AgentCost;
use fuyu_plugin::{
    Failure, Node, Point, Surface,
    api::{BoxFuture, Caller, Out, UserAct},
    fake::Fake,
};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::{
    db::{Changes, Close, Db, DbV1, Execute, Open, Opened, Page, Query, Statement, Transaction, Value as DbValue},
    fs::{At, Contents, Edit as FsEdit, FakeFs, Fs, FsV1, KnownDirs, Listing, Put, Read, Remove, Rename, Stat, Status},
    scan::{Branch, Lines, LinesPage, Scan, ScanV1, Tree, TreePage},
};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::process::{FakeProcess, ProcessV1};
use fuyu_system_net::net::{Chunk, FakeNet, NetV1, Validators};
use serde_json::{Value, json};

pub const CARGO_TOML: &str = include_str!("../../Cargo.toml");
pub const NOW_MS: u64 = 1_800_000_000_000;
pub const TODAY_KEY: &str = "2027-01-15";
pub const HOME_DIR: &str = "C:/Users/demo";

pub fn main_page() -> Surface {
    Surface::new(Point::IslandPage, "main")
}

#[derive(Default)]
struct FsMeta {
    mtimes: BTreeMap<String, u64>,
    reads: Vec<(String, u64, Option<u64>)>,
    mutations: Vec<String>,
    fail_reads: BTreeSet<String>,
}

#[derive(Default)]
pub struct TestFs {
    inner: FakeFs,
    meta: Mutex<FsMeta>,
}

impl TestFs {
    pub fn new(home: &str) -> Self {
        let fs = Self::default();
        fs.inner.set_known(KnownDirs {
            home: (!home.is_empty()).then(|| home.to_owned()),
            ..KnownDirs::default()
        });
        fs
    }

    pub fn put_timed(&self, path: &str, bytes: impl Into<Vec<u8>>, mtime_ms: u64) {
        let clean = path.replace('\\', "/");
        self.inner.put(&clean, bytes);
        self.lock_meta().mtimes.insert(clean, mtime_ms);
    }

    pub fn remove_file(&self, path: &str) {
        let clean = path.replace('\\', "/");
        let mut fut = self.inner.remove(
            Caller::default(),
            Remove {
                path: clean.clone(),
                recursive: false,
                permanent: true,
            },
        );
        let _ = fut
            .as_mut()
            .poll(&mut std::task::Context::from_waker(std::task::Waker::noop()));
        self.lock_meta().mtimes.remove(&clean);
    }

    pub fn fail_read(&self, path: &str, fail: bool) {
        let clean = path.replace('\\', "/");
        let mut meta = self.lock_meta();
        if fail {
            meta.fail_reads.insert(clean);
        } else {
            meta.fail_reads.remove(&clean);
        }
    }

    pub fn clear_reads(&self) {
        self.lock_meta().reads.clear();
    }

    pub fn reads(&self) -> Vec<(String, u64, Option<u64>)> {
        self.lock_meta().reads.clone()
    }

    pub fn mutations(&self) -> Vec<String> {
        self.lock_meta().mutations.clone()
    }

    pub fn snapshot_files(&self) -> Vec<(String, u64, u64)> {
        let mtimes = self.lock_meta().mtimes.clone();
        mtimes
            .into_iter()
            .filter_map(|(path, mtime)| {
                let bytes = self.inner.file(&path)?;
                Some((path, bytes.len() as u64, mtime))
            })
            .collect()
    }

    pub fn raw_file(&self, path: &str) -> Option<Vec<u8>> {
        self.inner.file(&path.replace('\\', "/"))
    }

    fn lock_meta(&self) -> std::sync::MutexGuard<'_, FsMeta> {
        self.meta.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Fs for TestFs {
    fn read(&self, caller: Caller, request: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
        let clean = request.path.replace('\\', "/");
        {
            let mut meta = self.lock_meta();
            meta.reads.push((clean.clone(), request.offset, request.length));
            if meta.fail_reads.contains(&clean) {
                return Box::pin(async move {
                    Err(Failure::new("io", format!("cannot read {clean}")))
                });
            }
        }
        self.inner.read(caller, request)
    }

    fn write(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock_meta()
            .mutations
            .push(format!("write:{}", request.path));
        self.inner.write(caller, request)
    }

    fn edit(&self, caller: Caller, request: FsEdit) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock_meta()
            .mutations
            .push(format!("edit:{}", request.path));
        self.inner.edit(caller, request)
    }

    fn undo(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<bool, Failure>> {
        self.lock_meta()
            .mutations
            .push(format!("undo:{}", request.path));
        self.inner.undo(caller, request)
    }

    fn append(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock_meta()
            .mutations
            .push(format!("append:{}", request.path));
        self.inner.append(caller, request)
    }

    fn list(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<Listing, Failure>> {
        self.inner.list(caller, request)
    }

    fn stat(&self, caller: Caller, request: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> {
        self.inner.stat(caller, request)
    }

    fn create_dir(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock_meta()
            .mutations
            .push(format!("mkdir:{}", request.path));
        self.inner.create_dir(caller, request)
    }

    fn rename(&self, caller: Caller, request: Rename) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock_meta()
            .mutations
            .push(format!("rename:{}->{}", request.from, request.to));
        self.inner.rename(caller, request)
    }

    fn remove(&self, caller: Caller, request: Remove) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock_meta()
            .mutations
            .push(format!("remove:{}", request.path));
        self.inner.remove(caller, request)
    }

    fn trash(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock_meta()
            .mutations
            .push(format!("trash:{}", request.path));
        self.inner.trash(caller, request)
    }

    fn known_dirs(&self, caller: Caller, request: ()) -> BoxFuture<'_, Result<KnownDirs, Failure>> {
        self.inner.known_dirs(caller, request)
    }
}

pub struct TestScan {
    fs: Arc<TestFs>,
    fail_tree: Mutex<Option<Failure>>,
    tree_calls: AtomicUsize,
}

impl TestScan {
    pub fn new(fs: Arc<TestFs>) -> Self {
        Self {
            fs,
            fail_tree: Mutex::new(None),
            tree_calls: AtomicUsize::new(0),
        }
    }

    pub fn set_fail(&self, failure: Option<Failure>) {
        *self.fail_tree.lock().unwrap_or_else(PoisonError::into_inner) = failure;
    }

    pub fn tree_calls(&self) -> usize {
        self.tree_calls.load(Ordering::SeqCst)
    }

    pub fn reset_calls(&self) {
        self.tree_calls.store(0, Ordering::SeqCst);
    }
}

fn matches_pattern(pattern: &str, rel_path: &str) -> bool {
    let file_name = rel_path.rsplit('/').next().unwrap_or(rel_path);
    if let Some(suffix) = pattern.strip_prefix('*') {
        file_name.ends_with(suffix)
    } else {
        file_name == pattern || rel_path == pattern
    }
}

impl Scan for TestScan {
    fn tree(
        &self,
        _caller: Caller,
        request: Tree,
        out: Out<TreePage>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        self.tree_calls.fetch_add(1, Ordering::SeqCst);
        let forced = self
            .fail_tree
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(err) = forced {
            return Box::pin(async move { Err(err) });
        }
        let root = request.path.replace('\\', "/").trim_end_matches('/').to_owned();
        let prefix = format!("{root}/");
        let snapshot = self.fs.snapshot_files();
        let mut entries = Vec::new();
        let mut any_under_root = false;
        for (full_path, size, mtime) in snapshot {
            let Some(rel) = full_path.strip_prefix(&prefix) else {
                continue;
            };
            any_under_root = true;
            let depth = rel.split('/').count() as u32;
            if request.max_depth > 0 && depth > request.max_depth {
                continue;
            }
            if mtime < request.modified_since_ms {
                continue;
            }
            if !request.include.is_empty()
                && !request.include.iter().any(|pat| matches_pattern(pat, rel))
            {
                continue;
            }
            entries.push(Branch {
                path: rel.to_owned(),
                dir: false,
                link: false,
                size,
                modified_ms: mtime,
            });
        }
        Box::pin(async move {
            if !any_under_root {
                return Err(Failure::new(Failure::NOT_FOUND, "missing directory"));
            }
            out.send(&TreePage {
                entries,
                unreadable: Vec::new(),
                truncated: false,
            })
        })
    }

    fn lines(
        &self,
        _caller: Caller,
        _request: Lines,
        out: Out<LinesPage>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { out.send(&LinesPage::default()) })
    }
}

#[derive(Default)]
struct DbStore {
    files: BTreeMap<String, (i64, String)>,
    frozen: BTreeMap<String, String>,
    meta: BTreeMap<String, String>,
    set_aside: Option<String>,
    fail_open: Option<Failure>,
}

#[derive(Default)]
pub struct TestDb {
    store: Mutex<DbStore>,
    fail_writes: AtomicBool,
    write_tx_count: AtomicUsize,
}

impl TestDb {
    pub fn set_damaged_aside(&self, path: Option<&str>) {
        self.lock().set_aside = path.map(str::to_owned);
    }

    pub fn set_fail_open(&self, failure: Option<Failure>) {
        self.lock().fail_open = failure;
    }

    pub fn set_fail_writes(&self, fail: bool) {
        self.fail_writes.store(fail, Ordering::SeqCst);
    }

    pub fn write_tx_count(&self) -> usize {
        self.write_tx_count.load(Ordering::SeqCst)
    }

    pub fn meta_value(&self, key: &str) -> Option<String> {
        self.lock().meta.get(key).cloned()
    }

    pub fn frozen_count(&self) -> usize {
        self.lock().frozen.len()
    }

    pub fn file_count(&self) -> usize {
        self.lock().files.len()
    }

    fn apply_statement(store: &mut DbStore, stmt: &Statement) {
        let text = |idx: usize| match stmt.params.get(idx) {
            Some(DbValue::Text(val)) => val.clone(),
            _ => String::new(),
        };
        let integer = |idx: usize| match stmt.params.get(idx) {
            Some(DbValue::Integer(val)) => *val,
            _ => 0,
        };
        if stmt.sql.starts_with("INSERT INTO files") {
            store.files.insert(text(0), (integer(1), text(2)));
        } else if stmt.sql.starts_with("DELETE FROM files") {
            store.files.remove(&text(0));
        } else if stmt.sql.starts_with("INSERT INTO frozen") {
            store.frozen.insert(text(0), text(1));
        } else if stmt.sql.starts_with("DELETE FROM frozen") {
            store.frozen.remove(&text(0));
        } else if stmt.sql.starts_with("INSERT INTO meta") {
            store.meta.insert(text(0), text(1));
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, DbStore> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Db for TestDb {
    fn open(&self, _caller: Caller, _request: Open) -> BoxFuture<'_, Result<Opened, Failure>> {
        let mut store = self.lock();
        if let Some(err) = store.fail_open.clone() {
            return Box::pin(async move { Err(err) });
        }
        let set_aside = store.set_aside.take();
        Box::pin(async move { Ok(Opened { db: 1, set_aside }) })
    }

    fn execute(
        &self,
        _caller: Caller,
        request: Execute,
    ) -> BoxFuture<'_, Result<Changes, Failure>> {
        let is_mutation = !request.statement.sql.starts_with("CREATE TABLE");
        if is_mutation && self.fail_writes.load(Ordering::SeqCst) {
            return Box::pin(async move { Err(Failure::new("io", "database write failed")) });
        }
        Self::apply_statement(&mut self.lock(), &request.statement);
        Box::pin(async move {
            Ok(Changes {
                changes: 1,
                last_insert_rowid: 1,
            })
        })
    }

    fn transaction(
        &self,
        _caller: Caller,
        request: Transaction,
    ) -> BoxFuture<'_, Result<Vec<Changes>, Failure>> {
        let has_mutation = request
            .statements
            .iter()
            .any(|stmt| !stmt.sql.starts_with("CREATE TABLE"));
        if has_mutation {
            if self.fail_writes.load(Ordering::SeqCst) {
                return Box::pin(async move { Err(Failure::new("io", "database write failed")) });
            }
            self.write_tx_count.fetch_add(1, Ordering::SeqCst);
        }
        let mut store = self.lock();
        let mut out = Vec::with_capacity(request.statements.len());
        for stmt in &request.statements {
            Self::apply_statement(&mut store, stmt);
            out.push(Changes {
                changes: 1,
                last_insert_rowid: 1,
            });
        }
        Box::pin(async move { Ok(out) })
    }

    fn close(&self, _caller: Caller, _request: Close) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { Ok(()) })
    }

    fn query(
        &self,
        _caller: Caller,
        request: Query,
        out: Out<Page>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        let store = self.lock();
        let rows: Vec<Vec<DbValue>> = if request.statement.sql.contains("FROM files") {
            store
                .files
                .iter()
                .map(|(path, (mtime, data))| {
                    vec![
                        DbValue::Text(path.clone()),
                        DbValue::Integer(*mtime),
                        DbValue::Text(data.clone()),
                    ]
                })
                .collect()
        } else if request.statement.sql.contains("FROM frozen") {
            store
                .frozen
                .iter()
                .map(|(day, data)| vec![DbValue::Text(day.clone()), DbValue::Text(data.clone())])
                .collect()
        } else if request.statement.sql.contains("FROM meta") {
            store
                .meta
                .iter()
                .map(|(k, v)| vec![DbValue::Text(k.clone()), DbValue::Text(v.clone())])
                .collect()
        } else {
            Vec::new()
        };
        drop(store);
        Box::pin(async move {
            out.send(&Page {
                columns: Vec::new(),
                rows,
            })
        })
    }
}

pub struct World {
    pub fs: Arc<TestFs>,
    pub scan: Arc<TestScan>,
    pub db: Arc<TestDb>,
    pub net: Arc<FakeNet>,
    pub timer: Arc<FakeTimer>,
    pub legacy: Arc<FakeLegacy>,
    pub process: Arc<FakeProcess>,
    pub locale: String,
    pub system: String,
    pub utc_offset_min: i32,
    pub settings: BTreeMap<String, Value>,
    pub saved_state: Option<Value>,
    pub kept_memory: Option<Value>,
}

impl World {
    pub fn new() -> Self {
        let fs = Arc::new(TestFs::new(HOME_DIR));
        let scan = Arc::new(TestScan::new(Arc::clone(&fs)));
        let process = Arc::new(FakeProcess::default());
        process.set_login_env(BTreeMap::from([("USERPROFILE".to_owned(), HOME_DIR.to_owned())]));
        Self {
            fs,
            scan,
            db: Arc::new(TestDb::default()),
            net: Arc::new(FakeNet::default()),
            timer: Arc::new(FakeTimer::default()),
            legacy: Arc::new(FakeLegacy::default()),
            process,
            locale: "zh-CN".to_owned(),
            system: "windows".to_owned(),
            utc_offset_min: 480,
            settings: BTreeMap::new(),
            saved_state: None,
            kept_memory: None,
        }
    }

    pub fn put_file(&self, path: &str, content: impl Into<Vec<u8>>, mtime_ms: u64) {
        self.fs.put_timed(path, content, mtime_ms);
    }

    pub fn queue_prices_json(&self, body: &str) {
        self.net.answer(vec![
            Chunk::Head {
                status: 200,
                url: agent_cost::prices::SOURCE.to_owned(),
                headers: Vec::new(),
                not_modified: false,
                validators: Validators::default(),
            },
            Chunk::Text {
                text: body.to_owned(),
            },
            Chunk::End {
                bytes: body.len() as u64,
            },
        ]);
    }

    pub fn start(&self, at_ms: u64) -> Fake<AgentCost> {
        let mut fake = Fake::<AgentCost>::new()
            .manifest(CARGO_TOML)
            .locale(&self.locale)
            .system(&self.system)
            .utc_offset(self.utc_offset_min)
            .at(at_ms)
            .serve::<DbV1>(self.db.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<ScanV1>(self.scan.clone())
            .serve::<NetV1>(self.net.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<ProcessV1>(self.process.clone());
        if let Some(state) = &self.saved_state {
            fake = fake.state(state.clone());
        }
        if let Some(memory) = &self.kept_memory {
            fake = fake.memory(memory.clone());
        }
        for (k, v) in &self.settings {
            fake = fake.setting(k, v.clone());
        }
        fake.start()
    }
}

pub fn claude_line(
    ts: &str,
    model: &str,
    cwd: &str,
    tokens: [u64; 4],
    req_id: &str,
) -> String {
    let [input, output, cache_write, cache_read] = tokens;
    json!({
        "timestamp": ts,
        "cwd": cwd,
        "requestId": req_id,
        "message": {
            "id": format!("msg_{req_id}"),
            "model": model,
            "usage": {
                "input_tokens": input,
                "output_tokens": output,
                "cache_creation_input_tokens": cache_write,
                "cache_read_input_tokens": cache_read
            }
        }
    })
    .to_string()
}

pub fn codex_turn(ts: &str, model: &str, cwd: &str) -> String {
    json!({
        "timestamp": ts,
        "type": "turn_context",
        "payload": {
            "model": model,
            "cwd": cwd
        }
    })
    .to_string()
}

pub fn codex_last_line(
    ts: &str,
    input: u64,
    cached: u64,
    written: u64,
    output: u64,
) -> String {
    json!({
        "timestamp": ts,
        "type": "event_msg",
        "payload": {
            "type": "token_count",
            "info": {
                "last_token_usage": {
                    "input_tokens": input,
                    "cached_input_tokens": cached,
                    "cache_write_input_tokens": written,
                    "output_tokens": output
                }
            }
        }
    })
    .to_string()
}

pub fn codex_total_line(
    ts: &str,
    input: u64,
    cached: u64,
    written: u64,
    output: u64,
) -> String {
    json!({
        "timestamp": ts,
        "type": "event_msg",
        "payload": {
            "type": "token_count",
            "info": {
                "total_token_usage": {
                    "input_tokens": input,
                    "cached_input_tokens": cached,
                    "cache_write_input_tokens": written,
                    "output_tokens": output
                }
            }
        }
    })
    .to_string()
}

fn find_tabs(node: &Node) -> Option<&fuyu_plugin::view::Tabs> {
    match node {
        Node::Tabs(tabs) => Some(tabs),
        Node::Stack(stack) => stack.children.iter().find_map(find_tabs),
        _ => None,
    }
}

fn find_select<'a>(node: &'a Node, name: &str) -> Option<&'a fuyu_plugin::view::Select> {
    match node {
        Node::Select(sel) if sel.name == name => Some(sel),
        Node::Stack(stack) => stack.children.iter().find_map(|child| find_select(child, name)),
        _ => None,
    }
}

pub fn switch_tab(fake: &mut Fake<AgentCost>, surface: &Surface, tab_id: &str) {
    let tree = fake.render(surface);
    let tabs = find_tabs(&tree).expect("tabs present on page");
    assert!(
        tabs.items.iter().any(|item| item.id == tab_id),
        "missing tab {tab_id}"
    );
    let action = tabs.on.clone();
    fake.act(
        surface,
        UserAct {
            action,
            list: None,
            row: None,
            value: Some(Value::from(tab_id)),
        },
    );
}

pub fn choose_select(fake: &mut Fake<AgentCost>, surface: &Surface, name: &str, option_id: &str) {
    let tree = fake.render(surface);
    let sel = find_select(&tree, name).unwrap_or_else(|| panic!("missing select {name}"));
    assert!(
        sel.options.iter().any(|opt| opt.id == option_id),
        "select {name} missing option {option_id}"
    );
    let action = sel.on.clone();
    fake.act(
        surface,
        UserAct {
            action,
            list: None,
            row: None,
            value: Some(Value::from(option_id)),
        },
    );
}
