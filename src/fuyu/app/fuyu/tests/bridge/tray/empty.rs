use std::sync::{Mutex, atomic::AtomicBool};

use app_kernel::News;
use app_shell_core::tray::{CardOffer, turn_card};
use fuyu_api::{Failure, Surface, UserAct};
use serde_json::Value;

use super::*;

const A: &str = "@a/first";
const B: &str = "@b/second";
const C: &str = "@c/third";
const D: &str = "@d/fourth";
const E: &str = "@e/fifth";
const OPT: &str = ", hide_when_empty = true";
const ID: &str = "tray-slot";
const BOTH: [bool; 2] = [false, true];

fn tree(node: impl Into<Node>) -> Value {
    serde_json::to_value(node.into()).unwrap()
}

fn blank(node: bool) -> Value {
    if node {
        json!({"stack":{"children":[]}})
    } else {
        tree(fuyu_view::column::<Node>([]))
    }
}

fn body(name: &str) -> Value {
    tree(fuyu_view::text(name.to_owned()))
}

#[derive(Clone)]
struct Author {
    plugin: &'static str,
    answer: Arc<Mutex<Value>>,
    after_hide: Arc<Mutex<Option<Value>>>,
    delay: Arc<AtomicBool>,
}

impl Author {
    fn reply(&self, next: Value) {
        *fake::lock(&self.answer) = next;
    }

    fn script(&self) -> fake::Act {
        let author = self.clone();
        let mut held = None;
        Box::new(move |message, out| {
            match message {
                Inbound::Start(start) => out.done(start.id, json!({"serves": []})),
                Inbound::Stop { id } => out.done(*id, json!(null)),
                Inbound::Visible { surface, visible: false } => {
                    if let Some(answer) = fake::lock(&author.after_hide).take() {
                        author.reply(answer);
                        out.said.push(Outbound::Changed { surface: surface.clone(), list: None });
                    }
                }
                Inbound::Render { id, surface, frame } => {
                    assert_eq!(surface, &Surface::new(Point::Tray, ID));
                    assert_eq!((frame.width, frame.height), CARD_ROOM);
                    let value = fake::lock(&author.answer).clone();
                    if author.delay.swap(false, Ordering::SeqCst) {
                        held = Some((*id, value));
                    } else if value.is_null() {
                        out.said.push(Outbound::Failed { id: *id, failure: Failure::new("failed", "declined") });
                    } else {
                        out.done(*id, value);
                    }
                }
                Inbound::Act { .. } => {
                    let (id, value) = held.take().expect("a delayed render");
                    out.done(id, value);
                }
                _ => {}
            }
            Ok(())
        })
    }

    fn counts(&self, world: &fake::World) -> (usize, usize, usize) {
        (world.heard(self.plugin, r#""render":"#), seen(world, self.plugin, ID, true), seen(world, self.plugin, ID, false))
    }

    fn changed(&self, desk: &mut Desk, cx: &mut TestAppContext, answer: Value) {
        self.reply(answer);
        desk.change(self.plugin, Surface::new(Point::Tray, ID), cx);
    }

    fn release(&self, desk: &Desk) {
        desk.rig.world.kernel.act(self.plugin, Surface::new(Point::Tray, ID), UserAct::default());
    }
}

struct Desk {
    rig: Rig,
    card: Entity<TrayCard>,
    node: bool,
}

fn settings(plugins: &[&str]) -> TraySettings {
    TraySettings {
        visible: true,
        style: TrayStyle::Entry,
        cards: plugins.iter().map(|id| id.to_string()).collect(),
    }
}

impl Desk {
    fn new(node: bool, cx: &mut TestAppContext) -> Self {
        let rig = Rig::with(cx, cards, &[], |_| {});
        rig.world.fakes.node.store(true, Ordering::SeqCst);
        let card = cx.update(|cx| {
            let card = cx.new(|cx| TrayCard::headless(rig.bridge.clone(), vec![display()], (1710, 1060), cx));
            rig.bridge.set_tray(card.clone(), cx);
            card
        });
        Self { rig, card, node }
    }

    fn add(&self, plugin: &'static str, name: &str, opt: &str, answer: Value) -> Author {
        self.add_named(plugin, name, name, opt, answer)
    }

    fn add_named(&self, plugin: &'static str, name: &str, title: &str, opt: &str, answer: Value) -> Author {
        let author = Author {
            plugin,
            answer: Arc::new(Mutex::new(answer)),
            after_hide: Arc::default(),
            delay: Arc::default(),
        };
        let script = author.clone();
        self.rig.world.fakes.script(name, move || script.script());
        let entry = format!(r#"{{ kind = "tray.card/v2", id = "{ID}", title = {{ zh = "heading-{title}", en = "{title}" }}{opt} }}"#);
        install_pages(&self.rig, plugin, name, self.node, &format!("points = [{entry}]"));
        let installed = self.rig.world.kernel.plugins().into_iter().find(|one| &*one.id == plugin).unwrap();
        let manifest = installed.manifest.unwrap();
        assert_eq!(manifest.runtime.as_str(), if self.node { "node" } else { "rust" });
        assert_eq!(manifest.points[0].extra.get("hide_when_empty") == Some(&Value::Bool(true)), opt == OPT);
        author
    }

    fn select(&self, order: &[&str], cx: &mut TestAppContext) {
        self.card.update(cx, |card, cx| card.set_settings(settings(order), cx));
        cx.run_until_parked();
    }

    fn start(&mut self, order: &[&str], cx: &mut TestAppContext) {
        self.select(order, cx);
        self.rig.ready(cx);
        self.rig.frame(cx);
        self.open(cx);
    }

    fn open(&self, cx: &mut TestAppContext) {
        self.card.update(cx, |card, cx| card.clicked(icon(), cx));
        cx.run_until_parked();
        assert!(cx.read(|cx| self.card.read(cx).is_open(cx)));
    }

    fn change(&mut self, plugin: &str, surface: Surface, cx: &mut TestAppContext) {
        self.rig.told(cx, News::Changed { plugin: plugin.into(), surface, list: None });
    }

    fn expect(
        &mut self, author: &Author, counts: (usize, usize, usize), present: &[&str], absent: &[&str], cx: &mut TestAppContext,
    ) {
        let note = format!("{} node={} (renders, shown, hidden) {counts:?}", author.plugin, self.node);
        let frame = see_tray(&mut self.rig, cx, &note, |frame, world| {
            present.iter().all(|label| frame.contains(*label)) && absent.iter().all(|label| !frame.contains(*label))
                && !author.delay.load(Ordering::SeqCst) && author.counts(world) == counts
        });
        let positions: Vec<_> = present.iter().map(|label| frame.find(*label).unwrap()).collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]), "{note}: {frame}");
    }

    fn selection(&self, chosen: &[&str], visible: &[&str], cx: &TestAppContext) {
        cx.read(|cx| {
            let (_, selected, shown) = self.card.read(cx).card_selection(cx).unwrap();
            assert_eq!(selected, settings(chosen).cards);
            assert_eq!(shown.iter().map(|id| id.as_str()).collect::<Vec<_>>(), visible);
        });
    }

    fn finish(self, cx: &mut TestAppContext) {
        close_tray(self.rig, self.card, cx);
    }
}

#[gpui::test]
fn only_a_boolean_opt_in_on_the_tray_point_hides_an_unadorned_empty_column(cx: &mut TestAppContext) {
    for node in BOTH {
        let mut desk = Desk::new(node, cx);
        let a = desk.add(A, "alpha", OPT, body("normal-body"));
        let b = desk.add(B, "beta", "", blank(node));
        let c = desk.add(C, "gamma", ", hide_when_empty = false", blank(node));
        let d = desk.add(D, "delta", ", hide_when_empty = \"true\"", blank(node));
        let chosen = [A, B, C, D];
        desk.start(&chosen, cx);
        desk.expect(&a, (1, 1, 0), &["normal-body"], &[], cx);
        a.changed(&mut desk, cx, blank(node));
        desk.expect(&a, (2, 1, 1), &["heading-beta", "heading-gamma", "heading-delta"], &["heading-alpha", "normal-body"], cx);
        desk.selection(&chosen, &[B, C, D], cx);
        for author in [&b, &c, &d] {
            desk.expect(author, (1, 1, 0), &[], &[], cx);
        }
        desk.change(A, Surface::new(Point::Tray, "elsewhere"), cx);
        desk.change(A, Surface::new(Point::Tray, ID).with_instance(Some("second".into())), cx);
        desk.change(A, Surface::page(ID), cx);
        a.changed(&mut desk, cx, body("restored-body"));
        desk.expect(&a, (3, 2, 1), &["restored-body"], &["normal-body"], cx);
        desk.selection(&chosen, &chosen, cx);
        desk.finish(cx);
    }
}

#[gpui::test]
fn an_empty_row_a_decorated_stack_a_list_and_a_loading_view_each_restore_the_header(cx: &mut TestAppContext) {
    for node in BOTH {
        let mut desk = Desk::new(node, cx);
        let a = desk.add(A, "alpha", OPT, blank(node));
        desk.start(&[A], cx);
        let column = || fuyu_view::column::<Node>([]);
        for (index, answer) in [
            tree(fuyu_view::row::<Node>([])),
            tree(column().title("分组")),
            tree(column().on("go", "操作")),
            tree(column().padded()),
            tree(column().on_escape("close")),
            tree(fuyu_view::list("results", 0)),
            tree(fuyu_view::empty("正在加载").kind(fuyu_view::EmptyKind::Loading)),
        ].into_iter().enumerate() {
            let visit = index + 1;
            desk.expect(&a, (2 * visit - 1, visit, visit), &[], &["heading-alpha"], cx);
            a.changed(&mut desk, cx, answer);
            desk.expect(&a, (2 * visit, visit + 1, visit), &["heading-alpha"], &["重试"], cx);
            a.changed(&mut desk, cx, blank(node));
        }
        desk.expect(&a, (15, 8, 8), &[], &["heading-alpha"], cx);
        desk.finish(cx);
    }
}

#[gpui::test]
fn invalid_or_unavailable_is_retried_once_then_shows_the_host_retry_even_after_empty(cx: &mut TestAppContext) {
    for node in BOTH {
        let mut desk = Desk::new(node, cx);
        let a = desk.add(A, "alpha", OPT, blank(node));
        desk.start(&[A], cx);
        desk.expect(&a, (1, 1, 1), &[], &["heading-alpha"], cx);
        a.changed(&mut desk, cx, json!({"stack":{"children":42}}));
        desk.expect(&a, (3, 2, 1), &["插件发来的画面无法显示", "重试"], &[], cx);
        a.reply(body("after-retry"));
        press_in_tray(&mut desk.rig, cx, "重试");
        desk.expect(&a, (4, 2, 1), &["after-retry"], &["重试"], cx);
        a.changed(&mut desk, cx, blank(node));
        desk.expect(&a, (5, 2, 2), &[], &["heading-alpha", "after-retry"], cx);
        a.changed(&mut desk, cx, Value::Null);
        desk.expect(&a, (7, 3, 2), &["插件没能加载画面", "重试"], &[], cx);
        desk.finish(cx);
    }
}

#[gpui::test]
fn an_all_empty_popup_only_probes_selected_cards_when_open_and_cancels_rapid_toggles(cx: &mut TestAppContext) {
    for node in BOTH {
        let mut desk = Desk::new(node, cx);
        let a = desk.add(A, "alpha", OPT, blank(node));
        let b = desk.add(B, "beta", OPT, body("disabled-body"));
        desk.start(&[A], cx);
        desk.expect(&a, (1, 1, 1), &[], &["heading-alpha"], cx);
        desk.selection(&[A], &[], cx);
        b.changed(&mut desk, cx, body("not-selected"));
        desk.card.update(cx, |card, cx| card.close(cx));
        cx.run_until_parked();
        assert!(!cx.read(|cx| desk.card.read(cx).is_open(cx)));
        a.changed(&mut desk, cx, body("while-closed"));
        assert_eq!(a.counts(&desk.rig.world), (1, 1, 1));
        a.reply(blank(node));
        cx.executor().advance_clock(Duration::from_millis(401));
        desk.open(cx);
        desk.expect(&a, (2, 1, 1), &[], &["heading-alpha", "while-closed"], cx);
        desk.select(&[], cx);
        a.changed(&mut desk, cx, body("unchecked"));
        a.delay.store(true, Ordering::SeqCst);
        desk.select(&[A], cx);
        desk.expect(&a, (3, 1, 1), &[], &["unchecked"], cx);
        a.reply(body("selected-again"));
        desk.card.update(cx, |card, cx| {
            card.set_settings(settings(&[]), cx);
            card.set_settings(settings(&[A]), cx);
        });
        cx.run_until_parked();
        a.release(&desk);
        desk.expect(&a, (4, 2, 1), &["selected-again"], &["unchecked", "while-closed"], cx);
        desk.select(&[], cx);
        desk.expect(&a, (4, 2, 2), &[], &["heading-alpha"], cx);
        assert_eq!(b.counts(&desk.rig.world), (0, 0, 0));
        desk.finish(cx);
    }
}

#[gpui::test]
fn a_superseded_empty_or_non_empty_reply_never_changes_visibility(cx: &mut TestAppContext) {
    for node in BOTH {
        let mut desk = Desk::new(node, cx);
        let a = desk.add(A, "alpha", OPT, body("initial-body"));
        desk.start(&[A], cx);
        desk.expect(&a, (1, 1, 0), &["initial-body"], &[], cx);
        a.delay.store(true, Ordering::SeqCst);
        a.changed(&mut desk, cx, blank(node));
        desk.expect(&a, (2, 1, 0), &["initial-body"], &[], cx);
        a.changed(&mut desk, cx, body("newer-body"));
        a.release(&desk);
        desk.expect(&a, (3, 1, 0), &["newer-body"], &["initial-body"], cx);
        a.changed(&mut desk, cx, blank(node));
        desk.expect(&a, (4, 1, 1), &[], &["heading-alpha"], cx);
        a.delay.store(true, Ordering::SeqCst);
        a.changed(&mut desk, cx, body("superseded-body"));
        desk.expect(&a, (5, 1, 1), &[], &["heading-alpha"], cx);
        a.changed(&mut desk, cx, blank(node));
        a.release(&desk);
        desk.expect(&a, (6, 1, 1), &[], &["heading-alpha", "superseded-body"], cx);
        a.changed(&mut desk, cx, body("current-body"));
        desk.expect(&a, (7, 2, 1), &["current-body"], &["superseded-body"], cx);
        desk.finish(cx);
    }
}

#[gpui::test]
fn a_replacement_a_restart_and_a_different_kernel_do_not_inherit_empty(cx: &mut TestAppContext) {
    for node in BOTH {
        let mut desk = Desk::new(node, cx);
        let old = desk.add(A, "same", OPT, blank(node));
        desk.start(&[A], cx);
        desk.expect(&old, (1, 1, 1), &[], &["heading-same"], cx);
        let retained = desk.rig.world.kernel.plugins();
        let new = desk.add_named(A, "replacement", "same", OPT, body("replacement-body"));
        desk.expect(&new, (2, 2, 1), &["replacement-body"], &[], cx);
        drop(retained);
        new.changed(&mut desk, cx, blank(node));
        desk.expect(&new, (3, 2, 2), &[], &["heading-same"], cx);
        desk.rig.runtime.block_on(desk.rig.world.kernel.turn_off(A, Why::User)).unwrap();
        desk.rig.frame(cx);
        new.reply(body("after-restart"));
        desk.rig.runtime.block_on(desk.rig.world.kernel.turn_on(A)).unwrap();
        desk.rig.runtime.block_on(desk.rig.world.up(A));
        desk.expect(&new, (4, 3, 2), &["after-restart"], &[], cx);
        new.changed(&mut desk, cx, blank(node));
        desk.expect(&new, (5, 3, 3), &[], &["heading-same"], cx);
        let replacement = {
            let _inside = desk.rig.runtime.enter();
            fake::World::new()
        };
        let first = std::mem::replace(&mut desk.rig.world, replacement);
        desk.rig.world.fakes.node.store(true, Ordering::SeqCst);
        let fresh = desk.add(A, "same", OPT, body("other-kernel"));
        desk.rig.ready(cx);
        desk.expect(&fresh, (1, 1, 0), &["other-kernel"], &["after-restart"], cx);
        assert_eq!(new.counts(&first), (5, 3, 3));
        desk.rig.runtime.block_on(first.kernel.close());
        desk.finish(cx);
    }
}

#[gpui::test]
fn closing_during_recovery_and_uninstalling_with_data_kept_discard_the_old_body(cx: &mut TestAppContext) {
    for node in BOTH {
        let mut desk = Desk::new(node, cx);
        let a = desk.add(A, "alpha", OPT, blank(node));
        desk.start(&[A], cx);
        desk.expect(&a, (1, 1, 1), &[], &["heading-alpha"], cx);
        a.delay.store(true, Ordering::SeqCst);
        a.changed(&mut desk, cx, body("late-before-close"));
        desk.expect(&a, (2, 1, 1), &[], &["heading-alpha"], cx);
        desk.card.update(cx, |card, cx| card.close(cx));
        cx.run_until_parked();
        a.release(&desk);
        a.changed(&mut desk, cx, body("next-open"));
        cx.executor().advance_clock(Duration::from_millis(401));
        desk.open(cx);
        desk.expect(&a, (3, 2, 1), &["next-open"], &["late-before-close"], cx);
        a.changed(&mut desk, cx, blank(node));
        desk.expect(&a, (4, 2, 2), &[], &["heading-alpha"], cx);
        desk.rig.runtime.block_on(desk.rig.world.kernel.uninstall(A, true)).unwrap();
        desk.rig.frame(cx);
        desk.selection(&[A], &[], cx);
        let new = desk.add_named(A, "reinstalled", "alpha", OPT, body("reinstalled-body"));
        desk.expect(&new, (5, 3, 2), &["reinstalled-body"], &["late-before-close", "next-open"], cx);
        desk.selection(&[A], &[A], cx);
        desk.finish(cx);
    }
}

#[gpui::test]
fn the_hidden_card_can_request_its_own_recovery_through_the_kernel(cx: &mut TestAppContext) {
    for node in BOTH {
        let mut desk = Desk::new(node, cx);
        let a = desk.add(A, "alpha", OPT, blank(node));
        *fake::lock(&a.after_hide) = Some(body("author-redraw"));
        desk.start(&[A], cx);
        desk.expect(&a, (2, 2, 1), &["author-redraw"], &[], cx);
        desk.selection(&[A], &[A], cx);
        desk.finish(cx);
    }
}

#[gpui::test]
fn a_reinstalled_fourth_card_yields_to_the_original_order_and_a_waiting_tree_is_used_once(cx: &mut TestAppContext) {
    for node in BOTH {
        let mut desk = Desk::new(node, cx);
        let a = desk.add(A, "alpha", OPT, body("body-one"));
        let b = desk.add(B, "beta", OPT, body("body-two"));
        let c = desk.add(C, "gamma", OPT, body("body-three"));
        desk.add(D, "delta", OPT, body("old-four"));
        let e = desk.add(E, "last", OPT, body("body-five"));
        let four = [A, B, C, D];
        let five = [A, B, C, D, E];
        desk.select(&four, cx);
        desk.rig.ready(cx);
        desk.rig.frame(cx);
        let offers = |cx: &TestAppContext| cx.read(|cx| desk.card.read(cx).state().cards.iter()
            .map(|card| CardOffer { plugin: card.plugin.to_string(), empty: card.empty }).collect::<Vec<_>>());
        assert!(turn_card(&settings(&four).cards, &offers(cx), E, true).is_err());
        desk.rig.runtime.block_on(desk.rig.world.kernel.uninstall(D, true)).unwrap();
        desk.rig.frame(cx);
        let saved = turn_card(&settings(&four).cards, &offers(cx), E, true).unwrap();
        assert_eq!(saved, settings(&five).cards);
        desk.select(&five, cx);
        let d = desk.add(D, "reinstalled", OPT, body("body-four"));
        desk.rig.frame(cx);
        desk.open(cx);
        desk.expect(&b, (1, 1, 0), &["body-one", "body-two", "body-three", "body-four"], &["body-five"], cx);
        desk.selection(&five, &four, cx);
        assert_eq!(e.counts(&desk.rig.world), (0, 0, 0));
        b.changed(&mut desk, cx, blank(node));
        desk.expect(&e, (1, 1, 0), &["body-one", "body-three", "body-four", "body-five"], &["heading-beta"], cx);
        desk.expect(&b, (2, 1, 1), &[], &["body-two"], cx);
        desk.selection(&five, &[A, C, D, E], cx);
        b.changed(&mut desk, cx, body("back-two"));
        desk.expect(&b, (3, 2, 1), &["body-one", "back-two", "body-three", "body-four"], &["heading-last"], cx);
        desk.expect(&e, (1, 1, 1), &[], &["body-five"], cx);
        desk.selection(&five, &four, cx);
        b.changed(&mut desk, cx, blank(node));
        desk.expect(&e, (2, 2, 1), &["body-five"], &["back-two"], cx);
        e.changed(&mut desk, cx, blank(node));
        desk.expect(&e, (3, 2, 2), &[], &["heading-last"], cx);
        b.changed(&mut desk, cx, body("back-again"));
        desk.expect(&b, (5, 3, 2), &["back-again"], &["heading-last"], cx);
        e.changed(&mut desk, cx, body("waiting-five"));
        desk.rig.see_in(cx, "fifth offer recovered off screen", |_, rig| {
            rig.window.cx.read(|cx| desk.card.read(cx).state().cards.iter().any(|card| card.plugin == E && !card.empty))
        });
        desk.expect(&e, (4, 2, 2), &["back-again"], &["heading-last", "waiting-five"], cx);
        desk.selection(&five, &four, cx);
        b.changed(&mut desk, cx, blank(node));
        desk.expect(&b, (6, 3, 3), &[], &["heading-beta"], cx);
        desk.expect(&e, (4, 3, 2), &["body-one", "body-three", "body-four", "waiting-five"], &["back-again"], cx);
        desk.selection(&five, &[A, C, D, E], cx);
        for other in [a, c, d] {
            assert_eq!(other.counts(&desk.rig.world), (1, 1, 0));
        }
        desk.finish(cx);
    }
}
