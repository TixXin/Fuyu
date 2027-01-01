use std::rc::Rc;

use app_kernel::{News, Status};
use app_kit::{Live, Look, Spec};
use app_shell_core::arbiter::desk::Desk;
use app_shell_ui::{
    Island, Room, Standing,
    board::{WidgetKind, welcome::{Inventory, Welcome}},
};
use fuyu_api::LiveValue;
use fuyu_view::{Figure, Metric};
use gpui::{AppContext, Context, Render, Role, TestAppContext, VisualTestContext, WindowHandle, px, size};

use super::*;
use crate::plugins::bridge::Msg;

mod installation;

fn piece() -> Piece {
    Piece {
        id: "1".into(),
        plugin: "one".into(),
        widget: "meter".into(),
        widget_size: WidgetSize::S,
        room: size(96.0, 98.0),
        scale: 1.0,
    }
}

fn home(cx: &mut TestAppContext) -> (Rc<Bridge>, WindowHandle<Island>) {
    let (bridge, owner) = home_for(cx, "one", 1);
    cx.update(|cx| bridge.watch_previews(cx));
    (bridge, owner)
}

fn home_for(cx: &mut TestAppContext, plugin: &'static str, count: usize) -> (Rc<Bridge>, WindowHandle<Island>) {
    let (bridge, _) = Bridge::new(true);
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let host = bridge.clone();
    let owner = cx.add_window(move |_, _| {
        Island::new(host, Default::default(), Desk::default(), Room { width: 1000.0, height: 700.0 })
    });
    owner.update(cx, |island, window, cx| {
        bridge.begin_home(|_| {}, island, window, cx);
        let mut layout = Layout::default();
        for _ in 0..count {
            layout.add(plugin, "meter", WidgetSize::S).unwrap();
        }
        bridge.board().unwrap().update(cx, |board, cx| {
            board.set_layout(layout, cx);
            board.set_room(size(620.0, 280.0), cx);
            board.inventory(Inventory::Active, true, cx);
            board.welcome(Welcome::Idle, cx);
            board.set_kinds(vec![WidgetKind {
                plugin: plugin.into(),
                widget: "meter".into(),
                title: "水位".into(),
                maker: "one".into(),
                icon: "timer".into(),
                sizes: vec![WidgetSize::S],
                standing: Standing::Ready,
                settings: false,
            }], cx);
        });
    }).unwrap();
    (bridge, owner)
}

fn show(bridge: &Bridge, piece: &Piece, reading: f64, window: &mut Window, cx: &mut App) {
    let page = cx.new(|_| Page::new(|_| panic!("缩图不应向真实页发事件")));
    page.update(cx, |page, cx| {
        page.set(Metric::of(Figure::Live("level".into())).into(), window, cx);
        assert!(page.set_live("level", Live::number(reading), cx));
    });
    let desktop = piece.id.starts_with(DESKTOP);
    if !desktop {
        bridge.home_seen(true, cx);
    }
    let mut faces = bridge.faces.borrow_mut();
    let face = Face {
        at: surface_of(piece),
        size: piece.widget_size,
        preview: (!desktop).then(|| Source::example(0)),
        page,
        own: desktop.then(|| window.window_handle()),
    };
    let shown = if desktop { &mut faces.desktop } else { &mut faces.home };
    shown.push(piece.clone());
    faces.faces.insert(piece.id.clone(), face);
}

fn hide(bridge: &Bridge, cx: &mut App) {
    let c = piece();
    bridge.home_seen(false, cx);
    bridge.faces.borrow_mut().home.clear();
    bridge.keep_preview(&surface_of(&c), cx);
    bridge.faces.borrow_mut().faces.remove(&c.id);
}

struct HomePicture(Rc<Bridge>);

impl Render for HomePicture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let inside = self.0.preview(&self.0.home_entry(), size(px(248.0), px(122.0)), window, cx);
        app_kit::stage(Theme::of(cx), smaller(0.5, inside))
    }
}

fn labels(cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let cells: Vec<_> = tree.nodes.iter().filter(|(_, node)| node.role() == Role::ListItem)
            .map(|(_, node)| node.bounds().unwrap()).collect();
        assert!(!cells.is_empty());
        for (_, node) in &tree.nodes {
            if matches!(node.label(), Some("上次画面" | "Last preview")) {
                assert_eq!(node.role(), Role::Label);
                let rect = node.bounds().unwrap();
                assert!(cells.iter().any(|cell| rect.x0 >= cell.x0 && rect.x1 <= cell.x1
                    && rect.y0 >= cell.y0 && rect.y1 <= cell.y1 && rect.y1 > rect.y0
                    && rect.y1 - rect.y0 < (cell.y1 - cell.y0) / 2.0));
            }
        }
        tree.nodes.iter()
            .filter(|(_, node)| node.role() == Role::Label)
            .filter_map(|(_, node)| node.label().map(str::to_owned))
            .collect()
    })
}

#[gpui::test]
fn only_the_hidden_home_reading_is_marked_and_the_caption_follows_the_preview_language(cx: &mut TestAppContext) {
    let (bridge, owner) = home(cx);
    let a = Piece { id: on_desktop("1"), ..piece() };
    let b = Piece { id: on_desktop("2"), ..piece() };
    owner.update(cx, |_, window, cx| {
        show(&bridge, &a, 45.0, window, cx);
        show(&bridge, &b, 47.0, window, cx);
        show(&bridge, &piece(), 46.0, window, cx);
    }).unwrap();
    let preview = HomePicture(bridge.clone());
    let (_, cx) = cx.add_window_view(move |_, _| preview);
    cx.simulate_resize(size(px(320.0), px(180.0)));
    cx.simulate_accessibility_activation();
    assert_eq!(labels(cx), ["46"]);
    cx.update(|_, cx| {
        hide(&bridge, cx);
        bridge.live_put("one".into(), "level".into(), 1, LiveValue::Number(51.0), cx);
        let first = bridge.face_of(&a.id).unwrap();
        assert!(first.update(cx, |page, cx| page.set_live("level", Live::number(51.0), cx)));
    });
    let zh = labels(cx);
    assert!(zh.iter().any(|text| text == "46"));
    assert!(zh.iter().any(|text| text == "上次画面"));
    assert!(!zh.iter().any(|text| text == "51" || text == "47"));
    cx.update(|_, cx| {
        Theme::new(&Spec { lang: Lang::En, look: Look::Light, font_scale: 1.25, ..Spec::default() }).install(cx);
    });
    let en = labels(cx);
    assert!(en.iter().any(|text| text == "46"));
    assert!(en.iter().any(|text| text == "Last preview"));
    assert!(!en.iter().any(|text| text == "上次画面"));
    cx.update(|_, cx| {
        bridge.home_seen(true, cx);
        bridge.faces.borrow_mut().home.push(piece());
    });
    assert!(!labels(cx).iter().any(|text| text == "46" || text == "Last preview"));
    cx.update(|_, cx| {
        bridge.faces.borrow_mut().home.clear();
        owner.update(cx, |_, window, cx| show(&bridge, &piece(), 51.0, window, cx)).unwrap();
    });
    assert_eq!(labels(cx), ["51"]);
    assert!(!bridge.refresh.borrow().loading(&surface_of(&piece())));
}

#[gpui::test]
fn a_saved_picture_cannot_cross_widgets_places_revisions_or_reused_ids(cx: &mut TestAppContext) {
    let (bridge, owner) = home(cx);
    owner.update(cx, |_, window, cx| {
        show(&bridge, &piece(), 46.0, window, cx);
        hide(&bridge, cx);
        let saved = |piece: &Piece, revision| bridge.faces.borrow().preview(piece, &surface_of(piece), revision, None);
        assert!(matches!(saved(&piece(), 0), Some(Preview::Last(_))));
        for other in [
            Piece { plugin: "two".into(), ..piece() },
            Piece { widget: "other".into(), ..piece() },
            Piece { id: "2".into(), ..piece() },
            Piece { id: in_glance("1"), ..piece() },
            Piece { id: on_desktop("1"), ..piece() },
            Piece { widget_size: WidgetSize::M, ..piece() },
        ] {
            assert!(saved(&other, 0).is_none());
        }
        assert!(saved(&piece(), 1).is_none());
        let original = bridge.board().unwrap().read(cx).layout().clone();
        let mut changed = original.clone();
        changed.items[0].revision += 1;
        bridge.retain_previews(&changed);
        bridge.retain_previews(&original);
        assert!(saved(&piece(), 0).is_none());
        show(&bridge, &piece(), 52.0, window, cx);
        hide(&bridge, cx);
        bridge.retain_previews(&Layout::default());
        bridge.retain_previews(&original);
        assert!(saved(&piece(), 0).is_none());
    }).unwrap();
}

#[gpui::test]
fn invalidation_rejects_failed_frames_and_late_replies_from_the_previous_run(cx: &mut TestAppContext) {
    let (bridge, owner) = home(cx);
    let at = surface_of(&piece());
    owner.update(cx, |_, window, cx| {
        show(&bridge, &piece(), 46.0, window, cx);
        bridge.failed.borrow_mut().insert(at.clone());
        hide(&bridge, cx);
        bridge.failed.borrow_mut().remove(&at);
        assert!(bridge.faces.borrow().last.is_empty());
        let layout = bridge.board().unwrap().read(cx).layout().clone();
        let request = |size, revision| Requested { size, revision, kernel: Default::default() };
        for status in [Status::Updating, Status::Starting, Status::Off { why: None }, Status::NotNeeded] {
            let restarting = matches!(status, Status::Starting);
            show(&bridge, &piece(), 46.0, window, cx);
            hide(&bridge, cx);
            assert!(bridge.faces.borrow().last.contains_key(&at));
            bridge.faces.borrow_mut().requested.insert(at.clone(), request(WidgetSize::S, 0));
            bridge.invalidate_previews(&Msg::News(News::Status { plugin: at.plugin.clone(), status }), cx);
            let mut faces = bridge.faces.borrow_mut();
            let preview = faces.preview(&piece(), &at, 0, None);
            if restarting {
                assert!(matches!(preview, Some(Preview::Last(_))));
            } else {
                assert!(preview.is_none());
            }
            assert!(faces.drawn_request(&layout, &at, WidgetSize::S).is_none());
        }
        let mut faces = bridge.faces.borrow_mut();
        for (size, revision, expected) in [(WidgetSize::S, 0, Some(0)), (WidgetSize::M, 0, None), (WidgetSize::S, 1, None)] {
            faces.requested.insert(at.clone(), request(size, revision));
            assert_eq!(faces.drawn_request(&layout, &at, WidgetSize::S).map(|r| r.revision), expected);
        }
    }).unwrap();
}

#[gpui::test]
fn a_restart_for_another_language_keeps_the_last_picture(cx: &mut TestAppContext) {
    let (bridge, owner) = home(cx);
    owner.update(cx, |_, window, cx| {
        show(&bridge, &piece(), 46.0, window, cx);
        hide(&bridge, cx);
    }).unwrap();
    let preview = HomePicture(bridge.clone());
    let (_, cx) = cx.add_window_view(move |_, _| preview);
    cx.simulate_resize(size(px(320.0), px(180.0)));
    cx.simulate_accessibility_activation();
    cx.update(|_, cx| {
        for status in [Status::Starting, Status::Running] {
            bridge.invalidate_previews(&Msg::News(News::Status { plugin: "one".into(), status }), cx);
        }
    });
    let shown = labels(cx);
    assert!(shown.iter().any(|text| text == "46"), "{shown:?}");
    assert!(shown.iter().any(|text| text == "上次画面"));
}

#[gpui::test]
fn only_closing_the_last_preview_releases_the_history(cx: &mut TestAppContext) {
    let (bridge, owner) = home(cx);
    owner.update(cx, |_, window, cx| {
        show(&bridge, &piece(), 46.0, window, cx);
        hide(&bridge, cx);
    }).unwrap();
    let open = |cx: &mut TestAppContext| {
        let view = HomePicture(bridge.clone());
        cx.add_window(move |_, _| view)
    };
    let first = open(cx);
    let second = open(cx);
    cx.run_until_parked();
    assert_eq!(bridge.faces.borrow().previews.len(), 2);
    first.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
    assert!(bridge.faces.borrow().last.contains_key(&surface_of(&piece())));
    second.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
    assert!(bridge.faces.borrow().last.is_empty());
}
