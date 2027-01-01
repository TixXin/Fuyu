use std::{fs, sync::Mutex, time::Instant};

use app_kernel::{Hears, Launch, Launching, Options, Patience, Runner, Running, Status, Why};
use futures::FutureExt;
use fuyu_api::{Inbound, Outbound, PluginRuntime, Ready, raw, read_batch};
use gpui::WindowHandle;
use tokio::runtime::{Builder, Runtime};

use super::*;

include!("shared/consumers.rs");

const ID: &str = "@demo/screens";
const KEY: &str = "@demo/screens options layout";
const LAYOUT: &str = "@demo/screens layout";
const CURRENT: &str = "@demo/screens current layout";
const FIELDS: &str = r#"
id = "@demo/screens"
version = "1.0.0"
license = "MIT"
icon = "screen"
title = { zh = "屏幕", en = "Screen" }
summary = { zh = "布局", en = "Layout" }
settings = [
  { key = "screen", kind = "text", default = "left", title = { zh = "屏幕", en = "Screen" } },
  { key = "layout", kind = "select", default = "single", options_from = "layouts", depends_on = ["screen"], title = { zh = "布局", en = "Layout" } },
  { key = "note", kind = "text", default = "", title = { zh = "备注", en = "Note" } }
]
"#;

#[derive(Default)]
struct Log {
    block_launch: bool,
    calls: Vec<(u64, SettingsQuery, Arc<dyn Hears>)>,
    cancelled: Vec<u64>,
    changes: Vec<serde_json::Value>,
}

struct Host(Arc<Mutex<Log>>);
struct Instance(Arc<Mutex<Log>>, Arc<dyn Hears>);

impl Runner for Host {
    fn available(&self, runtime: PluginRuntime) -> bool {
        app_kernel::supports_runtime(runtime)
    }

    fn launch(&self, _: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        if std::mem::take(&mut lock(&self.0).block_launch) {
            return Box::pin(std::future::pending());
        }
        let instance = Instance(self.0.clone(), hears);
        Box::pin(async move { Ok(Arc::new(instance) as Arc<dyn Running>) })
    }
}

impl Running for Instance {
    fn stop(&self) {}

    fn turn(&self, _: u32, batch: Vec<u8>) {
        let mut replies = Vec::new();
        for message in read_batch(&batch) {
            match message.unwrap() {
                Inbound::Start(start) => replies.push(Outbound::Done { id: start.id, body: raw(&Ready::default()).unwrap() }),
                Inbound::Stop { id } => replies.push(Outbound::Done { id, body: raw(&()).unwrap() }),
                Inbound::Call { id, service, method, body, .. } => {
                    assert_eq!(service, Inbound::SETTINGS_SERVICE);
                    assert_eq!(method, Inbound::SETTINGS_OPTIONS);
                    let query = serde_json::from_str(body.get()).unwrap();
                    lock(&self.0).calls.push((id, query, self.1.clone()));
                }
                Inbound::Cancel { id } => lock(&self.0).cancelled.push(id),
                Inbound::Settings { values } => lock(&self.0).changes.push(values["screen"].clone()),
                _ => {}
            }
        }
        self.1.answer(serde_json::to_vec(&replies).unwrap(), true);
    }
}

struct World {
    runtime: Runtime,
    kernel: Arc<Kernel>,
    log: Arc<Mutex<Log>>,
    store: Arc<Told>,
    home: tempfile::TempDir,
}

impl World {
    fn new(cx: &mut TestAppContext, kind: &str) -> Self {
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let runtime = Builder::new_current_thread().enable_time().build().unwrap();
        let home = tempfile::tempdir().unwrap();
        let log = Arc::new(Mutex::new(Log::default()));
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("engine"), runner: Arc::new(Host(log.clone())),
            tells: Arc::new(|_| {}), locale: "zh-CN".into(), utc_offset_min: Box::new(|| 0),
            runtime: runtime.handle().clone(), fallback: Default::default(),
            limits: app_kernel::Limits { update_wait: Duration::ZERO, ..Default::default() },
        }));
        let world = Self { runtime, kernel, log, store: Arc::new(Told::default()), home };
        let folder = world.home.path().join("sample");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("plugin.toml"), format!("runtime = \"{kind}\"\n{FIELDS}")).unwrap();
        fs::write(folder.join(if kind == "node" { "plugin.mjs" } else { "plugin.wasm" }), "example").unwrap();
        world.install(cx);
        world
    }

    fn install(&self, cx: &mut TestAppContext) {
        self.runtime.block_on(self.kernel.install(self.home.path().join("sample"), false, Patience::User)).unwrap();
        self.until(cx, |_| matches!(self.kernel.status(ID), Some(Status::Running)));
    }

    fn until(&self, cx: &mut TestAppContext, mut ready: impl FnMut(&mut TestAppContext) -> bool) {
        let start = Instant::now();
        loop {
            cx.run_until_parked();
            self.runtime.block_on(tokio::task::yield_now());
            cx.run_until_parked();
            if ready(cx) { return; }
            assert!(start.elapsed() < Duration::from_secs(5), "没有等到预期的选项状态");
        }
    }

    fn page(&self, cx: &mut TestAppContext) -> WindowHandle<Page> {
        let manifest = self.kernel.plugins().pop().unwrap().manifest.unwrap();
        let mut entry = Entry::from_manifest(&manifest, self.kernel.settings(ID), true);
        entry.values.drafts.insert("note".into(), json!("uncommitted"));
        let (store, kernel) = (self.store.clone(), self.kernel.clone());
        let (_, visual) = cx.add_window_view(move |window, cx| {
            let page = Page::new(store, vec![entry], window, cx);
            page.load.connect_kernel(kernel, cx);
            page
        });
        visual.run_until_parked();
        visual.update(|window, _| window.window_handle().downcast::<Page>().unwrap())
    }

    fn calls(&self, cx: &mut TestAppContext, expected: &[&str]) {
        self.until(cx, |_| lock(&self.log).calls.len() >= expected.len());
        let log = lock(&self.log);
        assert_eq!(log.calls.len(), expected.len());
        for ((_, query, _), screen) in log.calls.iter().zip(expected) {
            assert_eq!(query.key, "layout");
            assert_eq!(query.options_from, "layouts");
            assert_eq!(query.values.len(), 1);
            assert_eq!(query.values["screen"], *screen);
        }
    }

    fn send(&self, index: usize, items: &[&str]) {
        let (id, _, hears) = lock(&self.log).calls[index].clone();
        let reply = Outbound::Done { id, body: raw(&choices("layout", items)).unwrap() };
        let (done, received) = oneshot::channel();
        hears.answer_with_receipt(serde_json::to_vec(&[reply]).unwrap(), false, Box::new(move || {
            let _ = done.send(());
        }));
        self.runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(5), received).await.unwrap().unwrap();
        });
    }

    fn reply(&self, index: usize, items: &[&str], cx: &mut TestAppContext) {
        self.send(index, items);
        cx.run_until_parked();
    }

    fn write(&self, page: WindowHandle<Page>, screen: &str, cx: &mut TestAppContext) {
        page.update(cx, |page, _, _| page.load.writing()).unwrap();
        self.kernel.set(ID, "screen", Some(json!(screen))).unwrap();
        page.update(cx, |page, window, cx| {
            page.entries[0].values.insert("screen".into(), json!(screen));
            page.rebuild(window, cx);
            page.load.written(true, cx);
        }).unwrap();
        cx.run_until_parked();
    }

    fn finish(self, expected: &[serde_json::Value]) {
        self.runtime.block_on(self.kernel.close());
        assert_eq!(lock(&self.log).changes, expected);
        assert!(self.store.take().is_empty());
    }
}

fn retry(page: WindowHandle<Page>, cx: &mut TestAppContext) {
    page.update(cx, |page, _, cx| page.form.update(cx, |form, cx| form.retry(KEY, cx))).unwrap();
    cx.run_until_parked();
}

fn close(page: WindowHandle<Page>, cx: &mut TestAppContext) {
    page.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
}

fn show_saved(page: WindowHandle<Page>, screen: &str, cx: &mut TestAppContext) {
    page.update(cx, |page, window, cx| {
        page.entries[0].values.insert("screen".into(), json!(screen));
        page.rebuild(window, cx);
    }).unwrap();
    cx.run_until_parked();
}

fn visible(page: WindowHandle<Page>, cx: &mut TestAppContext, expected: Option<&[&str]>) {
    page.update(cx, |page, _, cx| {
        let entry = &page.entries[0];
        let form = page.form.read(cx);
        let request = page.load.state.jobs.borrow()[KEY].request;
        assert!(!form.current(KEY, request));
        assert_eq!(entry.values["layout"], "single");
        assert_eq!(form.value(LAYOUT), Some(Value::Text("single".into())));
        assert_eq!(entry.values.drafts["note"], "uncommitted");
        let success = expected.is_some();
        let items = expected.unwrap_or_default();
        assert_eq!(entry.values.results["layout"], success);
        assert_eq!(entry.ready(&entry.settings[1]), success);
        assert_eq!(entry.settings[1].options, choices("layout", items).items);
        let fields = &page.shown.sections[0].fields;
        let refresh = field(fields, KEY);
        let layout = field(fields, LAYOUT);
        assert_select(layout, "single", items);
        assert_status(fields, CURRENT, "single", if success { Tone::Warn } else { Tone::Dim });
        assert!(refresh.blocked.is_empty());
        assert_eq!(refresh.help.is_empty(), success);
        assert_eq!(layout.default, Some(Value::Text("single".into())));
        assert_eq!(layout.blocked.is_empty(), !items.is_empty());
        assert_eq!(entry.editable(&entry.settings[1]), !items.is_empty());
        if success && items.is_empty() {
            assert_eq!(layout.blocked, "No choices available");
        }
    }).unwrap();
}

#[gpui::test]
fn an_old_window_cannot_join_or_supersede_the_replacement_windows_query(cx: &mut TestAppContext) {
    let world = World::new(cx, "rust");
    let a = world.page(cx);
    world.calls(cx, &["left"]);
    world.reply(0, &["original"], cx);
    let (source, delayed, owner) = a.update(cx, |page, _, _| {
        let source = page.load.state.ready().unwrap();
        let entry = &page.entries[0];
        let query = Query::new(entry, "layout", &source).unwrap();
        let mut unowned = entry.clone();
        unowned.values.read_owner = Default::default();
        assert!(Query::new(&unowned, "layout", &source).is_none());
        (source, query, page.load.window_id())
    }).unwrap();

    world.install(cx);
    let b = world.page(cx);
    world.calls(cx, &["left", "left"]);
    let wait = cx.update(|cx| delayed.start(&source, owner, cx));
    cx.run_until_parked();
    let answer = wait.answer().now_or_never().unwrap();
    assert!(answer.as_ref().unwrap_err().is(Failure::PEER_GONE));
    a.update(cx, |page, _, _| {
        let entry = &mut page.entries[0];
        assert!(Query::new(entry, "layout", &source).is_none());
        assert!(!delayed.receive(entry, &source, answer));
    }).unwrap();
    visible(a, cx, Some(&["original"]));
    drop(wait);
    close(a, cx);
    world.reply(1, &["replacement"], cx);
    world.calls(cx, &["left", "left"]);
    visible(b, cx, Some(&["replacement"]));
    assert!(lock(&world.log).cancelled.is_empty());
    world.finish(&[]);
}

#[gpui::test]
fn unpolled_requests_and_unread_answers_expire_even_after_rolling_back(cx: &mut TestAppContext) {
    let world = World::new(cx, "node");
    let kernel = &world.kernel;
    let original = kernel.plugins().pop().unwrap().manifest.unwrap();
    let entry = Entry::from_manifest(&original, kernel.settings(ID), true);
    let query = entry.query("layout").unwrap();
    let delayed = kernel.settings_options_for(original.clone(), query.clone());
    let named = kernel.settings_options(ID, query.clone());
    let mut queued = kernel.settings_options_for(original.clone(), query.clone());
    assert!(queued.as_mut().now_or_never().is_none());
    world.calls(cx, &["left"]);
    world.send(0, &["original"]);

    world.install(cx);
    assert!(world.runtime.block_on(queued).unwrap_err().is(Failure::PEER_GONE));
    assert!(world.runtime.block_on(delayed).unwrap_err().is(Failure::PEER_GONE));
    let snapshot = kernel.snapshots(ID).pop().unwrap();
    world.runtime.block_on(kernel.go_back_to(ID, &snapshot.name)).unwrap();
    world.until(cx, |_| matches!(kernel.status(ID), Some(Status::Running)));
    let current = world.page(cx);
    world.calls(cx, &["left", "left"]);
    assert!(world.runtime.block_on(named).unwrap_err().is(Failure::PEER_GONE));
    assert!(world.runtime.block_on(kernel.settings_options_for(original, query)).unwrap_err().is(Failure::PEER_GONE));
    world.reply(1, &["restored"], cx);
    visible(current, cx, Some(&["restored"]));
    world.calls(cx, &["left", "left"]);
    assert!(lock(&world.log).cancelled.is_empty());
    world.finish(&[]);
}

#[gpui::test]
fn a_query_queued_during_startup_never_reaches_the_next_installation(cx: &mut TestAppContext) {
    let world = World::new(cx, "rust");
    let kernel = &world.kernel;
    world.runtime.block_on(kernel.turn_off(ID, Why::User)).unwrap();
    lock(&world.log).block_launch = true;
    world.runtime.block_on(kernel.turn_on(ID)).unwrap();
    world.until(cx, |_| matches!(kernel.status(ID), Some(Status::Starting)) && !lock(&world.log).block_launch);
    let manifest = kernel.plugins().pop().unwrap().manifest.unwrap();
    let entry = Entry::from_manifest(&manifest, kernel.settings(ID), true);
    let mut load = kernel.load_settings_options(manifest.clone(), entry.query("layout").unwrap());
    let mut queued = kernel.settings_options_for(manifest, entry.query("layout").unwrap());
    assert!(load.as_mut().now_or_never().is_none());
    assert!(queued.as_mut().now_or_never().is_none());
    world.install(cx);
    assert!(world.runtime.block_on(load).unwrap_err().is(Failure::PEER_GONE));
    assert!(world.runtime.block_on(queued).unwrap_err().is(Failure::PEER_GONE));
    assert!(lock(&world.log).calls.is_empty());
    let current = world.page(cx);
    world.calls(cx, &["left"]);
    world.reply(0, &["new"], cx);
    visible(current, cx, Some(&["new"]));
    world.finish(&[]);
}

#[gpui::test]
fn disabling_and_enabling_the_same_installation_keeps_its_unstarted_query(cx: &mut TestAppContext) {
    let world = World::new(cx, "rust");
    let kernel = &world.kernel;
    let manifest = kernel.plugins().pop().unwrap().manifest.unwrap();
    let entry = Entry::from_manifest(&manifest, kernel.settings(ID), true);
    let query = entry.query("layout").unwrap();
    let delayed = kernel.settings_options_for(manifest.clone(), query.clone());
    world.runtime.block_on(kernel.turn_off(ID, Why::User)).unwrap();
    let blocked = kernel.load_settings_options(manifest, query);
    assert!(world.runtime.block_on(blocked).unwrap_err().is(Failure::NOT_READY));
    assert!(lock(&world.log).calls.is_empty());
    world.runtime.block_on(kernel.turn_on(ID)).unwrap();
    world.until(cx, |_| matches!(kernel.status(ID), Some(Status::Running)));
    let answer = world.runtime.spawn(delayed);
    world.calls(cx, &["left"]);
    world.reply(0, &["awake"], cx);
    assert_eq!(world.runtime.block_on(answer).unwrap().unwrap(), choices("layout", &["awake"]));
    assert_eq!(kernel.settings(ID).unwrap()["layout"], "single");
    world.finish(&[]);
}

#[gpui::test]
fn rejoining_shares_the_answer_and_only_the_last_close_cancels(cx: &mut TestAppContext) {
    let world = World::new(cx, "rust");
    let a = world.page(cx);
    let b = world.page(cx);
    world.calls(cx, &["left"]);
    retry(a, cx);
    for target in [Target::Overview, Target::Plugin(ID.into())] {
        a.update(cx, |page, window, cx| page.go(target, window, cx)).unwrap();
        cx.run_until_parked();
    }
    world.reply(0, &["wide"], cx);
    world.calls(cx, &["left"]);
    for page in [a, b] {
        visible(page, cx, Some(&["wide"]));
        retry(page, cx);
    }
    world.calls(cx, &["left", "left"]);
    close(a, cx);
    world.reply(1, &[], cx);
    visible(b, cx, Some(&[]));
    assert!(lock(&world.log).cancelled.is_empty());
    retry(b, cx);
    let c = world.page(cx);
    world.calls(cx, &["left", "left", "left"]);
    close(b, cx);
    close(c, cx);
    world.until(cx, |_| !lock(&world.log).cancelled.is_empty());
    {
        let log = lock(&world.log);
        assert_eq!(log.cancelled, [log.calls[2].0]);
    }
    world.finish(&[]);
}

#[gpui::test]
fn external_change_fails_both_waiters_and_a_stale_retry_cannot_evict_the_valid_query(cx: &mut TestAppContext) {
    let world = World::new(cx, "node");
    let a = world.page(cx);
    let b = world.page(cx);
    world.calls(cx, &["left"]);
    world.kernel.set(ID, "screen", Some(json!("right"))).unwrap();
    world.until(cx, |_| !lock(&world.log).cancelled.is_empty());
    for page in [a, b] { visible(page, cx, None); }
    show_saved(a, "right", cx);
    world.calls(cx, &["left", "right"]);
    retry(b, cx);
    world.until(cx, |cx| b.update(cx, |page, _, cx| {
        let request = page.load.state.jobs.borrow()[KEY].request;
        !page.form.read(cx).current(KEY, request)
    }).unwrap());
    visible(b, cx, None);
    show_saved(b, "right", cx);
    retry(a, cx);
    world.reply(1, &["new"], cx);
    world.reply(0, &["old"], cx);
    for page in [a, b] { visible(page, cx, Some(&["new"])); }
    world.calls(cx, &["left", "right"]);
    world.finish(&[json!("right")]);
}

#[gpui::test]
fn direct_callers_replace_each_other_without_replacing_the_shared_read(cx: &mut TestAppContext) {
    let world = World::searchable(cx, "rust");
    let a = world.page(cx);
    let b = world.page(cx);
    world.calls(cx, &["left"]);
    let query = lock(&world.log).calls[0].1.clone();
    let manifest = world.kernel.plugins().pop().unwrap().manifest.unwrap();
    let named = |word: &str| world.runtime.spawn(world.kernel.settings_options(ID, SettingsQuery {
        query: word.into(), ..query.clone()
    }));
    let first = named("red");
    world.traffic(cx, &["", "red"], &[]);
    let second = world.runtime.spawn(world.kernel.settings_options_for(manifest, query.clone()));
    world.traffic(cx, &["", "red", ""], &[1]);
    let last = named("blue");
    world.traffic(cx, &["", "red", "", "blue"], &[1, 2]);
    for old in [first, second] {
        assert!(world.runtime.block_on(old).unwrap().unwrap_err().is(Failure::CANCELLED));
    }
    world.reply(1, &["late red"], cx);
    world.reply(2, &["late direct"], cx);
    world.reply(3, &["elsewhere"], cx);
    assert_eq!(world.runtime.block_on(last).unwrap().unwrap(), choices("layout", &["elsewhere"]));
    world.reply(0, &["shared"], cx);
    for page in [a, b] { received(page, cx, 1, &["shared"]); }
    world.traffic(cx, &["", "red", "", "blue"], &[1, 2]);
    world.finish(&[]);
}

#[gpui::test]
fn shared_deadline_is_not_extended_and_a_late_reply_cannot_overwrite_a_retry(cx: &mut TestAppContext) {
    let world = World::new(cx, "node");
    let a = world.page(cx);
    world.calls(cx, &["left"]);
    cx.executor().advance_clock(Duration::from_secs(7));
    let b = world.page(cx);
    cx.executor().advance_clock(Duration::from_secs(1));
    world.until(cx, |_| !lock(&world.log).cancelled.is_empty());
    for page in [a, b] {
        visible(page, cx, None);
        retry(page, cx);
    }
    world.calls(cx, &["left", "left"]);
    world.reply(1, &["new"], cx);
    world.reply(0, &["late"], cx);
    for page in [a, b] { visible(page, cx, Some(&["new"])); }
    world.traffic(cx, &["", ""], &[0]);
    world.finish(&[]);
}

#[gpui::test]
fn a_saved_round_trip_does_not_reuse_the_first_left_request(cx: &mut TestAppContext) {
    let world = World::new(cx, "rust");
    let a = world.page(cx);
    let b = world.page(cx);
    world.calls(cx, &["left"]);
    world.write(a, "right", cx);
    world.calls(cx, &["left", "right"]);
    visible(b, cx, None);
    world.write(a, "left", cx);
    retry(b, cx);
    world.calls(cx, &["left", "right", "left"]);
    world.reply(2, &["fresh"], cx);
    world.reply(0, &["old"], cx);
    world.reply(1, &["other"], cx);
    for page in [a, b] { visible(page, cx, Some(&["fresh"])); }
    world.finish(&[json!("right"), json!("left")]);
}

#[gpui::test]
fn completed_choices_are_not_editable_when_the_same_screen_returns(cx: &mut TestAppContext) {
    let world = World::new(cx, "rust");
    let page = world.page(cx);
    world.calls(cx, &["left"]);
    world.reply(0, &["old"], cx);
    visible(page, cx, Some(&["old"]));
    world.write(page, "right", cx);
    world.calls(cx, &["left", "right"]);
    world.write(page, "left", cx);
    world.calls(cx, &["left", "right", "left"]);
    page.update(cx, |page, _, cx| {
        let entry = &page.entries[0];
        assert!(!entry.ready(&entry.settings[1]));
        assert!(!entry.values.results.contains_key("layout"));
        assert!(!entry.editable(&entry.settings[1]));
        assert_eq!(entry.values["layout"], "single");
        let fields = &page.shown.sections[0].fields;
        assert_select(field(fields, LAYOUT), "single", &[]);
        assert_status(fields, CURRENT, "single", Tone::Dim);
        assert!(!field(fields, LAYOUT).blocked.is_empty());
        assert!(field(fields, KEY).help.is_empty());
        let request = page.load.state.jobs.borrow()[KEY].request;
        assert!(page.form.read(cx).current(KEY, request));
    }).unwrap();
    world.reply(2, &["new"], cx);
    visible(page, cx, Some(&["new"]));
    world.finish(&[json!("right"), json!("left")]);
}
