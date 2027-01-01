use std::sync::{Arc, Mutex};

use app_kernel::Preferences;
use app_kit::{Lang, Spec, Theme};
use futures::channel::oneshot;
use fuyu_api::PluginRuntime;
use gpui::{Entity, KeyUpEvent, Keystroke, Modifiers, MouseButton, Role, TestAppContext, VisualTestContext, point, px, size};

use super::*;
use crate::{
    Desk, Doing, Hitch, OpenFresh, Seller, Shop, ShopListing, ShopReader, Stock,
    tests::{lock, screen::{nodes, press, press_across_a_menu, wait}, shop::good, words},
};

const RUST: &str = "demo/rust";
const NODE: &str = "demo/node";
const UPDATE: &str = "Update · ";
const CONFIRM: &str = "Confirm new source · ";

#[derive(Clone, Debug, PartialEq)]
struct Package {
    id: String,
    revision: u32,
    read: usize,
    agreed: bool,
}

type Reply = Result<String, PutError>;

#[derive(Default)]
struct Log {
    rows: Vec<(Good, Option<u32>)>,
    sent: Vec<Package>,
    replies: Vec<oneshot::Sender<Reply>>,
    reads: usize,
}

#[derive(Default)]
struct Stand {
    log: Mutex<Log>,
    read_only: bool,
}

fn changed(id: &str) -> Good {
    Good {
        title: words("同名", "Twin"),
        runtime: if id == NODE { PluginRuntime::Node } else { PluginRuntime::Rust },
        moved: Some(Moved::Repository),
        ..good(id, Some("1.0"))
    }
}

impl Stand {
    fn new(rows: Vec<(Good, Option<u32>)>) -> Arc<Self> {
        Arc::new(Self { log: Mutex::new(Log { rows, ..Log::default() }), ..Self::default() })
    }

    fn reply(&self, at: usize, result: Reply, cx: &mut VisualTestContext) {
        let _ = lock(&self.log).replies.remove(at).send(result);
        cx.run_until_parked();
    }

    fn expect(&self, requests: &[(&str, u32, bool)]) {
        let log = lock(&self.log);
        let sent: Vec<_> = log.sent.iter().map(|item| (item.id.as_str(), item.revision, item.agreed)).collect();
        assert_eq!(sent, requests);
    }
}

impl Seller for Stand {
    fn shop(&self) -> Shop {
        let goods = if self.read_only {
            vec![good("demo/read", None)]
        } else {
            vec![good("demo/unpaired", None)]
        };
        Shop { stock: Stock::Ready, goods, ..Shop::default() }
    }

    fn shop_reader(self: Arc<Self>) -> Option<ShopReader> {
        if self.read_only {
            return None;
        }
        let list = self.clone();
        Some(ShopReader::new(move || {
            let mut log = lock(&list.log);
            log.reads += 1;
            let read = log.reads;
            let rows = log.rows.iter().map(|(good, version)| {
                (good.clone(), version.map(|revision| Package { id: good.id.clone(), revision, read, agreed: false }))
            }).collect();
            ShopListing { stock: Stock::Ready, rows, by_itself: false, is_checking: false, checked: None, hitch: None }
        }, |a, b| a.id == b.id && a.revision == b.revision, |package| Package { agreed: true, ..package.clone() }, move |package| {
            let (send, receive) = oneshot::channel();
            let mut log = lock(&self.log);
            log.sent.push((*package).clone());
            log.replies.push(send);
            Box::pin(async move { receive.await.unwrap_or(Err(PutError::Unavailable)) })
        }))
    }

    fn put(&self, _: &str, _: bool) -> Doing { panic!("不应按编号安装") }
    fn check(&self) -> Doing { unreachable!() }
    fn update_by_itself(&self, _: bool) -> Result<(), String> { unreachable!() }
    fn take_betas(&self, _: &str, _: bool) -> Result<(), String> { unreachable!() }
    fn turned_on(&self) {}
}

fn desk(stand: &Arc<Stand>, dir: &tempfile::TempDir) -> Arc<Desk> {
    let desk = Arc::new(Desk::new(Preferences::open(dir.path().join("source.json")).0));
    desk.market_ready(stand.clone());
    desk
}

fn open<'a>(desk: Arc<Desk>, dir: &tempfile::TempDir, name: &str, app: &'a mut TestAppContext) -> (Entity<FreshSettings>, &'a mut VisualTestContext) {
    let kept = Preferences::open(dir.path().join(name)).0;
    let opened = OpenFresh { kept, source: desk, island: None };
    app.update(|cx| {
        cx.set_reduce_motion(true);
        app_kit::install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx);
    });
    let (view, cx) = app.add_window_view(move |window, cx| FreshSettings::new_offscreen(opened, window, cx));
    cx.simulate_resize(size(px(1366.), px(768.)));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| view.go("market".into(), window, cx));
    cx.run_until_parked();
    (view, cx)
}

fn refresh(view: &Entity<FreshSettings>, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| view.market_moved(cx));
    cx.run_until_parked();
    wait(cx);
}

fn buttons(cx: &mut VisualTestContext, start: &str, id: &str) -> Vec<gpui::accesskit::Node> {
    nodes(cx).into_iter().filter(|node| node.role() == Role::Button
        && node.label().is_some_and(|name| name.starts_with(start) && name.contains(id))).collect()
}

fn click(cx: &mut VisualTestContext, start: &str, id: &str) {
    let found = buttons(cx, start, id);
    assert_eq!(found.len(), 1, "{start} {id}");
    assert!(!found[0].is_disabled());
    press(cx, Role::Button, found[0].label().unwrap());
}

fn enter(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("enter");
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("enter").unwrap() });
    cx.run_until_parked();
}

#[gpui::test]
fn a_replacement_even_at_the_same_version_and_a_second_move_require_new_consent(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let stand = Stand::new(vec![(changed(RUST), Some(1)), (changed(NODE), Some(8))]);
    let (view, cx) = open(desk(&stand, &dir), &dir, "prefs.json", app);
    assert!(buttons(cx, "Install", "demo/unpaired").is_empty());
    click(cx, UPDATE, RUST);
    lock(&stand.log).rows[0].1 = Some(2);
    refresh(&view, cx);
    assert!(buttons(cx, CONFIRM, RUST).is_empty());
    click(cx, UPDATE, RUST);
    lock(&stand.log).rows[0].0.moved = Some(Moved::Signer);
    refresh(&view, cx);
    click(cx, UPDATE, RUST);
    stand.expect(&[]);
    let ask = buttons(cx, CONFIRM, RUST);
    assert_eq!(ask.len(), 1);
    assert!(ask[0].label().unwrap().contains("New signer"));
    wait(cx);
    let key = Keystroke::parse("enter").unwrap();
    cx.simulate_event(gpui::KeyDownEvent { keystroke: key.clone(), is_held: true, prefer_character_input: false });
    cx.simulate_event(KeyUpEvent { keystroke: key });
    cx.run_until_parked();
    stand.expect(&[]);
    enter(cx);
    enter(cx);
    stand.expect(&[(RUST, 2, true)]);
    let reads = lock(&stand.log).reads;
    stand.reply(0, Err(PutError::Stale), cx);
    assert!(lock(&stand.log).reads > reads);
    assert!(nodes(cx).iter().any(|n| n.role() == Role::Alert && n.label().unwrap_or_default().contains("Review the listing")));
    stand.expect(&[(RUST, 2, true)]);
}

#[gpui::test]
fn movement_and_unrelated_progress_preserve_the_original_choice_but_switching_items_does_not(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let stand = Stand::new(vec![(changed(NODE), Some(7)), (changed(RUST), Some(5)), (good("demo/other", None), Some(6))]);
    let (view, cx) = open(desk(&stand, &dir), &dir, "prefs.json", app);
    click(cx, UPDATE, NODE);
    click(cx, UPDATE, RUST);
    assert!(buttons(cx, CONFIRM, NODE).is_empty());
    let shown = lock(&stand.log).reads;
    {
        let mut log = lock(&stand.log);
        log.rows[2].0.going = Some(Going::Downloading(0.4));
        log.rows.reverse();
    }
    refresh(&view, cx);
    assert_eq!(buttons(cx, CONFIRM, RUST).len(), 1);
    enter(cx);
    stand.expect(&[(RUST, 5, true)]);
    let (sent, latest) = {
        let log = lock(&stand.log);
        (log.sent[0].read, log.reads)
    };
    assert!(sent <= shown && latest > shown);
    stand.reply(0, Ok("2.0.1".into()), cx);
    assert!(nodes(cx).iter().any(|n| n.role() == Role::Status && n.label().unwrap_or_default().contains("Twin · 2.0.1")));
}

#[gpui::test]
fn a_press_before_replacement_and_consent_before_removal_are_discarded(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let stand = Stand::new(vec![(changed(RUST), Some(1))]);
    let (view, cx) = open(desk(&stand, &dir), &dir, "prefs.json", app);
    click(cx, UPDATE, RUST);
    let row = lock(&stand.log).rows.remove(0);
    refresh(&view, cx);
    lock(&stand.log).rows.push(row);
    refresh(&view, cx);
    click(cx, UPDATE, RUST);
    wait(cx);
    let rect = buttons(cx, CONFIRM, RUST)[0].bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let at = point(px(((rect.x0 + rect.x1) / 2. / scale) as f32), px(((rect.y0 + rect.y1) / 2. / scale) as f32));
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    lock(&stand.log).rows[0].0.moved = None;
    refresh(&view, cx);
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    stand.expect(&[]);
    click(cx, UPDATE, RUST);
    stand.expect(&[(RUST, 1, false)]);
}

#[gpui::test]
fn unpaired_duplicate_missing_and_withdrawn_rows_stay_readable_but_cannot_submit(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let stand = Stand::new(vec![
        (good("repeat", None), Some(1)), (good("repeat", None), Some(2)), (good("gone", None), None),
        (Good { hitch: Some(Hitch::Withdrawn("gone".into())), ..good("removed", None) }, Some(3)),
    ]);
    let (view, cx) = open(desk(&stand, &dir), &dir, "prefs.json", app);
    for (label, id, count) in [("Duplicate ID", "repeat", 2), ("No package", "gone", 1), ("Withdrawn", "removed", 1)] {
        let found = buttons(cx, label, id);
        assert_eq!(found.len(), count);
        for node in found {
            assert!(node.is_disabled());
            press(cx, Role::Button, node.label().unwrap());
        }
    }
    stand.expect(&[]);
    cx.update(|w, _| w.remove_window());
    drop(view);
    let alone = Arc::new(Stand { read_only: true, ..Stand::default() });
    let (_, cx) = open(desk(&alone, &dir), &dir, "readonly.json", app);
    let read_only = buttons(cx, "Read only", "demo/read");
    assert_eq!(read_only.len(), 1);
    assert!(read_only[0].is_disabled());
    press(cx, Role::Button, read_only[0].label().unwrap());
    alone.expect(&[]);
}

#[gpui::test]
fn two_windows_choose_independently_and_a_closed_windows_reply_is_ignored(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let stand = Stand::new(vec![(changed(RUST), Some(1)), (changed(NODE), Some(2))]);
    let source = desk(&stand, &dir);
    let mut other = app.clone();
    let (first, a) = open(source.clone(), &dir, "a.json", app);
    let (_, b) = open(source, &dir, "b.json", &mut other);
    click(a, UPDATE, RUST);
    click(b, UPDATE, RUST);
    stand.expect(&[]);
    click(b, UPDATE, NODE);
    wait(b);
    click(b, CONFIRM, NODE);
    wait(a);
    click(a, CONFIRM, RUST);
    stand.expect(&[(NODE, 2, true), (RUST, 1, true)]);
    a.update(|window, _| window.remove_window());
    drop(first);
    stand.reply(1, Ok("old".into()), b);
    assert!(!nodes(b).iter().any(|n| n.role() == Role::Status && n.label().unwrap_or_default().contains("old")));
    stand.reply(0, Err(PutError::NeedsConfirmation(Moved::Signer)), b);
    assert!(nodes(b).iter().any(|n| n.role() == Role::Alert && n.label().unwrap_or_default().contains("New signer")));
    stand.expect(&[(NODE, 2, true), (RUST, 1, true)]);
}

#[gpui::test]
fn a_cancelled_request_holds_its_row_until_the_reply_and_a_replacement_hears_no_success(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let stand = Stand::new(vec![(good("demo/item", None), Some(1))]);
    let (view, cx) = open(desk(&stand, &dir), &dir, "prefs.json", app);
    click(cx, "Install", "demo/item");
    click(cx, "demo/item", "Cancel");
    wait(cx);
    let held = buttons(cx, "Install", "demo/item");
    press(cx, Role::Button, held[0].label().unwrap());
    stand.expect(&[("demo/item", 1, false)]);
    assert!(view.read_with(cx, |v, _| v.market.is_putting("demo/item")));
    stand.reply(0, Err(PutError::WriteFailed("old".into())), cx);
    assert!(view.read_with(cx, |v, _| !v.market.is_putting("demo/item") && v.problem.is_some()));
    wait(cx);
    click(cx, "Install", "demo/item");
    assert!(view.read_with(cx, |v, _| v.market.is_putting("demo/item") && v.problem.is_none()));
    lock(&stand.log).rows[0].1 = Some(2);
    refresh(&view, cx);
    stand.reply(0, Ok("old".into()), cx);
    assert!(view.read_with(cx, |v, _| !v.market.is_putting("demo/item") && v.problem.is_none()));
    stand.expect(&[("demo/item", 1, false), ("demo/item", 1, false)]);
}

#[gpui::test]
fn a_release_after_a_menu_came_and_went_does_not_install(app: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let stand = Stand::new(vec![(good("demo/item", None), Some(1))]);
    let (_view, cx) = open(desk(&stand, &dir), &dir, "prefs.json", app);
    press_across_a_menu(cx, "Install · ");
    stand.expect(&[]);
    wait(cx);
    click(cx, "Install", "demo/item");
    stand.expect(&[("demo/item", 1, false)]);
}
