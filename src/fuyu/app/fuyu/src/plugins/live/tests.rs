use std::{cell::RefCell, rc::Rc, time::Duration};

use futures::channel::oneshot;
use fuyu_view::{Amount, Control, Field, Node, Section, column, form, progress, slider};
use gpui::{AppContext, TestAppContext};

use super::*;
use crate::offer::fake;

type Sent = (At, f64, Option<f32>, bool);

struct Rig {
    bridge: Rc<Bridge>,
    name: &'static str,
    sent: Rc<RefCell<Vec<Sent>>>,
    hold: Rc<RefCell<Option<oneshot::Receiver<()>>>>,
}

impl Rig {
    fn new(name: &'static str) -> Self {
        Self { bridge: Bridge::new(false).0, name, sent: Rc::default(), hold: Rc::default() }
    }

    fn watch(&self, at: &At, page: Entity<Page>, from: f64) {
        let mut bindings = self.bridge.bindings.borrow_mut();
        bindings.clock += 1;
        let binding = bindings.clock;
        let source = bindings.channels.entry(key(&at.plugin, self.name)).or_default();
        source.watch(at, &page, binding);
        source.now = Some(Live::number(from));
        self.bridge.views.borrow_mut().insert(at.clone(), page);
        self.bridge.shown.borrow_mut().insert(at.clone());
    }

    fn open(&self, plugin: &str, id: &str, from: f64, cx: &mut TestAppContext) -> At {
        let at = At::new(plugin, Point::Window, id);
        let page = cx.new(|_| Page::new(|_| {}));
        draw(&page, plain(self.name), cx);
        self.watch(&at, page, from);
        at
    }

    fn send(&self, at: &At, value: f64, finished: bool, cx: &mut TestAppContext) {
        cx.update(|cx| self.enqueue(at, value, finished, cx));
    }

    fn enqueue(&self, at: &At, value: f64, finished: bool, cx: &mut App) {
        let page = self.bridge.element(at).unwrap();
        let writer = page.read(cx).writers().active().next().unwrap().clone();
        self.submit(at, writer, value, finished, cx);
    }

    fn submit(&self, at: &At, writer: Arc<str>, value: f64, finished: bool, cx: &mut App) {
        let channel = key(&at.plugin, self.name);
        let (sent, hold) = (self.sent.clone(), self.hold.clone());
        let input = self.bridge.input(at, &channel, writer, value, finished, cx).unwrap();
        self.bridge.queue(channel, input, cx, async move |_: &Key, input: Input| {
            sent.borrow_mut().push((input.at, input.value, input.from, input.finished));
            let waiting = hold.borrow_mut().take();
            if let Some(waiting) = waiting {
                waiting.await.unwrap();
            }
            true
        });
    }

    fn hide(&self, at: &At, cx: &mut TestAppContext) {
        self.bridge.shown.borrow_mut().remove(at);
        cx.update(|cx| self.bridge.unbind(at, cx));
    }
}

fn plain(name: &str) -> Node {
    slider("音量", 0.0, 1.0, 0.1).bind(name).on("volume").into()
}

fn draw(page: &Entity<Page>, tree: Node, cx: &mut TestAppContext) {
    let owner = cx.add_window(|_, _| Page::new(|_| {}));
    cx.update(|cx| owner.update(cx, |_, window, cx| {
        page.update(cx, |page, cx| page.set(tree, window, cx));
    }).unwrap());
}

fn later(ms: u64, cx: &mut TestAppContext) {
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

#[gpui::test]
fn removing_the_only_writer_does_not_turn_an_observer_into_a_writer(cx: &mut TestAppContext) {
    let rig = Rig::new(AUDIO);
    let a = rig.open("one", "a", 0.1, cx);
    let b = rig.open("one", "b", 0.1, cx);
    rig.send(&a, 0.8, false, cx);
    later(5, cx);
    rig.hide(&a, cx);
    later(11, cx);
    assert!(rig.sent.borrow().is_empty());
    rig.send(&b, 0.3, false, cx);
    later(5, cx);
    rig.hide(&b, cx);
    later(11, cx);
    assert!(rig.sent.borrow().is_empty());
}

#[gpui::test]
fn closing_one_window_keeps_the_other_windows_level_and_start(cx: &mut TestAppContext) {
    let rig = Rig::new(AUDIO);
    let a = rig.open("one", "a", 0.1, cx);
    rig.send(&a, 0.8, false, cx);
    later(5, cx);
    let b = rig.open("two", "b", 0.7, cx);
    rig.send(&b, 0.4, false, cx);
    rig.send(&b, 0.3, false, cx);
    rig.hide(&a, cx);
    cx.update(|cx| rig.bridge.level(Level { name: AUDIO, generation: 0, value: Some(0.2), writable: true }, cx));
    later(10, cx);
    assert!(rig.sent.borrow().is_empty());
    later(1, cx);
    assert_eq!(*rig.sent.borrow(), [(b, 0.3, Some(0.7), false)]);
}

#[gpui::test]
fn an_old_timer_cannot_take_or_remove_a_reopened_windows_write(cx: &mut TestAppContext) {
    let rig = Rig::new(SCREEN);
    let a = rig.open("one", "a", 0.1, cx);
    rig.send(&a, 0.8, false, cx);
    later(5, cx);
    rig.hide(&a, cx);
    let reopened = rig.open("one", "a", 0.6, cx);
    rig.send(&reopened, 0.3, false, cx);
    later(11, cx);
    assert!(rig.sent.borrow().is_empty());
    later(5, cx);
    assert_eq!(*rig.sent.borrow(), [(reopened, 0.3, Some(0.6), false)]);
}

#[gpui::test]
fn only_an_uninterrupted_binding_survives_redraws(cx: &mut TestAppContext) {
    let rig = Rig::new("position");
    let a = rig.open("one", "a", 0.1, cx);
    let page = rig.bridge.element(&a).unwrap();
    rig.send(&a, 0.8, false, cx);
    later(5, cx);
    rig.watch(&a, cx.new(|_| Page::new(|_| {})), 0.3);
    rig.watch(&a, page.clone(), 0.4);
    later(11, cx);
    assert!(rig.sent.borrow().is_empty());
    rig.send(&a, 0.7, false, cx);
    later(5, cx);
    rig.bridge.bindings.borrow_mut().retain(&a, &["other".into()]);
    rig.watch(&a, page.clone(), 0.5);
    later(11, cx);
    assert!(rig.sent.borrow().is_empty());
    rig.send(&a, 0.6, false, cx);
    later(5, cx);
    draw(&page, slider("进度", 0.0, 1.0, 0.2).bind("position").on("volume").into(), cx);
    rig.watch(&a, page, 0.2);
    later(11, cx);
    assert_eq!(*rig.sent.borrow(), [(a, 0.6, Some(0.5), false)]);
}

#[gpui::test]
fn a_read_only_or_unknown_interval_drops_unwritten_moves(cx: &mut TestAppContext) {
    let rig = Rig::new(SCREEN);
    let a = rig.open("one", "a", 0.4, cx);
    for (value, writable) in [(Some(0.5), false), (None, true)] {
        let page = rig.bridge.element(&a).unwrap();
        let old = cx.update(|cx| page.read(cx).writers().active().next().unwrap().clone());
        rig.send(&a, 0.8, false, cx);
        later(5, cx);
        cx.update(|cx| {
            rig.bridge.level(Level { name: SCREEN, generation: 0, value, writable }, cx);
            rig.bridge.level(Level { name: SCREEN, generation: 0, value: Some(0.6), writable: true }, cx);
            assert!(rig.bridge.input(&a, &key(&a.plugin, SCREEN), old, 0.9, true, cx).is_none());
        });
        later(11, cx);
        assert!(rig.sent.borrow().is_empty());
    }
}

#[gpui::test]
fn losing_the_newest_page_skips_only_its_input(cx: &mut TestAppContext) {
    let rig = Rig::new(AUDIO);
    let b = rig.open("one", "b", 0.7, cx);
    rig.send(&b, 0.3, false, cx);
    later(5, cx);
    let a = rig.open("one", "a", 0.1, cx);
    rig.send(&a, 0.8, false, cx);
    let _old = rig.bridge.views.borrow_mut().insert(a, cx.new(|_| Page::new(|_| {})));
    later(11, cx);
    assert_eq!(*rig.sent.borrow(), [(b, 0.3, Some(0.7), false)]);
}

#[gpui::test]
fn finishing_a_drag_keeps_the_last_value_ahead_of_the_next_drag(cx: &mut TestAppContext) {
    let rig = Rig::new(AUDIO);
    let a = rig.open("one", "a", 0.1, cx);
    rig.send(&a, 0.4, false, cx);
    rig.send(&a, 0.5, false, cx);
    later(5, cx);
    rig.send(&a, 0.2, true, cx);
    rig.hide(&a, cx);
    let b = rig.open("two", "b", 0.7, cx);
    rig.send(&b, 0.6, false, cx);
    later(11, cx);
    assert_eq!(rig.sent.take(), [(a, 0.2, Some(0.1), true)]);
    later(16, cx);
    assert_eq!(rig.sent.take(), [(b, 0.6, Some(0.7), false)]);
}

#[gpui::test]
fn a_custom_release_reaches_the_kernel_immediately_without_a_late_move(cx: &mut TestAppContext) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let world = runtime.block_on(async {
        let world = fake::World::new();
        world.fakes.script("slider", fake::quiet);
        let points = r#"points = [{ kind = "island.page/v2", id = "p", title = { zh = "页", en = "Page" } }]"#;
        world.install("@a/one", "slider", points).await;
        world.up("@a/one").await;
        world
    });
    let rig = Rig::new("position");
    rig.bridge.kernel.replace(Some(world.kernel.clone()));
    let at = At::new("@a/one", Point::IslandPage, "p");
    let page = cx.new(|_| Page::new(|_| {}));
    draw(&page, plain("position"), cx);
    let channel = cx.update(|cx| page.read(cx).writers().active().next().unwrap().clone());
    let entity = page.entity_id();
    rig.watch(&at, page.clone(), 0.1);
    let send = |value, final_value, cx: &mut TestAppContext| {
        let event = app_render::Event::Drive { channel: channel.clone(), value, final_value };
        cx.update(|cx| rig.bridge.heard(at.clone(), entity, 0, event, cx));
    };
    let heard = || {
        runtime.block_on(world.kernel.render(&at.plugin, at.surface.clone(), fuyu_api::Frame::default())).unwrap();
        fake::lock(&world.fakes.heard).iter().filter_map(|(_, text)| match serde_json::from_str(text).unwrap() {
            fuyu_api::Inbound::Drive { value, final_value, .. } => Some((value, final_value)),
            _ => None,
        }).collect::<Vec<_>>()
    };
    send(0.8, false, cx);
    later(5, cx);
    send(0.3, true, cx);
    assert_eq!(heard(), [(0.3, true)]);
    send(0.6, false, cx);
    later(11, cx);
    assert_eq!(heard(), [(0.3, true)]);
    later(5, cx);
    assert_eq!(heard(), [(0.3, true), (0.6, false)]);
    send(0.7, false, cx);
    draw(&page, progress("读数", Amount::Live("position".into())).into(), cx);
    draw(&page, plain("position"), cx);
    send(0.9, true, cx);
    later(16, cx);
    assert_eq!(heard(), [(0.3, true), (0.6, false)]);
    runtime.block_on(world.kernel.close());
}

#[gpui::test]
fn two_writers_share_a_reading_but_not_a_pending_move(cx: &mut TestAppContext) {
    cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
    let rig = Rig::new(AUDIO);
    let at = rig.open("one", "a", 0.1, cx);
    let page = rig.bridge.element(&at).unwrap();
    let tree = |bind: &str, disabled: &str| {
        let control = Control::slider(0.1, 0.0, 1.0, 0.1, bind.into());
        let field = Field::new("level", "音量", control).with_disabled(disabled.into());
        column([plain(AUDIO), form([Section::new(vec![field])]).on("set").into(), progress("读数", Amount::Live(AUDIO.into())).into()]).into()
    };
    let b = cx.update(|cx| page.read(cx).writers().active().next().unwrap().clone());
    draw(&page, tree(AUDIO, ""), cx);
    let a = cx.update(|cx| {
        let a = page.read(cx).writers().active().find(|other| !Arc::ptr_eq(other, &b)).unwrap().clone();
        rig.submit(&at, b.clone(), 0.3, false, cx);
        rig.submit(&at, a.clone(), 0.8, false, cx);
        a
    });
    later(5, cx);
    draw(&page, tree(SCREEN, ""), cx);
    draw(&page, tree(AUDIO, ""), cx);
    cx.update(|cx| {
        assert!(rig.bridge.input(&at, &key(&at.plugin, AUDIO), a, 0.9, true, cx).is_none());
    });
    later(11, cx);
    assert_eq!(rig.sent.take(), [(at.clone(), 0.3, Some(0.1), false)]);
    let current = cx.update(|cx| page.read(cx).writers().active().find(|other| !Arc::ptr_eq(other, &b)).unwrap().clone());
    cx.update(|cx| rig.submit(&at, current, 0.6, false, cx));
    draw(&page, tree(AUDIO, "只读"), cx);
    later(16, cx);
    assert!(rig.sent.borrow().is_empty());
    cx.update(|cx| rig.submit(&at, b, 0.7, false, cx));
    let reading = Node::from(progress("读数", Amount::Live(AUDIO.into())));
    draw(&page, column([reading, fuyu_view::preview("缩图", 100, 50, plain(AUDIO)).into()]).into(), cx);
    assert_eq!(cx.update(|cx| page.read(cx).channels()), [AUDIO]);
    assert_eq!(cx.update(|cx| page.read(cx).writers().active().count()), 0);
    later(16, cx);
    assert!(rig.sent.borrow().is_empty());
}

#[gpui::test]
fn stopping_the_first_plugin_cannot_send_the_next_move_early(cx: &mut TestAppContext) {
    let rig = Rig::new(AUDIO);
    let a = rig.open("one", "a", 0.7, cx);
    let b = rig.open("two", "b", 0.7, cx);
    cx.update(|cx| {
        rig.enqueue(&a, 0.1, true, cx);
        rig.enqueue(&b, 0.3, false, cx);
        rig.bridge.stop_live(&a.plugin, cx);
    });
    later(15, cx);
    assert!(rig.sent.borrow().is_empty());
    later(1, cx);
    assert_eq!(rig.sent.take(), [(b, 0.3, Some(0.7), false)]);
}

#[gpui::test]
fn an_in_flight_write_stays_serial_and_the_following_wait_can_be_cancelled(cx: &mut TestAppContext) {
    let rig = Rig::new(AUDIO);
    let (release, waiting) = oneshot::channel();
    rig.hold.replace(Some(waiting));
    let a = rig.open("one", "a", 0.1, cx);
    rig.send(&a, 0.8, false, cx);
    later(16, cx);
    assert_eq!(rig.sent.take(), [(a.clone(), 0.8, Some(0.1), false)]);
    rig.hide(&a, cx);
    let b = rig.open("two", "b", 0.7, cx);
    rig.send(&b, 0.6, false, cx);
    later(16, cx);
    assert!(rig.sent.borrow().is_empty());
    release.send(()).unwrap();
    later(5, cx);
    let c = rig.open("three", "c", 0.4, cx);
    rig.send(&c, 0.3, false, cx);
    cx.update(|cx| rig.bridge.stop_live(&b.plugin, cx));
    later(11, cx);
    assert_eq!(rig.sent.take(), [(c, 0.3, Some(0.4), false)]);
}

#[test]
fn late_samples_cannot_rewind_or_cross_plugins() {
    let one = key(&Arc::from("one"), "position");
    let two = key(&Arc::from("two"), "position");
    let mut bindings = Bindings::default();
    let channel = bindings.channels.entry(one.clone()).or_default();
    assert!(channel.put(3, LiveValue::Number(7.0)));
    assert!(!channel.put(1, LiveValue::Number(0.0)));
    assert!(!channel.put(4, LiveValue::Samples(vec![0.0; 1025])));
    assert!(bindings.channels.entry(two).or_default().put(1, LiveValue::Number(2.0)));
    assert_eq!(bindings.channels[&one].now, Some(Live::number(7.0)));
}
