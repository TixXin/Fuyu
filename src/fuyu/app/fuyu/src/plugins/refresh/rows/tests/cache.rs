use app_kit::{icon::IconSource, list::ListEvent};
use app_shell_core::desktop::{frame::Frame as CardFrame, settings::Saved};
use app_shell_native::{Desk, Pixels, Screen, Seen};
use app_shell_ui::{Standing, board::WidgetKind, desktop::Eyes};
use fuyu_api::Caller;
use fuyu_contracts_island::OpenInstance;
use fuyu_view::{Action, Columns, Row, input, list, row_item};

use super::*;

#[derive(Clone, Copy)]
pub(super) struct Layout {
    grid: bool,
    inline: bool,
    empty: Option<u32>,
    changed: bool,
}

impl Layout {
    pub(super) fn tree(self, package: &str) -> Node {
        let head = if self.inline { self.rows(package, 0, 40) } else { Vec::new() };
        let made = list(ITEMS, 127).name("记录").with_rows(head);
        if self.grid { made.grid(Columns::Count(2)).into() } else { made.into() }
    }

    pub(super) fn rows(self, package: &str, from: u32, to: u32) -> Vec<Row> {
        if self.empty == Some(from) { return Vec::new(); }
        let label = if self.changed && from == 40 { "edited" } else { package };
        (from..to).map(|index| {
            let title = format!("{label}-{index}");
            let mut row = row_item(format!("row-{index}"), &title).on(label);
            if index % 40 == 0 {
                row = row.extra(input(format!("cell-{index}"), "文字").value(title));
            }
            row
        }).collect()
    }
}

fn open(rig: &Rig, name: &str, cx: &mut TestAppContext) -> At {
    let host = cx.update(|cx| rig.bridge.window_host(cx));
    rig.bridge.places.connected.set(false);
    let request = OpenInstance { window: "doc".into(), instance: Some(name.into()), at: None };
    let at = At::new(ID, Point::Window, &request.id());
    let mut opened = host.open_window(Caller::of(&at.plugin).with_by_user(true), request);
    assert!(opened.as_mut().now_or_never().is_none());
    cx.run_until_parked();
    opened.now_or_never().unwrap().unwrap();
    rig.flush(cx);
    at
}

fn cards(rig: &Rig, cx: &mut TestAppContext) -> [At; 2] {
    let area = Pixels::new(0, 0, 1920, 1080);
    let screen = Screen { id: "main".into(), area, work: area, scale: 1.0, primary: true, notch: None };
    let eyes = Eyes {
        desks: Arc::new(move || vec![Desk { screen: screen.clone(), seen: Seen::Open }]),
        cursor: Rc::new(|| None), menu: Rc::new(|_, _, _| {}), points: false,
    };
    let kind = WidgetKind {
        plugin: ID.into(), widget: "card".into(), title: "Card".into(), maker: Default::default(),
        icon: IconSource::Name("clock".into()), sizes: Vec::new(), standing: Standing::Ready, settings: false,
    };
    let mut saved = Saved::default();
    saved.settings.on = true;
    for top in [16.0, 400.0] {
        saved.cards.add(ID, "card", Default::default(), CardFrame::new(16.0, top, 320.0, 176.0)).unwrap();
    }
    cx.update(|cx| {
        rig.bridge.keeps_desktop(eyes, |_| {}, cx);
        rig.bridge.set_desktop(saved, cx);
        rig.bridge.furnish_desktop(&[kind], cx);
    });
    rig.flush(cx);
    ["desktop/1", "desktop/2"].map(|id| rig.bridge.face_at(id).unwrap())
}

fn cached(page: &Entity<Page>, labels: [Option<&str>; 4], cx: &TestAppContext) {
    cx.read(|cx| {
        let page = page.read(cx);
        let end = page.list_ends().unwrap().pop().unwrap();
        assert_eq!((end.id.as_str(), end.total), (ITEMS, 127));
        for (index, label) in [0, 40, 80, 120].into_iter().zip(labels) {
            let text = page.input(&format!("cell-{index}")).map(|cell| cell.read(cx).text(cx).to_string());
            assert_eq!(text, label.map(|label| format!("{label}-{index}")), "第 {index} 行");
        }
    });
}

fn emit(page: &Entity<Page>, event: ListEvent, cx: &mut TestAppContext) {
    cx.update(|cx| {
        if let Some(list) = page.read(cx).list(ITEMS) {
            list.update(cx, |_, cx| cx.emit(event));
        } else {
            page.read(cx).grid(ITEMS).unwrap().update(cx, |_, cx| cx.emit(event));
        }
    });
}

fn press(page: &Entity<Page>, at: usize, cx: &mut TestAppContext) {
    emit(page, ListEvent::Press { id: format!("row-{at}").into(), at }, cx);
}

fn drawn(rig: &Rig, at: &At, tree: Node, cx: &mut TestAppContext) -> Msg {
    let request = cx.update(|cx| match at.surface.point {
        Point::Window => rig.bridge.page_request(at, cx),
        Point::Widget => rig.bridge.retry_piece(at, cx),
        _ => unreachable!(),
    }).unwrap();
    let job = Queued::capture(&rig.world.kernel, at, request, false).unwrap();
    let (serial, job, _) = rig.bridge.refresh.borrow_mut().schedule(at, job).unwrap();
    Msg::Drawn { at: at.clone(), serial, request: Box::new(job.request), tree: Ok(Box::new(tree)) }
}

fn owner(rig: &Rig, at: &At, page: &Entity<Page>) {
    let refresh = rig.bridge.refresh.borrow();
    let shown = refresh.shown_owner(at, page.entity_id()).unwrap();
    assert!(matching_install(&rig.world.kernel, at, shown).is_some());
    assert!(refresh.row_version(at, page.entity_id(), ITEMS).is_some());
    assert!(refresh.page_input(at).is_some());
}

#[gpui::test]
fn installed_rows_and_controls_belong_to_one_package_and_one_surface(cx: &mut TestAppContext) {
    for (before, after) in UPDATES {
        for (grid, inline) in [(false, false), (false, true), (true, false), (true, true)] {
            let rig = Rig::new(cx, before);
            let layout = Layout { grid, inline: true, empty: None, changed: false };
            rig.layout(layout);
            let one = open(&rig, "one", cx);
            let two = open(&rig, "two", cx);
            let [first, second] = cards(&rig, cx);
            let targets = [&one, &two, &first, &second];
            let old = targets.map(|at| rig.page(at));
            let mut calls = Vec::new();
            let mut delayed = Vec::new();
            for (at, page) in targets.into_iter().zip(&old) {
                owner(&rig, at, page);
                rig.send(rig.reply(at, ITEMS, 40, 80, cx), cx);
                calls.push(("a", at, ITEMS, 40, 80));
                cached(page, [Some("a"), Some("a"), None, None], cx);
                delayed.push(rig.reply(at, ITEMS, 80, 120, cx));
                calls.push(("a", at, ITEMS, 80, 120));
            }
            rig.expect(&calls);
            rig.install("b", after);
            cx.update(|cx| rig.bridge.sync_windows(cx));
            let new = Layout { inline, empty: Some(80), ..layout };
            rig.layout(new);
            for (index, (at, late)) in targets.into_iter().zip(delayed).enumerate() {
                let previous = &old[index];
                let native = rig.bridge.face(at).unwrap().1;
                let pending = drawn(&rig, at, new.tree("b"), cx);
                assert_eq!(rig.page(at).entity_id(), previous.entity_id());
                cached(previous, [Some("a"), Some("a"), None, None], cx);
                rig.send(pending, cx);
                let page = rig.page(at);
                assert_ne!(page.entity_id(), previous.entity_id());
                assert_eq!(rig.bridge.face(at).unwrap().1, native);
                owner(&rig, at, &page);
                rig.send(late, cx);
                cached(&page, [new.inline.then_some("b"), None, None, None], cx);
                if !new.inline {
                    rig.flush(cx);
                    rig.flush(cx);
                    calls.push(("b", at, ITEMS, 0, 40));
                }
                cached(&page, [Some("b"), None, None, None], cx);
                for _ in 0..2 {
                    rig.fail();
                    rig.send(rig.reply(at, ITEMS, 40, 80, cx), cx);
                    calls.push(("b", at, ITEMS, 40, 80));
                    cached(&page, [Some("b"), None, None, None], cx);
                }
                rig.send(rig.reply(at, ITEMS, 80, 120, cx), cx);
                calls.push(("b", at, ITEMS, 80, 120));
                emit(&page, ListEvent::Need(120..127), cx);
                rig.flush(cx);
                calls.push(("b", at, ITEMS, 120, 127));
                rig.expect(&calls);
                cached(&page, [Some("b"), None, None, Some("b")], cx);
                press(previous, 0, cx);
                press(previous, 40, cx);
                for row in [0, 40, 80, 120] { press(&page, row, cx); }
                assert_eq!(rig.receipts(cx), [0, 120].map(|row| {
                    ("b", at.surface.clone(), format!("row-{row}"), Action::of(&"b").0)
                }));
                for other in index + 1..targets.len() {
                    assert_eq!(rig.page(targets[other]).entity_id(), old[other].entity_id());
                    cached(&old[other], [Some("a"), Some("a"), None, None], cx);
                }
            }
            cx.update(|cx| rig.bridge.set_desktop(Saved::default(), cx));
            rig.finish(cx);
        }
    }
}

#[gpui::test]
fn a_local_edit_keeps_other_segments_but_reopening_the_same_number_does_not(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let layout = Layout { grid: false, inline: true, empty: None, changed: false };
        rig.layout(layout);
        let at = open(&rig, "one", cx);
        let page = rig.page(&at);
        let mut calls = Vec::new();
        for (from, to) in [(40, 80), (80, 120), (120, 127)] {
            rig.send(rig.reply(&at, ITEMS, from, to, cx), cx);
            calls.push(("a", &at, ITEMS, from, to));
        }
        cached(&page, [Some("a"); 4], cx);
        let list = cx.read(|cx| page.read(cx).list(ITEMS).unwrap());
        let edited = Layout { changed: true, ..layout };
        rig.layout(edited);
        let pending = drawn(&rig, &at, edited.tree("a"), cx);
        rig.send(pending, cx);
        assert_eq!(page.entity_id(), rig.page(&at).entity_id());
        assert_eq!(list.entity_id(), cx.read(|cx| page.read(cx).list(ITEMS).unwrap().entity_id()));
        cached(&page, [Some("a"); 4], cx);
        rig.send(rig.reply(&at, ITEMS, 40, 80, cx), cx);
        calls.push(("a", &at, ITEMS, 40, 80));
        cached(&page, [Some("a"), Some("edited"), Some("a"), Some("a")], cx);
        press(&page, 40, cx);
        assert_eq!(rig.receipts(cx), [("a", at.surface.clone(), "row-40".into(), Action::of(&"edited").0)]);
        rig.expect(&calls);
        let late = rig.reply(&at, ITEMS, 40, 80, cx);
        cx.update(|cx| rig.bridge.close_popup(ID, &at.surface.id, cx));
        assert_eq!(open(&rig, "one", cx), at);
        let reopened = rig.page(&at);
        assert_ne!(page.entity_id(), reopened.entity_id());
        rig.send(late, cx);
        cached(&reopened, [Some("a"), None, None, None], cx);
        press(&page, 40, cx);
        press(&reopened, 40, cx);
        assert!(rig.receipts(cx).is_empty());
        rig.finish(cx);
    }
}

#[gpui::test]
fn a_hidden_window_keeps_the_installed_owner_until_the_new_tree_arrives(cx: &mut TestAppContext) {
    for (before, after) in UPDATES {
        let rig = Rig::new(cx, before);
        let layout = Layout { grid: false, inline: true, empty: None, changed: false };
        rig.layout(layout);
        let at = open(&rig, "one", cx);
        let old = rig.page(&at);
        rig.send(rig.reply(&at, ITEMS, 40, 80, cx), cx);
        cx.update(|cx| rig.bridge.surface_seen(&at, false, cx));
        rig.install("b", after);
        cx.update(|cx| rig.bridge.surface_seen(&at, true, cx));
        assert_eq!(rig.page(&at).entity_id(), old.entity_id());
        rig.flush(cx);
        let current = rig.page(&at);
        owner(&rig, &at, &current);
        cached(&current, [Some("b"), None, None, None], cx);
        press(&old, 40, cx);
        press(&current, 0, cx);
        assert_eq!(rig.receipts(cx), [("b", at.surface.clone(), "row-0".into(), Action::of(&"b").0)]);
        rig.finish(cx);
    }
}

#[gpui::test]
fn a_retry_placeholder_cannot_pass_the_previous_page_to_another_install(cx: &mut TestAppContext) {
    for (before, after) in UPDATES {
        let rig = Rig::new(cx, before);
        let layout = Layout { grid: false, inline: true, empty: None, changed: false };
        rig.layout(layout);
        let at = open(&rig, "one", cx);
        let page = rig.page(&at);
        rig.send(rig.reply(&at, ITEMS, 40, 80, cx), cx);
        rig.send(rig.paint(&at, Err(Issue::Interrupted)), cx);
        assert!(rig.bridge.failed.borrow().contains(&at));
        assert!(rig.bridge.refresh.borrow().shown_owner(&at, page.entity_id()).is_none());
        assert!(cx.read(|cx| rig.page(&at).read(cx).list(ITEMS).is_none()));
        rig.install("b", after);
        let pending = drawn(&rig, &at, layout.tree("b"), cx);
        rig.send(pending, cx);
        let current = rig.page(&at);
        assert_ne!(page.entity_id(), current.entity_id());
        owner(&rig, &at, &current);
        cached(&current, [Some("b"), None, None, None], cx);
        rig.finish(cx);
    }
}

#[gpui::test]
fn rollback_keeps_the_original_install_and_its_cached_rows(cx: &mut TestAppContext) {
    for (before, trial) in [(Rust, NodeRuntime), (NodeRuntime, Rust)] {
        let rig = Rig::new(cx, before);
        let layout = Layout { grid: false, inline: true, empty: None, changed: false };
        rig.layout(layout);
        let at = open(&rig, "one", cx);
        let page = rig.page(&at);
        rig.send(rig.reply(&at, ITEMS, 40, 80, cx), cx);
        rig.reject_trial(trial);
        let pending = drawn(&rig, &at, layout.tree("a"), cx);
        rig.send(pending, cx);
        owner(&rig, &at, &page);
        assert_eq!(rig.page(&at).entity_id(), page.entity_id());
        cached(&page, [Some("a"), Some("a"), None, None], cx);
        rig.expect(&[("a", &at, ITEMS, 40, 80)]);
        rig.finish(cx);
    }
}
