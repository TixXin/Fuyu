use std::{cell::Cell, path::PathBuf, time::Duration};

use app_kit::{Spec, Theme, icon::IconSource};
use app_render::Event;
use app_shell_core::{
    board::size::WidgetSize, open::session::OpenedBy, place::Rect,
    wing::{WingEdge, WingSettings},
};
use app_shell_ui::{
    Deed, Host, PageEntry, Room, Standing,
    board::{Board, BoardHost, WidgetKind},
    wing::{Ground, Seen, SideWing, WingDeed, WingHost},
};
use fuyu_api::PluginRuntime::{self, Node as NodeRuntime, Rust};
use fuyu_view::{List, Node, list, row_item};
use gpui::{
    AnyElement, AppContext, ExternalPaths, FileDropEvent, IntoElement, Pixels, Point as Position,
    Role, Size, TestAppContext, VisualTestContext, div, point, px, size,
};

use super::*;

const A: &str = "@one/inbox";
const B: &str = "@two/inbox";
const PAGE: &str = "@one/inbox#main";
const FILE: &str = "X:/imaginary/fuyu/drop.png";
const WIDGET: &str = "inbox";
const CARDS: [(&str, PluginRuntime, &str); 4] = [
    (A, Rust, "l1"), (B, NodeRuntime, "l2"), (B, NodeRuntime, "l3"), (B, NodeRuntime, "l4"),
];

fn layout() -> Layout {
    let mut layout = Layout::default();
    for (plugin, _, _) in CARDS {
        layout.add(plugin, WIDGET, WidgetSize::S).unwrap();
    }
    layout
}

fn kind(plugin: &'static str) -> WidgetKind {
    WidgetKind {
        plugin: plugin.into(), widget: WIDGET.into(), title: "收件".into(), maker: "同名作者".into(),
        icon: IconSource::Name("inbox".into()), sizes: vec![WidgetSize::S], standing: Standing::Ready,
        settings: false,
    }
}

struct Slot {
    page: Entity<Page>,
    card: Card,
    takes: Option<Takes>,
    version: Option<u64>,
}

impl Slot {
    fn frame(&self, cx: &App) -> Option<Frame> {
        Frame::read(&self.page, self.takes.clone()?, cx, |_| self.version)
    }
}

#[derive(Default)]
struct Mail {
    calls: RefCell<Vec<String>>,
    accepted: RefCell<Vec<(String, String, String)>>,
    inner: Rc<RefCell<Vec<(String, String)>>>,
    slots: RefCell<HashMap<SharedString, Slot>>,
    rust_install: Rc<Cell<u64>>,
    node_install: Rc<Cell<u64>>,
    refuses_b: Cell<bool>,
}

impl Mail {
    fn slot(&self, piece: &Piece, window: &mut Window, cx: &mut App) -> Slot {
        let (plugin, runtime, list) = CARDS[piece.id.parse::<usize>().unwrap() - 1];
        let receives = piece.id != "2" || !self.refuses_b.get();
        let rows = List::of(list, [row_item("item", "文件")]).name(list);
        let tree: Node = if receives { rows.takes("add") } else { rows }.into();
        let takes = receives.then(|| Takes::of(&tree));
        let (inner, id) = (self.inner.clone(), piece.id.to_string());
        let page = cx.new(|_| Page::new(move |event| {
            if let Event::Act(act) = event {
                assert_eq!(act.value, Some(serde_json::json!([FILE])));
                inner.borrow_mut().push((id.clone(), act.list.unwrap()));
            }
        }));
        page.update(cx, |page, cx| page.set(tree, window, cx));
        let current = if runtime == Rust { self.rust_install.clone() } else { self.node_install.clone() };
        let original = current.get();
        let check = Rc::new(move |owner: &str, widget: &str, missing: bool| {
            if owner == plugin && widget == WIDGET && !missing && current.get() == original {
                WidgetSource::SamePackage
            } else {
                WidgetSource::Unknown
            }
        });
        let card = Card { piece: piece.clone(), revision: 0, check, painted: None };
        Slot { page, card, takes, version: Some(1) }
    }

    fn expect(&self, calls: &[&str], accepted: &[(&str, &str, &str)], inner: &[(&str, &str)]) {
        assert_eq!(self.calls.take(), calls);
        let accepted: Vec<_> = accepted.iter().map(|&(a, b, c)| (a.to_owned(), b.to_owned(), c.to_owned())).collect();
        assert_eq!(self.accepted.take(), accepted);
        let inner: Vec<_> = inner.iter().map(|&(a, b)| (a.to_owned(), b.to_owned())).collect();
        assert_eq!(self.inner.take(), inner);
    }
}

impl BoardHost for Mail {
    fn widget(&self, piece: &Piece, window: &mut Window, cx: &mut App) -> AnyElement {
        let mut slots = self.slots.borrow_mut();
        let slot = slots.entry(piece.id.clone()).or_insert_with(|| self.slot(piece, window, cx));
        slot.card.piece.scale = piece.scale;
        let frame = slot.frame(cx);
        slot.card.paint(piece, window, cx, || frame);
        slot.page.clone().into_any_element()
    }

    fn files_dropped(&self, piece: &Piece, paths: Vec<PathBuf>, cx: &mut App) {
        assert_eq!(paths, [PathBuf::from(FILE)]);
        self.calls.borrow_mut().push(piece.id.to_string());
        let slots = self.slots.borrow();
        let slot = &slots[&piece.id];
        if let Some(frame) = slot.frame(cx)
            && slot.card.accepts(piece, &layout(), &frame)
        {
            self.accepted.borrow_mut().push((piece.plugin.to_string(), piece.id.to_string(), frame.list));
        }
    }
}

struct Shell {
    bridge: Rc<Bridge>,
    mail: Rc<Mail>,
    board: RefCell<Option<Entity<Board>>>,
    window: Cell<Option<AnyWindowHandle>>,
    pages: RefCell<Vec<String>>,
}

impl Shell {
    fn new(cx: &mut TestAppContext) -> Rc<Self> {
        cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
        Rc::new(Self {
            bridge: Bridge::new(true).0, mail: Rc::default(), board: RefCell::default(),
            window: Cell::default(), pages: RefCell::default(),
        })
    }

    fn show(&self, room: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.window.set(Some(window.window_handle()));
        let mut board = self.board.borrow_mut();
        let board = board.get_or_insert_with(|| cx.new(|cx| {
            let mut board = Board::new(self.mail.clone(), layout(), window, cx);
            board.set_kinds_checked(vec![kind(A), kind(B)], |_, _, _| WidgetSource::SamePackage, cx);
            board
        }));
        board.update(cx, |board, cx| board.set_room(room.map(f32::from), cx));
        board.clone().into_any_element()
    }

    fn forward(&self, page: &SharedString, paths: Vec<PathBuf>, cx: &mut App) {
        self.pages.borrow_mut().push(page.to_string());
        self.bridge.files_dropped(page, paths, cx);
    }
}

impl Host for Shell {
    fn page(&self, _: &PageEntry, room: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.show(room, window, cx)
    }

    fn banner(&self, _: &str, _: &str, _: &mut Window, _: &mut App) -> AnyElement { div().into_any_element() }
    fn told(&self, _: Deed, _: &mut App) {}
    fn utc_offset_minutes(&self) -> i32 { 0 }
    fn takes_files(&self, page: &SharedString, _: &App) -> bool { page == HOME }
    fn files_dropped(&self, page: &SharedString, paths: Vec<PathBuf>, cx: &mut App) {
        self.forward(page, paths, cx);
    }
}

impl WingHost for Shell {
    fn page(&self, _: &PageEntry, room: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.show(room, window, cx)
    }

    fn seen(&self, _: &SharedString, _: Option<Size<Pixels>>, _: &mut Window, _: &mut App) {}
    fn told(&self, _: WingEdge, _: WingDeed, _: &mut App) {}
    fn takes_files(&self, page: &SharedString, _: &App) -> bool { page == HOME }
    fn files_dropped(&self, page: &SharedString, paths: Vec<PathBuf>, cx: &mut App) {
        self.forward(page, paths, cx);
    }
}

fn island(shell: &Rc<Shell>, cx: &mut TestAppContext) -> VisualTestContext {
    let host = shell.clone();
    let handle = cx.add_window(move |_, cx| {
        let mut island = Island::new(host.clone(), Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 });
        island.set_pages(vec![host.bridge.home_entry()], cx);
        island
    });
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    view.simulate_resize(size(px(1000.0), px(700.0)));
    handle.update(cx, |island, window, cx| island.open_at(Some(HOME), OpenedBy::Click, window, cx)).unwrap();
    ready(&mut view);
    view
}

fn wing(shell: &Rc<Shell>, cx: &mut TestAppContext) -> (Entity<SideWing>, VisualTestContext) {
    let frame = Rect::new(0, 0, 1440, 900);
    let screen = Ground { frame, work: frame, scale: 1.0 };
    let wing = cx.new(|cx| {
        let eyes = Rc::new(move || Seen { screens: vec![screen], ..Seen::default() });
        let mut wing = SideWing::seeing(eyes, WingEdge::Right, shell.clone(), cx);
        let mut settings = WingSettings::default();
        settings.right.on = true;
        settings.right.pinned = true;
        settings.right.last_page = Some(HOME.to_owned());
        wing.set_pages(vec![shell.bridge.home_entry()], Vec::new(), cx);
        wing.set_settings(settings, true, cx);
        wing
    });
    cx.run_until_parked();
    let mut view = VisualTestContext::from_window(shell.window.get().unwrap(), cx);
    ready(&mut view);
    (wing, view)
}

fn ready(view: &mut VisualTestContext) {
    view.simulate_accessibility_activation();
    view.run_until_parked();
    view.executor().advance_clock(Duration::from_secs(1));
    redraw(view);
    view.executor().advance_clock(Duration::from_secs(1));
    redraw(view);
}

fn redraw(view: &mut VisualTestContext) {
    view.update(|window, _| window.refresh());
    view.run_until_parked();
}

fn bounds(view: &mut VisualTestContext, index: usize, inside: bool) -> gpui::Bounds<Pixels> {
    redraw(view);
    view.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let (_, node) = tree.nodes.iter().find(|(_, node)| {
            if inside {
                node.role() == Role::List && node.label() == Some(CARDS[index - 1].2)
            } else {
                node.role() == Role::ListItem && node.position_in_set() == Some(index - 1)
                    && node.label().is_some_and(|label| label.starts_with("收件"))
            }
        }).unwrap();
        let bounds = node.bounds().unwrap();
        let scale = f64::from(window.scale_factor());
        let at = |x: f64, y: f64| point(px((x / scale) as f32), px((y / scale) as f32));
        gpui::Bounds::from_corners(at(bounds.x0, bounds.y0), at(bounds.x1, bounds.y1))
    })
}

fn position(view: &mut VisualTestContext, index: usize, inside: bool) -> Position<Pixels> {
    let area = bounds(view, index, inside);
    if inside { area.center() } else { point(area.left() + px(4.0), area.center().y) }
}

fn drag(view: &mut VisualTestContext, position: Position<Pixels>, before_up: impl FnOnce()) {
    let paths = ExternalPaths(vec![PathBuf::from(FILE)].into());
    view.simulate_event(FileDropEvent::Entered { position, paths });
    view.simulate_event(FileDropEvent::Pending { position });
    before_up();
    view.simulate_event(FileDropEvent::Submit { position });
    view.run_until_parked();
}

fn margins(shell: &Shell, view: &mut VisualTestContext) {
    for (index, plugin, id, list) in [(2, B, "2", "l2"), (1, A, "1", "l1"), (4, B, "4", "l4"), (3, B, "3", "l3")] {
        let edge = position(view, index, false);
        drag(view, edge, || {});
        shell.mail.expect(&[id], &[(plugin, id, list)], &[]);
    }
    let inner = position(view, 2, true);
    drag(view, inner, || {});
    shell.mail.expect(&[], &[], &[("2", "l2")]);
    let first = bounds(view, 1, false);
    let second = bounds(view, 3, false);
    assert!(first.right() < second.left() && first.center().y == second.center().y);
    let gap = point((first.right() + second.left()) * 0.5, first.center().y);
    drag(view, gap, || {});
    shell.mail.expect(&[], &[], &[]);
    assert!(shell.pages.borrow().is_empty());
    assert!(shell.bridge.dropped.borrow().is_empty());
}

#[gpui::test]
fn island_margins_and_inner_lists_receive_once(cx: &mut TestAppContext) {
    let shell = Shell::new(cx);
    let mut view = island(&shell, cx);
    margins(&shell, &mut view);
}

#[gpui::test]
fn wing_margins_and_inner_lists_receive_once(cx: &mut TestAppContext) {
    let shell = Shell::new(cx);
    let (_wing, mut view) = wing(&shell, cx);
    margins(&shell, &mut view);
}

#[gpui::test]
fn an_inner_picture_is_not_sent_to_a_card_or_the_page(cx: &mut TestAppContext) {
    let shell = Shell::new(cx);
    let mut view = island(&shell, cx);
    let inner = shell.mail.inner.clone();
    view.update(|window, cx| {
        let page = cx.new(|_| Page::new(move |event| {
            if let Event::Act(act) = event {
                assert_eq!(act.list, None);
                assert_eq!(act.value, Some(serde_json::json!([7])));
                inner.borrow_mut().push(("2".to_owned(), "picture".to_owned()));
            }
        }).keeps(|pasted, _| {
            assert_eq!(pasted, app_kit::textarea::Pasted::File(FILE.into()));
            gpui::Task::ready(Ok(7))
        }));
        let area = fuyu_view::textarea("picture", "图片").lines(1, 1).pictures(1).on_pictures("keep");
        page.update(cx, |page, cx| page.set(area.into(), window, cx));
        let mut slots = shell.mail.slots.borrow_mut();
        let slot = slots.get_mut("2").unwrap();
        slot.page = page;
        slot.takes = None;
    });
    redraw(&mut view);
    let field = view.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let (_, node) = tree.nodes.iter().find(|(_, node)| node.role() == Role::MultilineTextInput).unwrap();
        let b = node.bounds().unwrap();
        let middle = |x, y| px(((x + y) / (2.0 * f64::from(window.scale_factor()))) as f32);
        point(middle(b.x0, b.x1), middle(b.y0, b.y1))
    });
    drag(&mut view, field, || {});
    shell.mail.expect(&[], &[], &[("2", "picture")]);
    assert!(shell.pages.borrow().is_empty());
}

#[gpui::test]
fn a_refusal_does_not_forward_to_the_neighbor(cx: &mut TestAppContext) {
    let shell = Shell::new(cx);
    shell.mail.refuses_b.set(true);
    let mut view = island(&shell, cx);
    let edge = position(&mut view, 2, false);
    drag(&mut view, edge, || {});
    shell.mail.expect(&["2"], &[], &[]);
    assert!(shell.pages.borrow().is_empty());
    assert!(shell.bridge.dropped.borrow().is_empty());
}

#[gpui::test]
fn a_header_has_no_card_and_regular_pages_still_use_the_page_route(cx: &mut TestAppContext) {
    let shell = Shell::new(cx);
    for aside in [false, true] {
        cx.update(|cx| {
            let send = |page: &str, cx: &mut App| {
                let paths = vec![PathBuf::from(FILE)];
                if aside { WingHost::files_dropped(&*shell, &page.into(), paths, cx) }
                else { Host::files_dropped(&*shell, &page.into(), paths, cx) }
            };
            {
                let _no_card_lookup = shell.bridge.faces.borrow_mut();
                send(HOME, cx);
            }
            assert!(shell.bridge.dropped.borrow().is_empty());
            send(PAGE, cx);
            let target = At::of(Point::IslandPage, PAGE).unwrap();
            assert_eq!(shell.bridge.dropped.take(), HashMap::from([(target, vec![PathBuf::from(FILE)])]));
        });
        assert_eq!(shell.pages.take(), [HOME, PAGE]);
        shell.mail.expect(&[], &[], &[]);
    }
}

#[gpui::test]
fn replacement_without_a_new_face_blocks_b_but_not_a(cx: &mut TestAppContext) {
    let shell = Shell::new(cx);
    let mut view = island(&shell, cx);
    let edge = position(&mut view, 2, false);
    drag(&mut view, edge, || shell.mail.node_install.set(1));
    shell.mail.expect(&["2"], &[], &[]);
    redraw(&mut view);
    drag(&mut view, edge, || {});
    shell.mail.expect(&["2"], &[], &[]);
    let neighbor = position(&mut view, 1, false);
    drag(&mut view, neighbor, || {});
    shell.mail.expect(&["1"], &[(A, "1", "l1")], &[]);
    drag(&mut view, neighbor, || shell.mail.rust_install.set(1));
    shell.mail.expect(&["1"], &[], &[]);
    assert!(shell.pages.borrow().is_empty());
}

#[gpui::test]
fn a_replaced_action_or_an_uninstalled_tree_cannot_claim_the_previous_frame(cx: &mut TestAppContext) {
    let shell = Shell::new(cx);
    let mut view = island(&shell, cx);
    let edge = position(&mut view, 2, false);
    drag(&mut view, edge, || {
        let mut slots = shell.mail.slots.borrow_mut();
        let slot = slots.get_mut("2").unwrap();
        slot.takes = Some(Takes::of(&list("l2", 0).takes("changed").into()));
    });
    shell.mail.expect(&["2"], &[], &[]);
    redraw(&mut view);
    drag(&mut view, edge, || {});
    shell.mail.expect(&["2"], &[], &[]);
    shell.mail.slots.borrow_mut().get_mut("2").unwrap().takes = Some(Takes::of(&list("l2", 0).takes("add").into()));
    redraw(&mut view);
    drag(&mut view, edge, || {});
    shell.mail.expect(&["2"], &[(B, "2", "l2")], &[]);
    for version in [Some(2), None] {
        drag(&mut view, edge, || shell.mail.slots.borrow_mut().get_mut("2").unwrap().version = version);
        shell.mail.expect(&["2"], &[], &[]);
    }
    assert!(shell.pages.borrow().is_empty());
}

#[gpui::test]
fn a_missing_reconfigured_or_desktop_copy_is_not_the_painted_piece(cx: &mut TestAppContext) {
    let shell = Shell::new(cx);
    let mut view = island(&shell, cx);
    view.update(|window, cx| {
        let slots = shell.mail.slots.borrow();
        let slot = slots.get("2").unwrap();
        let (card, frame) = (&slot.card, slot.frame(cx).unwrap());
        let piece = &card.piece;
        assert!(card.accepts(piece, &layout(), &frame));
        for changed in [
            Piece { id: "3".into(), ..piece.clone() },
            Piece { id: "desktop/2".into(), ..piece.clone() },
            Piece { widget: "other".into(), ..piece.clone() },
            Piece { plugin: A.into(), ..piece.clone() },
        ] {
            assert!(!card.accepts(&changed, &layout(), &frame));
        }
        let mut current = layout();
        current.items[1].revision += 1;
        assert!(!card.accepts(piece, &current, &frame));
        current.remove("2").unwrap();
        assert!(!card.accepts(piece, &current, &frame));
        let mut collision = layout();
        collision.items[1].id = "desktop/2".into();
        assert_eq!(revision(&collision, &Piece { id: "desktop/2".into(), ..piece.clone() }), None);
        let page = slot.page.clone();
        page.update(cx, |page, cx| page.set(list("l2", 0).takes("add").into(), window, cx));
        let replacement = slot.frame(cx).unwrap();
        assert!(!card.accepts(piece, &layout(), &replacement));
        let two = fuyu_view::column([Node::from(list("l2", 0).takes("add")), list("other", 0).takes("extra").into()]);
        page.update(cx, |page, cx| page.set(two.into(), window, cx));
        assert!(slot.frame(cx).is_none());
    });
}

#[gpui::test]
fn old_boards_previews_and_closed_windows_lose_their_delivery_rights(cx: &mut TestAppContext) {
    let shell = Shell::new(cx);
    cx.update(|cx| cx.set_quit_mode(gpui::QuitMode::Explicit));
    let mut view = island(&shell, cx);
    let bridge = &shell.bridge;
    let original = view.update(|window, cx| {
        let mut slots = shell.mail.slots.borrow_mut();
        let painted = slots.get_mut("2").unwrap().card.painted.take().unwrap();
        assert!(painted.visible(bridge, cx));
        bridge.faces.borrow_mut().previews.insert(painted.window.window_id());
        assert!(!painted.visible(bridge, cx));
        bridge.faces.borrow_mut().previews.clear();
        let first = bridge.new_home(window, cx);
        let old = Shelf::new(bridge.me.clone(), first.board.entity_id(), &first._owner);
        assert!(old.owns(&first));
        let second = bridge.new_home(window, cx);
        assert!(!old.owns(&second));
        let copied = Shelf::new(bridge.me.clone(), second.board.entity_id(), &first._owner);
        assert!(!copied.owns(&second));
        window.remove_window();
        painted
    });
    cx.run_until_parked();
    cx.update(|cx| assert!(!original.visible(bridge, cx)));
    shell.board.take();
    shell.mail.slots.take();
    let mut next = island(&shell, cx);
    next.update(|_, cx| assert!(!original.visible(bridge, cx)));
    let edge = position(&mut next, 2, false);
    drag(&mut next, edge, || {});
    shell.mail.expect(&["2"], &[(B, "2", "l2")], &[]);
}
