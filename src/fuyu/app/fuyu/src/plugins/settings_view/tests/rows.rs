use std::{path::PathBuf, sync::{Mutex, atomic::Ordering::SeqCst}};

use app_kit::list::ListEvent;
use fuyu_api::{Failure, PluginRuntime::{self, Node as NodeRuntime, Rust}, Surface, raw};
use fuyu_view::{Columns, List, row_item};

use super::*;

const ITEMS: &str = "items";
const TILES: &str = "tiles:items";
const UPDATES: [(PluginRuntime, PluginRuntime); 4] = [
    (Rust, Rust), (NodeRuntime, NodeRuntime), (Rust, NodeRuntime), (NodeRuntime, Rust),
];

struct Call {
    package: &'static str,
    id: u64,
    surface: Surface,
    list: String,
    from: u32,
    to: u32,
}

type Calls = Arc<Mutex<Vec<Call>>>;

fn package(world: &fake::World, name: &'static str, kind: PluginRuntime, calls: &Calls) -> PathBuf {
    let calls = calls.clone();
    world.fakes.script(name, move || {
        let calls = calls.clone();
        Box::new(move |message, out| {
            match message {
                Inbound::Start(start) => out.done(start.id, json!({"serves": []})),
                Inbound::Stop { id } => out.done(*id, Value::Null),
                Inbound::Render { id, .. } => {
                    let items = List::of(ITEMS, [row_item("a", "甲"), row_item("b", "乙")]);
                    let tiles = List::of(TILES, [row_item("c", "丙"), row_item("d", "丁")]).grid(Columns::Count(2));
                    out.done(*id, json!(Node::from(column([Node::from(items), Node::from(tiles)]))));
                }
                Inbound::Rows { id, surface, list, from, to } => fake::lock(&calls).push(Call {
                    package: name, id: *id, surface: surface.clone(), list: list.clone(), from: *from, to: *to,
                }),
                Inbound::Command { id, input, .. } => {
                    if let Some(answer) = input {
                        out.said.push(serde_json::from_str(&answer.to_string()).unwrap());
                    }
                    out.done(*id, Value::Null);
                }
                _ => {}
            }
            Ok(())
        })
    });
    let folder = world.package(ID, "1.0.0", name, &format!("runtime = \"{}\"\n{DECLARATION}", kind.as_str()));
    if kind == NodeRuntime {
        world.fakes.node.store(true, SeqCst);
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    folder
}

struct Rig {
    pair: Pair,
    calls: Calls,
}

impl Rig {
    fn new(cx: &mut TestAppContext, kind: PluginRuntime) -> Self {
        let calls = Calls::default();
        let pair = Pair::with_package(cx, |world| package(world, "first", kind, &calls));
        Self { pair, calls }
    }

    fn replace(&self, kind: PluginRuntime) {
        let world = &self.pair.world;
        let folder = package(world, "next", kind, &self.calls);
        self.pair.runtime.block_on(async {
            world.kernel.install(folder, false, Patience::User).await.unwrap();
            world.until(|world| matches!(world.kernel.status(ID), Some(Status::Idle | Status::Running))).await;
        });
    }

    fn command(&self, reply: Option<Outbound>) {
        let input = reply.map(|message| json!(message));
        self.pair.runtime.block_on(self.pair.world.kernel.command(ID, "sync", input)).unwrap();
    }

    fn received(&self, cx: &mut TestAppContext, expected: &[(&str, &str, u32, u32)]) {
        cx.run_until_parked();
        self.command(None);
        let calls = fake::lock(&self.calls);
        let actual: Vec<_> = calls.iter().map(|call| {
            assert_eq!(call.surface, self.pair.at.surface);
            (call.package, call.list.as_str(), call.from, call.to)
        }).collect();
        assert_eq!(actual, expected);
    }

    fn answer(&self, index: usize, rows: Option<Rows>) {
        let id = fake::lock(&self.calls)[index].id;
        self.command(Some(match rows {
            Some(rows) => Outbound::Done { id, body: raw(&rows).unwrap() },
            None => Outbound::Failed { id, failure: Failure::new(Failure::NOT_READY, "稍后重试") },
        }));
    }

    fn request(&self, block: &Block, list: &str, from: u32, to: u32) -> Msg {
        Msg::Told {
            at: block.at.clone(), source: block.page.entity_id(),
            version: self.pair.bridge.refresh.borrow().version(&block.local, list),
            event: Event::Rows { list: list.into(), from, to },
        }
    }

    fn route(&self, cx: &mut TestAppContext, message: Msg) {
        assert!(self.pair.bridge.route_settings(message, &mut cx.to_async()).is_none());
    }

    fn refresh(&self, cx: &mut TestAppContext, list: &str) {
        self.route(cx, Msg::News(News::Changed {
            plugin: ID.into(), surface: self.pair.at.surface.clone(), list: Some(list.into()),
        }));
    }

    fn close(self, cx: &mut TestAppContext, handle: WindowHandle<Second>) {
        handle.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        self.pair.finish();
    }
}

fn rows(from: u32, names: &[&str]) -> Rows {
    Rows::new().with_from(from).with_rows(names.iter().map(|&name| {
        row_item(name, "行").extra(input(name, "回复").autofocus())
    }).collect())
}

fn expect(cx: &mut TestAppContext, block: &Block, present: &[&str], absent: &[&str]) {
    cx.update(|cx| {
        let page = block.page.read(cx);
        for name in present { assert!(!page.input(name).unwrap().read(cx).wants_focus()); }
        for name in absent { assert!(page.input(name).is_none(), "{name}"); }
    });
}

fn list_requests(cx: &mut TestAppContext, block: &Block) -> Rc<Cell<usize>> {
    let requests = Rc::new(Cell::new(0));
    let count = requests.clone();
    cx.update(|cx| {
        let list = block.page.read(cx).list(ITEMS).unwrap();
        cx.subscribe(&list, move |_, event: &ListEvent, _| {
            if matches!(event, ListEvent::Need(_)) { count.set(count.get() + 1); }
        }).detach();
    });
    requests
}

#[gpui::test]
fn queued_rows_cannot_wake_a_same_version_replacement(cx: &mut TestAppContext) {
    for (before, after) in UPDATES {
        let rig = Rig::new(cx, before);
        let handle = rig.pair.second(cx);
        let old = rig.pair.block(handle.window_id()).unwrap();
        let slot = old.current().unwrap();
        rig.route(cx, rig.request(&old, ITEMS, 0, 2));
        assert_eq!(old.rows.borrow().len(), 1);
        assert!(fake::lock(&rig.calls).is_empty());
        rig.replace(after);
        let launches = rig.pair.world.fakes.launches.load(SeqCst);
        rig.route(cx, rig.request(&old, ITEMS, 1, 2));
        cx.run_until_parked();
        assert_eq!(rig.pair.world.fakes.launches.load(SeqCst), launches);
        assert!(slot.render_owner().is_none());
        assert!(old.rows.borrow().is_empty());
        assert!(fake::lock(&rig.calls).is_empty());

        let entry = rig.pair.entry();
        handle.update(cx, |second, window, cx| second.show(vec![entry], window, cx)).unwrap();
        rig.pair.wait(cx, |_| rig.pair.page(handle.window_id()).is_some());
        let next = rig.pair.block(handle.window_id()).unwrap();
        assert_ne!(old.page.entity_id(), next.page.entity_id());
        rig.route(cx, rig.request(&next, ITEMS, 0, 2));
        rig.received(cx, &[("next", ITEMS, 0, 2)]);
        rig.answer(0, Some(rows(0, &["new", "last"])));
        rig.received(cx, &[("next", ITEMS, 0, 2)]);
        expect(cx, &next, &["new", "last"], &[]);
        expect(cx, &old, &[], &["new", "last"]);
        rig.close(cx, handle);
    }
}

#[gpui::test]
fn a_buffered_success_and_failure_cannot_change_the_replacement(cx: &mut TestAppContext) {
    for (before, after) in UPDATES {
        let rig = Rig::new(cx, before);
        let handle = rig.pair.second(cx);
        let old = rig.pair.block(handle.window_id()).unwrap();
        let slot = old.current().unwrap();
        let requests = list_requests(cx, &old);
        rig.refresh(cx, ITEMS);
        rig.received(cx, &[("first", ITEMS, 0, 2)]);
        rig.route(cx, rig.request(&old, TILES, 0, 2));
        let sent = [("first", ITEMS, 0, 2), ("first", TILES, 0, 2)];
        rig.received(cx, &sent);
        assert_eq!(requests.get(), 1);
        rig.answer(0, None);
        rig.answer(1, Some(rows(0, &["expired", "old-tail"])));
        assert_eq!(old.rows.borrow().len(), 2);
        rig.replace(after);
        assert!(slot.active() && slot.render_owner().is_none());
        rig.received(cx, &sent);
        assert!(old.rows.borrow().is_empty());
        assert_eq!(requests.get(), 1);
        expect(cx, &old, &[], &["expired", "old-tail"]);
        let next = rig.pair.second(cx);
        let current = rig.pair.block(next.window_id()).unwrap();
        expect(cx, &current, &[], &["expired"]);
        assert!(current.rows.borrow().is_empty());
        handle.update(cx, |_, window, _| window.remove_window()).unwrap();
        rig.close(cx, next);
    }
}

fn keep_reply(block: &Block) {
    let tasks = block.rows.take();
    assert_eq!(tasks.len(), 1);
    tasks.into_values().next().unwrap().detach();
}

#[gpui::test]
fn the_other_window_finishes_while_the_first_closes_and_reopens(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let a = rig.pair.second(cx);
        let b = rig.pair.original(cx);
        let first = rig.pair.block(a.window_id()).unwrap();
        let other = rig.pair.block(b.window_id()).unwrap();
        assert_ne!(first.local, other.local);
        let ask = ("first", ITEMS, 0, 2);
        rig.route(cx, rig.request(&first, ITEMS, 0, 2));
        rig.received(cx, &[ask]);
        rig.route(cx, rig.request(&other, ITEMS, 0, 2));
        rig.received(cx, &[ask; 2]);
        rig.answer(1, Some(rows(0, &["other", "other-tail"])));
        rig.received(cx, &[ask; 2]);
        expect(cx, &other, &["other", "other-tail"], &["expired"]);
        expect(cx, &first, &[], &["other"]);
        assert!(other.rows.borrow().is_empty());
        let late = rig.request(&first, ITEMS, 0, 2);
        keep_reply(&first);
        a.update(cx, |_, window, _| window.remove_window()).unwrap();
        rig.pair.wait(cx, |_| !first.active());
        let again = rig.pair.second(cx);
        let reopened = rig.pair.block(again.window_id()).unwrap();
        assert_ne!(first.page.entity_id(), reopened.page.entity_id());
        rig.route(cx, late);
        rig.route(cx, rig.request(&reopened, ITEMS, 0, 2));
        rig.received(cx, &[ask; 3]);
        rig.answer(0, Some(rows(0, &["expired"])));
        rig.received(cx, &[ask; 3]);
        assert_eq!(reopened.rows.borrow().len(), 1);
        rig.answer(2, Some(rows(0, &["again", "again-tail"])));
        rig.received(cx, &[ask; 3]);
        expect(cx, &reopened, &["again", "again-tail"], &["other", "expired"]);
        expect(cx, &other, &["other"], &["again", "expired"]);
        b.update(cx, |_, window, _| window.remove_window()).unwrap();
        rig.close(cx, again);
    }
}

#[gpui::test]
fn redrawing_the_same_slot_retires_both_queued_and_sent_ranges(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let handle = rig.pair.second(cx);
        let block = rig.pair.block(handle.window_id()).unwrap();
        let before = block.request.get();
        let late = rig.request(&block, ITEMS, 0, 2);
        let ask = ("first", ITEMS, 0, 2);
        rig.route(cx, rig.request(&block, ITEMS, 0, 2));
        rig.received(cx, &[ask]);
        keep_reply(&block);
        rig.route(cx, rig.request(&block, TILES, 0, 2));
        handle.update(cx, |second, _, cx| second.type_caption(Some("draft"), cx)).unwrap();
        rig.pair.wait(cx, |_| rig.pair.caption(handle.window_id()) == Some(json!("draft")));
        assert!(Rc::ptr_eq(&block, &rig.pair.block(handle.window_id()).unwrap()));
        assert_ne!(before, block.request.get());
        rig.route(cx, late);
        rig.route(cx, rig.request(&block, ITEMS, 0, 2));
        rig.received(cx, &[ask; 2]);
        rig.answer(0, Some(rows(0, &["expired"])));
        rig.received(cx, &[ask; 2]);
        assert_eq!(block.rows.borrow().len(), 1);
        expect(cx, &block, &[], &["expired"]);
        rig.answer(1, Some(rows(0, &["current", "tail"])));
        rig.received(cx, &[ask; 2]);
        expect(cx, &block, &["current", "tail"], &["expired"]);
        assert!(block.rows.borrow().is_empty());
        rig.close(cx, handle);
    }
}

#[gpui::test]
fn repeating_the_same_start_does_not_give_a_late_reply_the_next_task(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let handle = rig.pair.second(cx);
        let block = rig.pair.block(handle.window_id()).unwrap();
        let requests = list_requests(cx, &block);
        let ask = ("first", ITEMS, 0, 2);
        rig.refresh(cx, ITEMS);
        rig.received(cx, &[ask]);
        keep_reply(&block);
        rig.route(cx, rig.request(&block, ITEMS, 0, 2));
        rig.received(cx, &[ask; 2]);
        keep_reply(&block);
        rig.route(cx, rig.request(&block, ITEMS, 0, 2));
        rig.received(cx, &[ask; 3]);
        rig.answer(0, Some(rows(0, &["expired"])));
        rig.answer(1, None);
        rig.received(cx, &[ask; 3]);
        assert_eq!(requests.get(), 1);
        expect(cx, &block, &[], &["expired"]);
        assert_eq!(block.rows.borrow().len(), 1);
        rig.answer(2, Some(rows(0, &["current", "tail"])));
        rig.received(cx, &[ask; 3]);
        expect(cx, &block, &["current", "tail"], &["expired"]);
        assert!(block.rows.borrow().is_empty());
        rig.close(cx, handle);
    }
}

#[gpui::test]
fn refreshing_one_list_keeps_the_grid_and_ignores_late_events_and_failures(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let handle = rig.pair.second(cx);
        let block = rig.pair.block(handle.window_id()).unwrap();
        let ask = ("first", ITEMS, 0, 2);
        let grid = ("first", TILES, 0, 2);
        rig.refresh(cx, ITEMS);
        rig.received(cx, &[ask]);
        keep_reply(&block);
        let stale = rig.request(&block, ITEMS, 0, 2);
        rig.route(cx, rig.request(&block, TILES, 0, 2));
        rig.received(cx, &[ask, grid]);
        rig.refresh(cx, ITEMS);
        rig.route(cx, stale);
        rig.received(cx, &[ask, grid, ask]);
        assert_eq!(block.rows.borrow().len(), 2);
        rig.answer(0, None);
        rig.answer(1, Some(rows(0, &["tile", "tile-tail"])));
        rig.received(cx, &[ask, grid, ask]);
        expect(cx, &block, &["tile"], &[]);
        assert_eq!(block.rows.borrow().len(), 1);
        rig.answer(2, Some(rows(0, &["current", "tail"])));
        rig.received(cx, &[ask, grid, ask]);
        expect(cx, &block, &["tile", "current", "tail"], &[]);
        assert!(block.rows.borrow().is_empty());
        rig.close(cx, handle);
    }
}

#[gpui::test]
fn only_a_current_failure_retries_then_both_ranges_load(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        for list in [ITEMS, TILES] {
            let rig = Rig::new(cx, kind);
            let handle = rig.pair.second(cx);
            let block = rig.pair.block(handle.window_id()).unwrap();
            let ask = ("first", list, 0, 2);
            rig.refresh(cx, list);
            rig.received(cx, &[ask]);
            rig.answer(0, None);
            rig.received(cx, &[ask; 2]);
            assert_eq!(block.rows.borrow().len(), 1);
            rig.answer(1, Some(rows(0, &["head"])));
            let sent = [ask, ask, ("first", list, 1, 2)];
            rig.received(cx, &sent);
            expect(cx, &block, &["head"], &["tail"]);
            rig.answer(2, Some(rows(1, &["tail"])));
            rig.received(cx, &sent);
            expect(cx, &block, &["head", "tail"], &[]);
            assert!(block.rows.borrow().is_empty());
            rig.close(cx, handle);
        }
    }
}

#[gpui::test]
fn only_the_latest_queued_start_runs_and_other_segments_can_finish_first(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let handle = rig.pair.second(cx);
        let block = rig.pair.block(handle.window_id()).unwrap();
        let head = ("first", ITEMS, 0, 1);
        let tail = ("first", ITEMS, 1, 2);
        rig.route(cx, rig.request(&block, ITEMS, 0, 2));
        rig.route(cx, rig.request(&block, ITEMS, 0, 1));
        rig.received(cx, &[head]);
        rig.route(cx, rig.request(&block, ITEMS, 1, 2));
        rig.received(cx, &[head, tail]);
        rig.answer(1, Some(rows(1, &["tail"])));
        rig.received(cx, &[head, tail]);
        expect(cx, &block, &["tail"], &["head"]);
        assert_eq!(block.rows.borrow().len(), 1);
        rig.answer(0, Some(rows(0, &["head"])));
        rig.received(cx, &[head, tail]);
        expect(cx, &block, &["head", "tail"], &[]);
        assert!(block.rows.borrow().is_empty());
        rig.close(cx, handle);
    }
}

#[gpui::test]
fn bad_ranges_and_rejected_controls_stop_after_one_retry_until_refresh(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let handle = rig.pair.second(cx);
        let block = rig.pair.block(handle.window_id()).unwrap();
        let ask = ("first", ITEMS, 0, 2);
        rig.refresh(cx, ITEMS);
        rig.received(cx, &[ask]);
        rig.answer(0, Some(rows(1, &["wrong-start"])));
        rig.received(cx, &[ask; 2]);
        rig.answer(1, Some(rows(0, &[ITEMS, "conflict"])));
        rig.received(cx, &[ask; 2]);
        assert!(block.rows.borrow().is_empty());
        expect(cx, &block, &[], &["wrong-start", ITEMS, "conflict"]);
        rig.refresh(cx, ITEMS);
        rig.received(cx, &[ask; 3]);
        rig.answer(2, Some(rows(0, &["head", "tail"])));
        rig.received(cx, &[ask; 3]);
        expect(cx, &block, &["head", "tail"], &["wrong-start", ITEMS, "conflict"]);
        rig.close(cx, handle);
    }
}

#[test]
fn paged_status_text_uses_the_receiving_forms_draft() {
    let status = Field::new("caption", "标签", Control::status("saved".into(), Tone::Plain));
    let row = row_item("one", "第一行").meta(form([Section::new(vec![status])]));
    for value in ["draft-a", "draft-b"] {
        let mut rows = [row.clone()];
        prepare_rows(&mut rows, Some(&Draft::from([("caption".into(), json!(value))])));
        let Node::Form(form) = &rows[0].meta[0] else { panic!() };
        assert!(matches!(&form.sections[0].rows[0].control, Control::Status { text, .. } if text == value));
    }
}

#[gpui::test]
fn reinstalling_before_the_plugin_answers_does_not_retry_on_the_new_copy(cx: &mut TestAppContext) {
    for (before, after) in UPDATES {
        let rig = Rig::new(cx, before);
        let handle = rig.pair.second(cx);
        let old = rig.pair.block(handle.window_id()).unwrap();
        let requests = list_requests(cx, &old);
        rig.refresh(cx, ITEMS);
        let ask = ("first", ITEMS, 0, 2);
        rig.received(cx, &[ask]);
        assert_eq!(requests.get(), 1);
        rig.pair.runtime.block_on(rig.pair.world.kernel.uninstall(ID, false)).unwrap();
        rig.replace(after);
        rig.received(cx, &[ask]);
        assert_eq!(requests.get(), 1);
        assert!(old.rows.borrow().is_empty());
        let entry = rig.pair.entry();
        handle.update(cx, |second, window, cx| second.show(vec![entry], window, cx)).unwrap();
        rig.pair.wait(cx, |_| rig.pair.page(handle.window_id()).is_some());
        let current = rig.pair.block(handle.window_id()).unwrap();
        rig.refresh(cx, ITEMS);
        let both = [ask, ("next", ITEMS, 0, 2)];
        rig.received(cx, &both);
        rig.answer(1, Some(rows(0, &["recovered", "tail"])));
        rig.received(cx, &both);
        expect(cx, &old, &[], &["recovered", "tail"]);
        expect(cx, &current, &["recovered", "tail"], &[]);
        rig.close(cx, handle);
    }
}
