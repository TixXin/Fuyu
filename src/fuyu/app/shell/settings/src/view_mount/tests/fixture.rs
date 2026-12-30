use std::{fs, path::PathBuf, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering::SeqCst}}, time::Duration};

use app_kernel::{Hears, Kernel, Launch, Launching, Limits, Options, Patience, Runner, Running, Status};
use app_kit::{Spec, Theme, install};
use fuyu_api::{BoxFuture, Inbound, Outbound, PluginRuntime, Ready, Surface, raw, read_batch};
use gpui::{Render, TestAppContext, WindowHandle};
use tokio::{runtime::{Builder, Runtime}, sync::Notify};

use super::super::*;
use crate::tests::lock;

pub(super) const ID: &str = "@demo/palette";
pub(super) const KEY: &str = "@demo/palette block swatch";
pub(super) const TARGET: &str = "@demo/target";
const ABOUT: &str = r#"
version = "1.0.0"
license = "MIT"
icon = "box"
title = { zh = "色板", en = "Palette" }
summary = { zh = "示例", en = "Example" }
"#;
const FIELDS: &str = r#"
settings = [{key="caption", kind="text", title={zh="标题", en="Caption"}, default="saved"}]
"#;
const PREVIEW: &str = r#"settings_blocks = [{id="swatch", kind="preview", view_id="sample", watch=["caption"], height=160}]"#;
const VIEW: &str = r#"settings_blocks = [{id="swatch", kind="view", view_id="sample", height=160}]"#;

fn palette(block: &str, target: Option<&str>) -> String {
    let target = target.map(|id| format!(r#", target="{id}""#)).unwrap_or_default();
    format!(r#"id = "{ID}"
points = [{{kind="settings.page/v2", id="sample"{target}, title={{zh="预览", en="Preview"}}}}]
{FIELDS}{block}"#)
}

#[derive(Default)]
struct Log {
    renders: Vec<(String, PluginRuntime)>,
    visible: Vec<(String, bool)>,
}

#[derive(Default)]
struct Fake {
    pause: AtomicBool,
    log: Arc<Mutex<Log>>,
    entered: Notify,
    resume: Notify,
}

struct Instance {
    hears: Arc<dyn Hears>,
    log: Arc<Mutex<Log>>,
    name: String,
    kind: PluginRuntime,
}

impl Runner for Fake {
    fn available(&self, _: PluginRuntime) -> bool { true }

    fn launch(&self, launch: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        Box::pin(async move {
            let name = fs::read_to_string(launch.code).unwrap();
            if name == "trial" && self.pause.swap(false, SeqCst) {
                self.entered.notify_one();
                self.resume.notified().await;
            }
            let instance = Instance { hears, log: self.log.clone(), name, kind: launch.runtime };
            Ok(Arc::new(instance) as Arc<dyn Running>)
        })
    }
}

impl Running for Instance {
    fn stop(&self) {}

    fn turn(&self, _: u32, batch: Vec<u8>) {
        let mut replies = Vec::new();
        for message in read_batch(&batch) {
            let (id, body) = match message.unwrap() {
                Inbound::Start(start) => (start.id, raw(&Ready::default())),
                Inbound::Stop { id } => (id, raw(&())),
                Inbound::Visible { surface, visible } => {
                    assert_eq!(surface, Surface::new(Point::Settings, "sample"));
                    lock(&self.log).visible.push((self.name.clone(), visible));
                    continue;
                }
                Inbound::Render { id, surface, frame } => {
                    assert_eq!(surface, Surface::new(Point::Settings, "sample"));
                    assert!(frame.width > 0 && frame.height > 0);
                    lock(&self.log).renders.push((self.name.clone(), self.kind));
                    (id, raw(&Node::from(view::text(self.name.clone()))))
                }
                _ => continue,
            };
            replies.push(Outbound::Done { id, body: body.unwrap() });
        }
        self.hears.answer(serde_json::to_vec(&replies).unwrap(), true);
    }
}

pub(super) struct World {
    home: tempfile::TempDir,
    pub runtime: Runtime,
    pub kernel: Arc<Kernel>,
    pub host: ViewHost,
    fake: Arc<Fake>,
    pub mounted: Rc<RefCell<Vec<(WindowId, Json)>>>,
}

impl World {
    pub fn new(cx: &mut TestAppContext, kind: PluginRuntime) -> Self {
        let runtime = Builder::new_current_thread().enable_time().build().unwrap();
        let home = tempfile::tempdir().unwrap();
        let fake = Arc::new(Fake::default());
        let kernel = Arc::new(Kernel::new(Options {
            home: home.path().join("engine"), runner: fake.clone(), runtime: runtime.handle().clone(),
            tells: Arc::new(|_| {}), locale: "zh-CN".into(), utc_offset_min: Box::new(|| 0),
            fallback: Default::default(), limits: Limits { unopened: Duration::ZERO, ..Limits::default() },
        }));
        let mounted = Rc::new(RefCell::new(Vec::new()));
        let log = mounted.clone();
        let host = ViewHost::new(kernel.clone(), move |slot, _, draft, window, _| {
            assert_eq!(slot.window.window_id(), window.window_handle().window_id());
            let caption = draft.map_or(Json::Null, |draft| {
                assert_eq!(draft.len(), 1);
                draft.get("caption").or_else(|| draft.get("hosts")).expect("drafted field").clone()
            });
            log.borrow_mut().push((slot.window.window_id(), caption));
            Some(Rc::new(|_, _| div().into_any_element()))
        });
        let source = host.clone();
        cx.update(|cx| {
            install(Theme::new(&Spec::default()), cx);
            ViewHost::provide(cx, move |_| Some(source.clone()));
        });
        let world = Self { home, runtime, kernel, host, fake, mounted };
        world.install("first", kind);
        world.wait(|| world.kernel.status(ID) == Some(Status::Idle));
        world
    }

    fn package(&self, name: &str, kind: PluginRuntime, declaration: &str) -> PathBuf {
        let folder = self.home.path().join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("plugin.toml"), format!("runtime = \"{}\"\n{ABOUT}{declaration}", kind.as_str())).unwrap();
        fs::write(folder.join(if kind == PluginRuntime::Node { "plugin.mjs" } else { "plugin.wasm" }), name).unwrap();
        folder
    }

    pub fn install(&self, name: &str, kind: PluginRuntime) {
        let block = if name == "view" { VIEW } else { PREVIEW };
        self.put(name, kind, &palette(block, None));
    }

    pub fn install_target(&self, name: &str) {
        self.put(name, PluginRuntime::Rust, &format!(r#"id = "{TARGET}""#));
    }

    pub fn install_provider(&self, name: &str) {
        self.put(name, PluginRuntime::Node, &palette(PREVIEW, Some(TARGET)));
    }

    pub fn put(&self, name: &str, kind: PluginRuntime, declaration: &str) {
        let folder = self.package(name, kind, declaration);
        let id = self.runtime.block_on(self.kernel.install(folder, false, Patience::User)).unwrap();
        self.wait(|| matches!(self.kernel.status(&id), Some(Status::Idle | Status::Running)));
    }

    pub fn during_update(&self, check: impl FnOnce()) {
        self.fake.pause.store(true, SeqCst);
        let folder = self.package("trial", PluginRuntime::Node, &palette(PREVIEW, None));
        let kernel = self.kernel.clone();
        let update = self.runtime.spawn(async move { kernel.install(folder, false, Patience::User).await });
        self.runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(5), self.fake.entered.notified()).await.unwrap();
        });
        check();
        self.fake.resume.notify_one();
        self.runtime.block_on(update).unwrap().unwrap();
    }

    pub fn wait(&self, ready: impl Fn() -> bool) {
        self.runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(5), async {
                while !ready() { tokio::task::yield_now().await; }
            }).await.unwrap();
        });
    }

    pub fn counts(&self, names: &[(&str, PluginRuntime)], mounts: usize) {
        let log = lock(&self.fake.log);
        let seen: Vec<_> = log.renders.iter().map(|(name, kind)| (name.as_str(), *kind)).collect();
        assert_eq!(seen.as_slice(), names);
        assert_eq!(self.mounted.borrow().len(), mounts);
    }

    pub fn visible(&self, wanted: &[bool]) {
        let expected: Vec<_> = wanted.iter().map(|&shown| ("first", shown)).collect();
        self.notifications(&expected);
    }

    pub fn notifications(&self, wanted: &[(&str, bool)]) {
        self.wait(|| lock(&self.fake.log).visible.len() >= wanted.len());
        let log = lock(&self.fake.log);
        let seen: Vec<_> = log.visible.iter().map(|(name, shown)| (name.as_str(), *shown)).collect();
        assert_eq!(seen.as_slice(), wanted);
    }

    pub fn entry(&self) -> Entry {
        let manifest = self.kernel.plugins().pop().unwrap().manifest.unwrap();
        Entry::from_manifest(&manifest, self.kernel.settings(ID), true)
    }

    pub fn fresh(&self) -> crate::FreshFacts {
        let prefs = app_kernel::Preferences::open(self.home.path().join("settings.json")).0;
        let desk = crate::Desk::new(prefs);
        desk.ready(self.kernel.clone());
        let fresh = crate::Source::fresh_facts(&desk);
        assert!(fresh.snapshots[ID].is_ok());
        fresh
    }

    pub fn open(&self, cx: &mut TestAppContext, automatic: bool) -> WindowHandle<Page> {
        Page::open(self.entry(), cx, automatic)
    }

    pub fn reload(&self, page: WindowHandle<Page>, cx: &mut TestAppContext) {
        let entry = self.entry();
        page.update(cx, |page, window, cx| {
            page.entries = vec![entry];
            page.typed.clear();
            page.show(Lang::En, window, cx);
        }).unwrap();
        cx.run_until_parked();
    }

    pub fn mounted(&self, cx: &mut TestAppContext, expected: usize) {
        let start = Instant::now();
        while self.mounted.borrow().len() < expected {
            self.runtime.block_on(tokio::task::yield_now());
            cx.run_until_parked();
            assert!(start.elapsed() < Duration::from_secs(5), "设置块没有装入");
        }
        assert_eq!(self.mounted.borrow().len(), expected);
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.runtime.block_on(self.kernel.close());
    }
}

pub(super) struct Page {
    pub form: Entity<Form>,
    pub views: ViewMount,
    pub entries: Vec<Entry>,
    pub typed: HashMap<SharedString, Value>,
    pub requests: Vec<Request>,
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.form.clone()
    }
}

impl Page {
    pub fn open(entry: Entry, cx: &mut TestAppContext, automatic: bool) -> WindowHandle<Page> {
        let (_, visual) = cx.add_window_view(move |window, cx| Page::new(entry, automatic, window, cx));
        visual.run_until_parked();
        visual.update(|window, _| window.window_handle().downcast::<Page>().unwrap())
    }

    fn new(entry: Entry, automatic: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let form = cx.new(|cx| Form::new(FormSpec::default(), cx));
        cx.subscribe(&form, |this, _, event: &FormAction, _| {
            if let FormAction::Load { key, request } = event && key.as_ref() == KEY {
                this.requests.push(*request);
            }
        }).detach();
        let views = if automatic {
            ViewMount::subscribe(&form, window, cx, |this, _| Some(this.view()))
        } else {
            ViewMount::default()
        };
        let mut page = Self { form, views, entries: vec![entry], typed: HashMap::new(), requests: Vec::new() };
        page.show(Lang::En, window, cx);
        page
    }

    pub fn view(&self) -> ViewForm<'_> {
        ViewForm::new(&self.form, &self.entries, &self.typed)
    }

    pub fn show(&mut self, lang: Lang, window: &mut Window, cx: &mut App) {
        let sections = spec::sections(&self.entries, lang).into_iter().map(|(_, section)| section).collect();
        let made = FormSpec { sections, ..FormSpec::default() };
        self.views.respec(&self.form, made, &self.entries, lang, window, cx);
    }

    pub fn caption(&mut self, value: Option<&str>, cx: &mut App) {
        let key = spec::key(ID, "caption");
        let value = value.map(|text| Value::Text(text.to_owned().into()));
        if let Some(input) = &value {
            self.typed.insert(key.clone(), input.clone());
        } else {
            self.typed.remove(&key);
        }
        self.form.update(cx, |_, cx| cx.emit(FormTyped { key, value }));
    }

    pub fn slot(&self) -> Option<Rc<ViewSlot>> {
        self.views.mounts.slots.borrow().get(KEY).cloned()
    }
}

pub(super) struct Step {
    pub load: Load,
    pub render: BoxFuture<'static, Option<Node>>,
}

pub(super) fn start(page: WindowHandle<Page>, cx: &mut TestAppContext) -> Step {
    page.update(cx, |page, window, cx| {
        let request = *page.requests.last().unwrap();
        assert!(page.form.read(cx).current(KEY, request));
        let mounts = &page.views.mounts;
        let slot = page.view().begin(mounts, &KEY.into(), request, window, cx).unwrap();
        Step { load: Load::new(&slot, mounts), render: Box::pin(slot.render().unwrap()) }
    }).unwrap()
}

pub(super) fn finish(page: WindowHandle<Page>, cx: &mut TestAppContext, load: &Load, node: Option<Node>) {
    page.update(cx, |page, window, cx| load.finish(Some(page.view()), node, window, cx)).unwrap();
    cx.run_until_parked();
}

pub(super) fn done(page: WindowHandle<Page>, cx: &mut TestAppContext, active: bool) {
    page.update(cx, |page, _, cx| {
        assert!(!page.form.read(cx).current(KEY, *page.requests.last().unwrap()));
        assert_eq!(page.slot().is_some(), active);
    }).unwrap();
}

pub(super) fn close(page: WindowHandle<Page>, cx: &mut TestAppContext) {
    page.update(cx, |page, window, cx| {
        page.views.close(cx);
        window.remove_window();
    }).unwrap();
    cx.run_until_parked();
}
