use std::sync::Mutex;

use app_kernel::Patience;
use app_kit::list::ListEvent;
use fuyu_api::{Failure, Inbound, Outbound};
use fuyu_view::{Columns, List, Row, column, input, list, row_item};
use gpui::WindowHandle;
use serde_json::{Value, json};
use tokio::runtime::{Builder, Runtime};

use super::*;

const POINTS: &str = r#"points = [
    { kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } },
    { kind = "island.banner/v2", id = "ask", title = { zh = "审批", en = "Review" } },
    { kind = "island.banner/v2", id = "other", title = { zh = "另一张", en = "Other" } },
    { kind = "plugin-window/v1", id = "doc", window = "normal", height = 260, title = { zh = "文档", en = "Document" } },
    { kind = "widget/v2", id = "card", title = { zh = "卡", en = "Card" } }
]"#;

#[derive(Debug, PartialEq, Eq)]
struct Call {
    package: &'static str,
    surface: Surface,
    list: String,
    from: u32,
    to: u32,
}

#[derive(Default)]
struct Log {
    calls: Vec<Call>,
    fail: bool,
    wrong: bool,
    cache: Option<super::cache::Layout>,
    acts: Vec<(&'static str, Surface, String, String)>,
}

fn row(index: u32) -> Row {
    row_item(format!("row-{index}"), format!("第 {index} 行"))
}

fn tree(inline: u32) -> Node {
    let items = list(ITEMS, 163).name("清单").with_rows((0..inline).map(row).collect());
    let tiles = List::of(TILES, [row(0), row(1)]).name("网格").grid(Columns::Count(2));
    column([Node::from(items), Node::from(tiles)]).into()
}

fn script(package: &'static str, log: Arc<Mutex<Log>>) -> fake::Act {
    let mut delay = false;
    let mut held = None;
    fake::plain(&[], move |message, out| {
        match message {
            Inbound::Render { id, surface, .. } => {
                out.said.pop();
                let layout = fake::lock(&log).cache;
                let view = layout.map_or_else(|| tree(if surface.id == "doc#empty" { 0 } else { 40 }), |layout| layout.tree(package));
                out.done(*id, json!(view));
            }
            Inbound::RenderWidget { id, .. } => {
                let layout = fake::lock(&log).cache;
                out.done(*id, json!(layout.map_or_else(|| tree(40), |layout| layout.tree(package))));
            }
            Inbound::Act { surface, act, .. } if act.list.as_deref() == Some(ITEMS) => {
                fake::lock(&log).acts.push((package, surface.clone(), act.row.clone().unwrap(), act.action.0.to_string()));
            }
            Inbound::Rows { id, surface, list, from, to } => {
                let mut log = fake::lock(&log);
                log.calls.push(Call { package, surface: surface.clone(), list: list.clone(), from: *from, to: *to });
                if std::mem::take(&mut log.fail) {
                    out.said.push(Outbound::Failed { id: *id, failure: Failure::new(Failure::NOT_READY, "稍后重试") });
                } else if let Some(layout) = log.cache {
                    let rows = layout.rows(package, *from, *to);
                    out.done(*id, json!(Rows::new().with_from(*from).with_rows(rows)));
                } else {
                    let marker = format!("hit-{}", log.calls.len());
                    let mut rows: Vec<_> = (*from..*to).map(row).collect();
                    if let Some(first) = rows.first_mut() {
                        *first = row(*from).extra(input(marker, "回包"));
                    }
                    let start = *from + u32::from(std::mem::take(&mut log.wrong));
                    out.done(*id, json!(Rows::new().with_from(start).with_rows(rows)));
                }
                if std::mem::take(&mut delay) {
                    assert!(held.is_none());
                    held = out.said.pop();
                }
            }
            Inbound::Command { id, command, input } => {
                match command.as_str() {
                    "ask" | "other" => {
                        let surface = Surface::new(Point::Banner, command.as_str());
                        out.said.push(match input {
                            Some(card) => Outbound::Put { surface, content: fuyu_api::raw(card).unwrap() },
                            None => Outbound::Remove { surface },
                        });
                    }
                    "delay" => delay = true,
                    "release" => out.said.push(held.take().unwrap()),
                    _ => {}
                }
                out.done(*id, Value::Null);
            }
            Inbound::Cancel { id } => out.done(*id, Value::Null),
            _ => {}
        }
        Ok(())
    })
}

pub(super) struct Rig {
    pub bridge: Rc<Bridge>,
    pub island: WindowHandle<Island>,
    pub world: fake::World,
    pub runtime: Runtime,
    log: Arc<Mutex<Log>>,
}

impl Rig {
    pub fn new(cx: &mut TestAppContext, kind: PluginRuntime) -> Self {
        Self::with(cx, kind, fake::quick())
    }

    pub fn with(cx: &mut TestAppContext, kind: PluginRuntime, limits: app_kernel::Limits) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async { fake::World::with(limits) });
        world.fakes.node.store(true, SeqCst);
        let (bridge, _) = Bridge::new(true);
        bridge.kernel.replace(Some(world.kernel.clone()));
        cx.update(|cx| {
            cx.set_quit_mode(gpui::QuitMode::Explicit);
            app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx);
        });
        let host = bridge.clone();
        let island = cx.add_window(move |_, _| {
            Island::new(host, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
        });
        let rig = Self { bridge, island, world, runtime, log: Default::default() };
        rig.install("a", kind);
        cx.update(|cx| rig.bridge.feed(island, cx));
        rig
    }

    pub fn install(&self, name: &'static str, kind: PluginRuntime) {
        let log = self.log.clone();
        self.world.fakes.script(name, move || script(name, log.clone()));
        let folder = self.package(name, kind);
        self.runtime.block_on(async {
            self.world.kernel.install(folder, false, Patience::User).await.unwrap();
            self.world.until(|world| matches!(world.kernel.status(ID), Some(Status::Running | Status::Idle))).await;
        });
    }

    fn package(&self, name: &'static str, kind: PluginRuntime) -> std::path::PathBuf {
        let spec = format!("runtime = \"{}\"\n{POINTS}", kind.as_str());
        let folder = self.world.package(ID, "1.0.0", name, &spec);
        if kind == NodeRuntime {
            std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        }
        folder
    }

    pub fn reject_trial(&self, kind: PluginRuntime) {
        self.world.fakes.script("bad", || fake::plain(&[], |message, out| {
            if let Inbound::Render { id, .. } = message {
                out.said.pop();
                out.done(*id, Value::Null);
            }
            Ok(())
        }));
        let folder = self.package("bad", kind);
        let result = self.runtime.block_on(self.world.kernel.install(folder, false, Patience::User));
        assert!(result.unwrap_err().contains("old one is back"));
        self.runtime.block_on(self.world.up(ID));
    }

    pub fn flush(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        self.runtime.block_on(self.world.kernel.command(ID, "sync", None)).unwrap();
        cx.run_until_parked();
    }

    pub fn draw(&self, cx: &mut TestAppContext) -> At {
        let at = At::new(ID, Point::IslandPage, "main");
        self.bridge.shown.borrow_mut().insert(at.clone());
        let request = Request { frame: Frame::new(480, 300, false), widget: None, escaped: 0, retry: false };
        cx.update(|cx| self.bridge.request(at.clone(), request, cx));
        self.flush(cx);
        assert!(!self.bridge.refresh.borrow().loading(&at));
        self.page(&at);
        at
    }

    pub fn page(&self, at: &At) -> Entity<Page> {
        self.bridge.face(at).unwrap().0
    }

    pub fn paint(&self, at: &At, tree: Result<Node, Issue>) -> Msg {
        let request = Request { frame: Frame::new(480, 300, false), widget: None, escaped: 0, retry: false };
        let job = Queued::capture(&self.world.kernel, at, request, false).unwrap();
        let (serial, job, _) = self.bridge.refresh.borrow_mut().schedule(at, job).unwrap();
        Msg::Drawn { at: at.clone(), serial, request: Box::new(job.request), tree: tree.map(Box::new) }
    }

    pub fn send(&self, msg: Msg, cx: &mut TestAppContext) {
        self.island.update(cx, |island, window, cx| self.bridge.take(msg, island, window, cx)).unwrap();
    }

    pub fn change(&self, at: &At, cx: &mut TestAppContext) {
        self.send(Msg::News(News::Changed {
            plugin: at.plugin.clone(), surface: at.surface.clone(), list: Some(ITEMS.into()),
        }), cx);
    }

    pub fn event(&self, at: &At, list: &str, from: u32, to: u32) -> Msg {
        let source = self.page(at).entity_id();
        let version = self.bridge.refresh.borrow().version(at, list);
        Msg::Told { at: at.clone(), source, version, event: Event::Rows { list: list.into(), from, to } }
    }

    pub fn emit(&self, at: &At, from: usize, to: usize, cx: &mut TestAppContext) {
        cx.update(|cx| {
            let list = self.page(at).read(cx).list(ITEMS).unwrap();
            list.update(cx, |_, cx| cx.emit(ListEvent::Need(from..to)));
        });
    }

    pub fn start(
        &self, at: &At, list: &str, from: u32, to: u32, cx: &TestAppContext,
    ) -> impl Future<Output = Option<Msg>> + use<> {
        let page = self.page(at);
        let mut refresh = self.bridge.refresh.borrow_mut();
        let version = refresh.version(at, list);
        let range = Range { source: page.entity_id(), version, list: list.to_owned(), from, to };
        cx.read(|cx| refresh.start_rows(&self.world.kernel, at.clone(), range, page.read(cx))).unwrap()
    }

    pub fn reply(&self, at: &At, list: &str, from: u32, to: u32, cx: &TestAppContext) -> Msg {
        let fail = fake::lock(&self.log).fail;
        let msg = self.runtime.block_on(self.start(at, list, from, to, cx)).unwrap();
        assert!(matches!(&msg, Msg::Rows { rows, .. } if rows.is_none() == fail));
        msg
    }

    pub fn layout(&self, layout: super::cache::Layout) {
        fake::lock(&self.log).cache = Some(layout);
    }

    pub fn receipts(&self, cx: &mut TestAppContext) -> Vec<(&'static str, Surface, String, String)> {
        self.flush(cx);
        std::mem::take(&mut fake::lock(&self.log).acts)
    }

    pub fn fail(&self) {
        fake::lock(&self.log).fail = true;
    }

    pub fn wrong_start(&self) {
        fake::lock(&self.log).wrong = true;
    }

    pub fn expect(&self, calls: &[(&'static str, &At, &str, u32, u32)]) {
        let expected: Vec<_> = calls.iter().map(|&(package, at, list, from, to)| Call {
            package, surface: at.surface.clone(), list: list.into(), from, to,
        }).collect();
        assert_eq!(fake::lock(&self.log).calls, expected);
    }

    pub fn finish(self, cx: &mut TestAppContext) {
        cx.update(|cx| self.bridge.popups_gone(&ID.into(), cx));
        self.island.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        self.runtime.block_on(self.world.kernel.close());
    }
}

pub(super) fn hits(page: &Entity<Page>, yes: &[usize], no: &[usize], cx: &TestAppContext) {
    cx.read(|cx| {
        let page = page.read(cx);
        for index in yes { assert!(page.input(&format!("hit-{index}")).is_some(), "缺了第 {index} 次回包"); }
        for index in no { assert!(page.input(&format!("hit-{index}")).is_none(), "误写了第 {index} 次回包"); }
    });
}
