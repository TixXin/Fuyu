use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap},
    rc::{Rc, Weak},
    sync::Arc,
};

use app_kernel::{Kernel, News, Status};
use app_kit::Draw;
use app_render::{Event, Page};
use app_shell_settings::SettingsWindow;
use fuyu_api::Point;
use fuyu_view::{Control, Node, Row, Rows};
use gpui::{
    App, AppContext, AsyncApp, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Styled, Task, Window, WindowHandle, WindowId, div,
};
use serde_json::Value;

use super::{bridge::{At, Bridge, Msg}, pictures, placed::decode, refresh::Range};

type Draft = BTreeMap<String, Value>;
type RowJobs = HashMap<(String, u32), Task<()>>;

#[derive(Default)]
pub(super) struct Views {
    window: Cell<Option<WindowHandle<SettingsWindow>>>,
    blocks: RefCell<HashMap<At, Weak<Block>>>,
}

struct Block {
    window: WindowId,
    page: Entity<Page>,
    focus: FocusHandle,
    draft: RefCell<Option<Draft>>,
    rows: RefCell<RowJobs>,
    _lifetime: Entity<()>,
}

impl Views {
    fn block(&self, at: &At) -> Option<Rc<Block>> {
        let window = self.window.get()?.window_id();
        self.blocks.borrow().get(at)?.upgrade().filter(|block| block.window == window)
    }

    pub(super) fn page(&self, at: &At) -> Option<Entity<Page>> {
        Some(self.block(at)?.page.clone())
    }
}

impl Bridge {
    pub fn connect_settings(
        &self,
        kernel: Arc<Kernel>,
        settings: &mut SettingsWindow,
        window: &mut Window,
        cx: &mut Context<SettingsWindow>,
    ) {
        let Some(owner) = window.window_handle().downcast::<SettingsWindow>() else { return };
        self.settings_views.window.set(Some(owner));
        let bridge = self.me.clone();
        let source = Arc::downgrade(&kernel);
        settings.connect_plugin_pages(kernel, move |plugin, surface, tree, draft, window, cx| {
            let bridge = bridge.upgrade()?;
            let kernel = source.upgrade()?;
            let at = At { plugin: plugin.into(), surface: surface.clone() };
            bridge.mount_settings(&kernel, at, tree, draft, window, cx)
        }, window, cx);
    }

    pub fn settings_closed(&self, id: WindowId, cx: &mut App) {
        if self.settings_views.window.get().is_some_and(|handle| handle.window_id() == id) {
            self.settings_views.window.set(None);
            let blocks = self.settings_views.blocks.take();
            for (at, block) in blocks {
                if let Some(block) = block.upgrade() {
                    block.rows.borrow_mut().clear();
                }
                self.release_settings(&at, cx);
            }
        }
    }

    fn mount_settings(
        &self,
        kernel: &Arc<Kernel>,
        at: At,
        mut tree: Node,
        draft: Option<Draft>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Draw> {
        let owner = self.settings_views.window.get()?;
        if owner.window_id() != window.window_handle().window_id()
            || at.surface.point != Point::Settings || at.surface.instance.is_some() {
            return None;
        }
        prepare(&mut tree, draft.as_ref());
        let block = self.settings_views.block(&at).unwrap_or_else(|| {
            let page = self.page_for(kernel, &at, None, cx);
            let focus = cx.focus_handle();
            let (weak, key, focused) = (self.me.clone(), at.clone(), focus.clone());
            let lifetime = cx.new(|cx| {
                cx.on_release(move |_, cx| {
                    if let Some(bridge) = weak.upgrade() {
                        bridge.release_settings(&key, cx);
                    }
                    cx.defer(move |cx| {
                        let _ = owner.update(cx, |_, window, cx| {
                            if focused.contains_focused(window, cx) { window.blur(cx); }
                        });
                    });
                }).detach();
            });
            let block = Rc::new(Block {
                window: owner.window_id(), page, focus, draft: RefCell::default(),
                rows: RefCell::default(), _lifetime: lifetime,
            });
            self.settings_views.blocks.borrow_mut().insert(at.clone(), Rc::downgrade(&block));
            block
        });
        block.draft.replace(draft);
        block.rows.borrow_mut().clear();
        self.refresh.borrow_mut().change(&at, None);
        self.pictures.renew(&at, None, cx);
        self.shown.borrow_mut().insert(at.clone());
        block.page.update(cx, |page, cx| page.set(tree, window, cx));
        self.bind(&at, &block.page, cx);
        Some(Rc::new(move |_, cx| {
            div().relative().w_full().min_w_0().track_focus(&block.focus)
                .child(block.page.clone()).children(block.page.read(cx).toasts()).into_any_element()
        }))
    }

    fn release_settings(&self, at: &At, cx: &mut App) {
        if self.settings_views.blocks.borrow().get(at).and_then(Weak::upgrade).is_some() { return; }
        self.settings_views.blocks.borrow_mut().remove(at);
        self.shown.borrow_mut().remove(at);
        self.refresh.borrow_mut().cancel(at);
        self.pictures.forget(at, cx);
        self.unbind(at, cx);
    }

    pub(super) fn route_settings(&self, msg: Msg, cx: &mut AsyncApp) -> Option<Msg> {
        match msg {
            Msg::News(News::Changed { plugin, surface, list }) if surface.point == Point::Settings => {
                let at = At { plugin, surface };
                if at.surface.instance.is_none() {
                    cx.update(|cx| self.settings_changed(&at, list, cx));
                }
            }
            Msg::News(News::Edit { plugin, surface, key, edit }) if surface.point == Point::Settings => {
                let at = At { plugin, surface };
                if let Some(owner) = self.settings_views.window.get()
                    && let Some(page) = self.settings_views.page(&at) {
                    let _ = owner.update(cx, |_, window, cx| page.update(cx, |page, cx| page.edit(&key, edit, window, cx)));
                }
            }
            Msg::News(News::Status { ref plugin, ref status }) => {
                if !matches!(status, Status::Running | Status::Idle | Status::Starting)
                    && let Some(owner) = self.settings_views.window.get() {
                    let _ = owner.update(cx, |settings, _, cx| settings.drop_plugin_views(plugin, cx));
                }
                return Some(msg);
            }
            Msg::Told { at, source, version, event } if at.surface.point == Point::Settings => {
                let block = self.settings_views.block(&at)?;
                if block.page.entity_id() != source || !self.running_settings(&at) { return None; }
                cx.update(|cx| match event {
                    Event::Rows { list, from, to } => {
                        let range = Range { source, version, list, from, to };
                        self.settings_rows(at, &block, range, cx);
                    }
                    event => self.heard(at, source, version, event, cx),
                });
            }
            other => return Some(other),
        }
        None
    }

    pub(super) fn without_island(&self, msg: Msg, cx: &mut App) {
        match msg {
            Msg::Ready(kernel) => *self.kernel.borrow_mut() = Some(kernel),
            Msg::Stores { blobs, data } => {
                pictures::lend(blobs);
                *self.data.borrow_mut() = Some(data);
            }
            Msg::Level(level) => self.level(level, cx),
            Msg::News(News::Live { plugin, name, seq, value }) => self.live_put(plugin, name, seq, value, cx),
            Msg::News(News::Status { plugin, status }) if !matches!(status, Status::Running) => {
                self.stop_live(&plugin, cx);
                self.svgs.forget(&plugin);
            }
            _ => {}
        }
    }

    fn running_settings(&self, at: &At) -> bool {
        matches!(self.kernel().and_then(|kernel| kernel.status(&at.plugin)), Some(Status::Running))
    }

    fn settings_changed(&self, at: &At, list: Option<String>, cx: &mut App) {
        let Some(owner) = self.settings_views.window.get() else { return };
        if let Some(list) = list {
            let Some(block) = self.settings_views.block(at) else { return };
            let page = block.page.read(cx);
            if page.list(&list).is_none() && page.grid(&list).is_none() { return; }
            block.rows.borrow_mut().retain(|(name, _), _| *name != list);
            self.refresh.borrow_mut().change(at, Some(&list));
            self.pictures.invalidate(at, cx);
            block.page.update(cx, |page, cx| page.rows_changed(&list, cx));
        } else {
            let _ = owner.update(cx, |settings, _, cx| settings.plugin_view_changed(&at.plugin, &at.surface.id, cx));
        }
    }

    fn settings_rows(&self, at: At, block: &Rc<Block>, range: Range, cx: &mut App) {
        let (Some(kernel), Some(owner)) = (self.kernel(), self.settings_views.window.get()) else { return };
        if range.version != self.refresh.borrow().version(&at, &range.list) { return; }
        let key = (range.list.clone(), range.from);
        let bridge = self.me.clone();
        let executor = cx.background_executor().clone();
        let task = cx.spawn(async move |cx| {
            let (plugin, surface, list) = (at.plugin.clone(), at.surface.clone(), range.list.clone());
            let rows = executor.spawn(async move {
                let bytes = kernel.rows(&plugin, surface, list, range.from, range.to).await.ok()?;
                decode::<Rows>(&bytes).ok()
            }).await;
            let Some(bridge) = bridge.upgrade() else { return };
            let Some(block) = bridge.settings_views.block(&at) else { return };
            let version = bridge.refresh.borrow().version(&at, &range.list);
            if range.source != block.page.entity_id() || range.version != version || !bridge.running_settings(&at) { return; }
            block.rows.borrow_mut().remove(&(range.list.clone(), range.from));
            let _ = owner.update(cx, |_, window, cx| {
                let ok = rows.filter(|rows| range.accepts(block.page.entity_id(), version, rows)).is_some_and(|mut rows| {
                    prepare_rows(&mut rows.rows, block.draft.borrow().as_ref());
                    block.page.update(cx, |page, cx| page.put_rows(&range.list, rows.from, rows.rows, window, cx))
                });
                if ok {
                    bridge.bind(&at, &block.page, cx);
                } else {
                    block.page.update(cx, |page, cx| page.rows_failed(&range.list, range.from, cx));
                }
            });
        });
        block.rows.borrow_mut().insert(key, task);
    }
}

fn prepare_rows(rows: &mut [Row], draft: Option<&Draft>) {
    for row in rows {
        for node in row.lead.iter_mut().chain(&mut row.extra) {
            prepare(node, draft);
        }
        for node in row.meta.iter_mut().chain(&mut row.trail).chain(&mut row.children) {
            prepare(node, draft);
        }
    }
}

fn prepare(node: &mut Node, draft: Option<&Draft>) {
    match node {
        Node::Input(input) => {
            input.autofocus = false;
            for child in input.before.iter_mut().chain(&mut input.after) {
                prepare(child, draft);
            }
        }
        Node::Textarea(area) => area.autofocus = false,
        Node::Stack(stack) => {
            for child in &mut stack.children { prepare(child, draft); }
        }
        Node::List(list) => {
            prepare_rows(&mut list.rows, draft);
            if let Some(empty) = &mut list.empty { prepare(empty, draft); }
        }
        Node::Table(table) => {
            for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells).chain(&mut table.totals) {
                if let Some(child) = &mut cell.node { prepare(child, draft); }
            }
            if let Some(empty) = &mut table.empty { prepare(empty, draft); }
        }
        Node::Timeline(timeline) => {
            for moment in &mut timeline.moments {
                for child in moment.meta.iter_mut().chain(&mut moment.inside) { prepare(child, draft); }
            }
            if let Some(empty) = &mut timeline.empty { prepare(empty, draft); }
        }
        Node::Popover(popover) => {
            prepare(&mut popover.trigger, draft);
            prepare(&mut popover.content, draft);
        }
        Node::Preview(preview) => prepare(&mut preview.content, draft),
        Node::Form(form) => {
            let Some(draft) = draft else { return };
            for field in form.sections.iter_mut().flat_map(|section| &mut section.rows) {
                if let Control::Status { text, .. } = &mut field.control
                    && let Some(Value::String(value)) = draft.get(&field.key) {
                    text.clone_from(value);
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "../../../kernel/tests/fake/mod.rs"]
mod fake;

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use app_kernel::Preferences;
    use app_kit::{Spec, Theme, input::InputSent, install};
    use app_shell_settings::{Desk, Target};
    use fuyu_api::{Inbound, Outbound};
    use fuyu_view::{Field, Section, Tone, column, form, input};
    use gpui::{TestAppContext, VisualTestContext, px, size};
    use serde_json::json;

    use super::*;

    #[test]
    fn a_preview_changes_only_matching_status_text() {
        let field = |key| Field::new(key, "标签", Control::status("saved".into(), Tone::Accent));
        let mut tree = Node::from(form([Section::new(vec![field("caption"), field("another")])]));
        let original = tree.clone();
        prepare(&mut tree, None);
        assert_eq!(serde_json::to_value(&tree).unwrap(), serde_json::to_value(original).unwrap());
        prepare(&mut tree, Some(&Draft::from([("caption".into(), json!("typed"))])));
        let Node::Form(form) = tree else { panic!() };
        for (row, wanted) in form.sections[0].rows.iter().zip(["typed", "saved"]) {
            assert!(matches!(&row.control, Control::Status { text, tone: Tone::Accent, .. } if text == wanted));
        }
    }

    #[gpui::test]
    fn editing_the_embedded_page_does_not_request_focus_and_still_submits(cx: &mut TestAppContext) {
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let received = Rc::new(RefCell::new(Vec::new()));
        let sent = received.clone();
        let (page, cx) = cx.add_window_view(|_, _| Page::new(move |event| sent.borrow_mut().push(event)));
        let mut tree = Node::from(column([Node::from(input("label", "标签").autofocus().submit("apply"))]));
        prepare(&mut tree, None);
        cx.update(|window, cx| page.update(cx, |page, cx| page.set(tree, window, cx)));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let input = page.read(cx).input("label").unwrap();
            assert!(!input.read(cx).wants_focus());
            input.update(cx, |_, cx| cx.emit(InputSent::Entered("键盘".into())));
        });
        cx.run_until_parked();
        assert!(received.borrow().iter().any(|event| matches!(event, Event::Act(act) if act.value == Some(json!("键盘")))));
    }

    fn until(cx: &mut VisualTestContext, mut ready: impl FnMut(&mut App) -> bool) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(15) {
            cx.run_until_parked();
            if cx.update(|_, cx| ready(cx)) { return; }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("没有收到设置页回包");
    }

    #[gpui::test]
    fn the_settings_window_without_an_island_round_trips_input_and_closes_its_page(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_time().build().unwrap();
        let world = runtime.block_on(async {
            let world = fake::World::new();
            world.fakes.script("editor", || Box::new(|message, out| {
                match message {
                    Inbound::Start(start) => out.done(start.id, json!({"serves": []})),
                    Inbound::Stop { id } => out.done(*id, Value::Null),
                    Inbound::Render { id, .. } => {
                        let key = if out.state == json!("typed") { "again" } else { "label" };
                        out.done(*id, json!(Node::from(input(key, "标签").submit("send"))));
                    }
                    Inbound::Act { surface, act, .. } => {
                        out.state = act.value.clone().unwrap_or_default();
                        out.said.push(Outbound::Changed { surface: surface.clone(), list: None });
                    }
                    _ => {}
                }
                Ok(())
            }));
            let point = r#"points = [{kind="settings.page/v2", id="sample", title={zh="标签", en="Label"}}]"#;
            let attached = point.replace("id=", r#"target="@demo/two", id="#);
            world.install("@demo/two", "editor", point).await;
            world.install("@demo/one", "editor", &attached).await;
            world
        });
        let (bridge, teller) = Bridge::new(false);
        cx.update(|cx| {
            install(Theme::new(&Spec::default()), cx);
            bridge.feed_settings(cx);
        });
        let desk = Arc::new(Desk::new(Preferences::open(world.home.path().join("settings.json")).0));
        let source = desk.clone();
        let (settings, cx) = cx.add_window_view(|window, cx| {
            let mut settings = SettingsWindow::new(source, Target::Plugin("@demo/two".into()), window, cx);
            settings.wait_for_plugin_pages();
            settings
        });
        cx.simulate_resize(size(px(1100.0), px(1150.0)));
        cx.run_until_parked();
        desk.ready(world.kernel.clone());
        teller.ready(world.kernel.clone());
        cx.update(|window, cx| settings.update(cx, |settings, cx| {
            for _ in 0..2 { bridge.connect_settings(world.kernel.clone(), settings, window, cx); }
            settings.reload(window, cx);
        }));
        let at = At::new("@demo/one", Point::Settings, "sample");
        let host = At::new("@demo/two", Point::Settings, "sample");
        until(cx, |_| bridge.element(&at).is_some() && bridge.element(&host).is_some());
        let first = bridge.element(&at).unwrap();
        let second = bridge.element(&host).unwrap();
        assert_ne!(first.entity_id(), second.entity_id());
        assert!(bridge.element(&At::new("@demo/one", Point::IslandPage, "sample")).is_none());
        cx.update(|window, cx| settings.update(cx, |settings, cx| settings.reload(window, cx)));
        cx.run_until_parked();
        assert_eq!(bridge.element(&at).unwrap().entity_id(), first.entity_id());
        cx.update(|_, cx| {
            let input = first.read(cx).input("label").unwrap();
            input.update(cx, |_, cx| cx.emit(InputSent::Entered("typed".into())));
        });
        until(cx, |cx| {
            for msg in std::mem::take(&mut *fake::lock(&world.news)) {
                if matches!(msg, News::Changed { .. }) { teller.news(msg); }
            }
            first.read(cx).input("again").is_some()
        });
        cx.update(|_, cx| assert!(second.read(cx).input("label").is_some()));
        cx.update(|window, cx| settings.update(cx, |settings, cx| settings.go(Target::Overview, window, cx)));
        until(cx, |_| bridge.face(&at).is_none() && bridge.face(&host).is_none() && !bridge.shown.borrow().contains(&at));
        let visible = || fake::lock(&world.fakes.heard).iter().filter_map(|(id, message)| {
            if **id != *at.plugin { return None; }
            let Inbound::Visible { surface, visible } = serde_json::from_str(message).ok()? else { return None };
            (surface == at.surface).then_some(visible)
        }).collect::<Vec<_>>();
        until(cx, |_| visible().last() == Some(&false));
        assert_eq!(visible(), [true, false]);
        cx.update(|window, cx| bridge.settings_closed(window.window_handle().window_id(), cx));
        runtime.block_on(world.kernel.close());
    }
}
