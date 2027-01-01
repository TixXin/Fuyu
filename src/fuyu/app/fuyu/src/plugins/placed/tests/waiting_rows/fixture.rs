use std::{cell::RefCell, collections::HashMap, time::Duration};

use app_kernel::News;
use app_kit::list::ListEvent;
use app_render::{Event, ListEnd, Page};
use app_shell_ui::{AnswerCard, PageEntry};
use fuyu_api::{Failure, LiveValue};
use fuyu_view::{Amount, Banner, Columns, Level, Node, Rows, button, column, input, list, progress, row_item};
use gpui::{AnyElement, App, Entity, EntityId, Pixels, Size, VisualTestContext, Window, px, size};

use super::*;
use crate::plugins::bridge::Teller;

const MANIFEST: &str = r#"
points = [
    { kind = "island.banner/v2", id = "first", title = { zh = "甲", en = "First" } },
    { kind = "island.banner/v2", id = "second", title = { zh = "乙", en = "Second" } }
]
commands = [{ id = "change", title = { zh = "更新", en = "Update" } }]"#;

pub(super) const LIST: &str = "files";
pub(super) const GRID: &str = "tiles";

pub(super) fn tail(key: &str) -> std::ops::Range<usize> {
    match key {
        LIST => 80..120,
        GRID => 40..41,
        _ => unreachable!(),
    }
}

pub(super) fn review(title: &str) -> Banner {
    review_starting_with(title, LIST)
}

pub(super) fn review_starting_with(title: &str, key: &str) -> Banner {
    let filled = |key: &str| {
        let total = tail(key).end as u32;
        let rows = (0..total).map(|i| row_item(format!("{key}-{i}"), format!("原件 {i}"))).collect();
        list(key, total).name(key).with_rows(rows)
    };
    let mut lists = [filled(LIST), filled(GRID).grid(Columns::Count(2))];
    if key == GRID { lists.reverse(); }
    let [one, two] = lists;
    let body = column([Node::from(progress("进度", Amount::Live("step".into()))), one.into(), two.into()]);
    Banner::new().with_level(Level::Urgent).with_title(title.into())
        .with_content(Some(Box::new(body.into())))
        .with_buttons(vec![button("允许").on(true).seals("files").after_reading()])
}

fn writer() -> fake::Act {
    let mut changes = HashMap::<(Surface, String), usize>::new();
    let mut fail = false;
    fake::plain(&[], move |msg, out| {
        match msg {
            Inbound::Command { id, input, .. } => {
                if let Some(input) = input {
                    let surface: Surface = serde_json::from_value(input["surface"].clone()).unwrap();
                    match &input["content"] {
                        Value::Null => out.said.push(Outbound::Remove { surface }),
                        Value::String(list) => {
                            *changes.entry((surface.clone(), list.clone())).or_default() += 1;
                            out.said.push(Outbound::Changed { surface, list: Some(list.clone()) });
                        }
                        Value::Number(seq) => out.said.push(Outbound::LivePut {
                            name: "step".into(), seq: seq.as_u64().unwrap(), value: LiveValue::Number(0.75),
                        }),
                        Value::Bool(_) => fail = true,
                        card => out.said.push(Outbound::Put { surface, content: raw(card).unwrap() }),
                    }
                }
                out.done(*id, Value::Null);
            }
            Inbound::Rows { id, surface, list, from, to } => {
                if std::mem::take(&mut fail) {
                    out.said.push(Outbound::Failed { id: *id, failure: Failure::new(Failure::NOT_READY, "稍后重试") });
                } else {
                    let n = changes.get(&(surface.clone(), list.clone())).copied().unwrap_or_default();
                    let rows = (*from..*to).map(|i| {
                        let row = row_item(format!("row-{list}-{i}-v{n}"), format!("第 {n} 版的 {i}"));
                        if i + 1 == *to { row.extra(input(format!("{list}-{i}-v{n}"), "末项")) } else { row }
                    }).collect();
                    out.done(*id, json!(Rows::new().with_from(*from).with_rows(rows)));
                }
            }
            _ => {}
        }
        Ok(())
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Body {
    pub source: EntityId,
    pub ends: Vec<ListEnd>,
}

impl Body {
    pub fn of(page: &Entity<Page>, cx: &App) -> Self {
        Self { source: page.entity_id(), ends: page.read(cx).body_list_ends().unwrap() }
    }

    pub fn end(&self, key: &str) -> &ListEnd {
        let end = self.ends.iter().find(|end| end.id == key).unwrap();
        assert_eq!(end.total, tail(key).end);
        end
    }
}

struct Frames {
    bridge: Rc<Bridge>,
    painted: RefCell<Vec<(At, Option<Body>)>>,
    early: RefCell<Vec<At>>,
}

impl Host for Frames {
    fn page(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.bridge.page(page, size, window, cx)
    }

    fn utc_offset_minutes(&self) -> i32 { 0 }

    fn banner(&self, plugin: &str, id: &str, window: &mut Window, cx: &mut App) -> AnyElement {
        let at = At::new(plugin, Point::Banner, id);
        let body = self.bridge.element(&at).map(|page| Body::of(&page, cx));
        self.painted.borrow_mut().push((at, body));
        self.bridge.banner(plugin, id, window, cx)
    }

    fn banner_seen(&self, visible: Option<(&str, &str)>, cx: &mut App) {
        if let Some((plugin, id)) = visible {
            let at = At::new(plugin, Point::Banner, id);
            if self.bridge.element(&at).is_none() {
                self.early.borrow_mut().push(at);
            }
        }
        self.bridge.banner_seen(visible, cx);
    }

    fn banner_read(&self, plugin: &str, id: &str, read: bool, cx: &mut App) {
        self.bridge.banner_read(plugin, id, read, cx);
    }

    fn told(&self, deed: Deed, cx: &mut App) {
        self.bridge.told(deed, cx);
    }

    fn request_closed(&self, card: &AnswerCard, why: CardClosed, cx: &mut App) {
        self.bridge.request_closed(card, why, cx);
    }
}

pub(super) struct Queue {
    pub rig: Rig,
    teller: Teller,
    frames: Rc<Frames>,
}

fn install(runtime: &Runtime, world: &fake::World, plugin: &str, name: &str, node: bool) {
    world.fakes.script(name, writer);
    let spec = if node { format!("runtime = \"node\"\n{MANIFEST}") } else { MANIFEST.to_owned() };
    let folder = world.package(plugin, "1.0.0", name, &spec);
    if node {
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    runtime.block_on(world.kernel.install(folder, false, Patience::User)).unwrap();
    runtime.block_on(world.up(plugin));
}

impl Queue {
    pub fn new(cx: &mut TestAppContext, plugin: &str) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async { fake::World::new() });
        world.fakes.node.store(true, Ordering::SeqCst);
        install(&runtime, &world, plugin, "original", plugin == NODE);
        let (bridge, teller) = Bridge::new(true);
        bridge.kernel.replace(Some(world.kernel.clone()));
        let frames = Rc::new(Frames { bridge: bridge.clone(), painted: RefCell::default(), early: RefCell::default() });
        let host = frames.clone();
        cx.update(|cx| {
            cx.set_quit_mode(gpui::QuitMode::Explicit);
            app_kit::install(Theme::new(&Spec::default()), cx);
        });
        let island = cx.add_window(move |_, _| {
            Island::new(host, Default::default(), Desk::default(), Room { width: 1000.0, height: 700.0 })
        });
        let mut visual = VisualTestContext::from_window(island.into(), cx);
        visual.simulate_resize(size(px(1000.0), px(700.0)));
        visual.simulate_accessibility_activation();
        cx.run_until_parked();
        Self { rig: Rig { bridge, island, world, runtime }, teller, frames }
    }

    pub fn reinstall(&self, plugin: &str, node: bool) {
        install(&self.rig.runtime, &self.rig.world, plugin, "replacement", node);
    }

    pub fn mail(&self) -> Vec<Msg> {
        let mut inbox = self.rig.bridge.messages.borrow_mut();
        std::iter::from_fn(|| inbox.as_mut().unwrap().try_recv().ok()).collect()
    }

    pub fn message(&self, at: &At, content: Value) -> Msg {
        fake::lock(&self.rig.world.news).clear();
        self.rig.change(&at.plugin, &at.surface, content);
        let news = fake::lock(&self.rig.world.news).drain(..).find(|notice| match notice {
            News::Changed { plugin, surface, .. } | News::Placed { plugin, surface } => {
                *plugin == at.plugin && *surface == at.surface
            }
            News::Live { plugin, .. } => *plugin == at.plugin,
            _ => false,
        }).expect("作者应发出通知");
        self.receive(news)
    }

    pub fn receive(&self, news: News) -> Msg {
        self.teller.news(news);
        self.mail().into_iter().find(|msg| matches!(msg, Msg::News(_) | Msg::BannerRows { .. })).unwrap()
    }

    pub fn send(&self, msg: Msg, cx: &mut TestAppContext) {
        self.rig.island.update(cx, |island, window, cx| self.rig.bridge.take(msg, island, window, cx)).unwrap();
    }

    pub fn change(&self, at: &At, content: Value, cx: &mut TestAppContext) {
        self.frames.painted.borrow_mut().clear();
        self.send(self.message(at, content), cx);
        cx.run_until_parked();
    }

    pub fn post(&self, at: &At, cx: &mut TestAppContext) -> Entity<Page> {
        self.change(at, json!(review(&at.surface.id)), cx);
        let bridge = &self.rig.bridge;
        assert_eq!(bridge.banner_revision(&at.plugin, &at.surface.id), bridge.drawn_revision(at));
        assert!(bridge.refresh.borrow().has_installed_tree(at));
        bridge.element(at).unwrap()
    }

    pub fn pair(&self, first: &At, second: &At, cx: &mut TestAppContext) -> Entity<Page> {
        self.post(first, cx);
        let page = self.post(second, cx);
        assert!(self.frames.early.borrow().contains(first));
        assert!(self.rig.bridge.active(first));
        assert!(!self.rig.bridge.active(second));
        page
    }

    pub fn front(&self, at: &At, cx: &mut TestAppContext) {
        self.frames.painted.borrow_mut().clear();
        self.rig.island.update(cx, |island, window, cx| {
            island.bring_up(&at.plugin, &at.surface.id, window, cx);
            let shown = island.desk().banners().shown().unwrap();
            assert!(shown.is(&at.plugin, &at.surface.id));
            assert_eq!(Some(shown.revision), self.rig.bridge.drawn_revision(at));
        }).unwrap();
        assert!(self.rig.bridge.active(at));
        cx.run_until_parked();
    }

    pub fn first_frame(&self, at: &At, cx: &mut TestAppContext) -> Body {
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        self.rig.island.update(cx, |_, window, _| window.refresh()).unwrap();
        cx.run_until_parked();
        self.frames.painted.borrow().iter().find(|(shown, _)| shown == at)
            .expect("首帧应向宿主要正文").1.clone().expect("首帧应有正文")
    }

    pub fn card(&self, at: &At, cx: &mut TestAppContext) -> AnswerCard {
        self.rig.island.update(cx, |island, _, _| {
            let card = island.desk().banners().banner(&at.plugin, &at.surface.id).unwrap();
            AnswerCard::new(&*self.rig.bridge, card).unwrap()
        }).unwrap()
    }

    pub fn need(&self, at: &At, key: &str, cx: &mut TestAppContext) -> Msg {
        let page = self.rig.bridge.element(at).unwrap();
        let range = tail(key);
        self.mail();
        cx.update(|cx| {
            let page = page.read(cx);
            let event = ListEvent::Need(range.clone());
            if let Some(list) = page.list(key) {
                list.update(cx, |_, cx| cx.emit(event));
            } else {
                page.grid(key).unwrap().update(cx, |_, cx| cx.emit(event));
            }
        });
        cx.run_until_parked();
        self.mail().into_iter().find(|msg| matches!(msg, Msg::Told {
            at: target, source, event: Event::Rows { list, from, to }, ..
        } if at == target && *source == page.entity_id() && list == key
            && (*from as usize..*to as usize) == range)).expect("清单应发出末段请求")
    }

    pub fn reply(&self, at: &At, key: &str, fail: bool, cx: &mut TestAppContext) -> Msg {
        if fail { self.rig.change(&at.plugin, &at.surface, json!(true)); }
        self.answer(at, self.need(at, key, cx), fail, cx)
    }

    pub fn answer(&self, at: &At, request: Msg, fail: bool, cx: &mut TestAppContext) -> Msg {
        self.send(request, cx);
        cx.run_until_parked();
        self.rig.heard(&at.plugin);
        cx.run_until_parked();
        let mut replies = self.mail().into_iter().filter(|msg| matches!(msg, Msg::Rows { .. }));
        let reply = replies.next().expect("应有一次回包");
        assert!(replies.next().is_none());
        assert!(matches!(&reply, Msg::Rows { rows, .. } if rows.is_none() == fail));
        reply
    }

    pub fn calls(&self, at: &At, keys: &[&str]) {
        let ranges: Vec<_> = keys.iter().map(|&key| (key, tail(key))).collect();
        self.ranges(at, &ranges);
    }

    pub fn ranges(&self, at: &At, ranges: &[(&str, std::ops::Range<usize>)]) {
        let calls: Vec<_> = self.rig.heard(&at.plugin).into_iter().filter_map(|msg| match msg {
            Inbound::Rows { surface, list, from, to, .. } => Some((surface, list, from as usize..to as usize)),
            _ => None,
        }).collect();
        let expected: Vec<_> = ranges.iter().map(|(key, range)| (at.surface.clone(), key.to_string(), range.clone())).collect();
        assert_eq!(calls, expected);
    }
}
