use std::{rc::Rc, sync::{Arc, atomic::Ordering}, time::Duration};

use app_kernel::{Patience, Preferences};
use app_kit::{Lang, Motion, Spec, Theme};
use app_shell_core::board::{HOLD_MS, layout::Layout, size::WidgetSize};
use app_shell_settings::{Desk, FreshSettings, OpenFresh};
use app_shell_ui::{HeaderEntry, Host, Island, Room, board::welcome::Welcome};
use fuyu_api::Inbound;
use gpui::{
    AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement, Modifiers, MouseButton,
    ParentElement, Pixels, Point, Render, Role, Styled, TestAppContext, VisualTestContext, Window,
    WindowHandle, div, point, px, size,
};

use super::{ADJUST, Bridge, HOME, Kept, PART, adjust, save};
use crate::offer::fake;

const RUST: &str = "@one/rust";
const NODE: &str = "@two/node";

async fn widgets() -> fake::World {
    let world = fake::World::new();
    world.fakes.node.store(true, Ordering::SeqCst);
    world.fakes.script("meter", || fake::plain(&[], |message, out| {
        match message {
            Inbound::RenderWidget { id, .. } => out.done(*id, fake::page()),
            Inbound::Command { id, .. } => out.done(*id, serde_json::Value::Null),
            _ => {}
        }
        Ok(())
    }));
    let points = r#"points = [{ kind = "widget/v2", id = "meter", title = { zh = "读数", en = "Meter" }, sizes = ["s"] }]"#;
    world.install(RUST, "meter", points).await;
    let folder = world.package(NODE, "1.0.0", "meter", &format!("runtime = \"node\"\n{points}"));
    std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up(RUST).await;
    world.up(NODE).await;
    world
}

struct Rig {
    bridge: Rc<Bridge>,
    island: Entity<Island>,
    view: VisualTestContext,
    store: Preferences,
}

fn home(cx: &mut TestAppContext, run: impl FnOnce(&mut Rig, &mut TestAppContext)) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let world = runtime.block_on(widgets());
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let (bridge, _) = Bridge::new(true);
    bridge.kernel.replace(Some(world.kernel.clone()));
    let host = bridge.clone();
    let owner = cx.add_window(move |_, _| {
        Island::new(host, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
    });
    cx.update(|cx| bridge.feed(owner, cx));
    let island = owner.update(cx, |_, _, cx| cx.entity()).unwrap();
    let mut view = VisualTestContext::from_window(owner.into(), cx);
    view.simulate_resize(size(px(1000.0), px(700.0)));
    view.simulate_accessibility_activation();
    let store = Preferences::open(world.home.path().join("home.json")).0;
    let mut rig = Rig { bridge, island, view, store };
    rig.rebuild();
    rig.advance(Duration::from_secs(1));
    let shown = rig.bridge.widgets_shown();
    assert_eq!(shown.len(), 2);
    assert_ne!(shown[0].surface.instance, shown[1].surface.instance);
    for plugin in [RUST, NODE] {
        let at = shown.iter().find(|at| at.plugin.as_ref() == plugin).unwrap();
        runtime.block_on(world.kernel.command(plugin, "sync", None)).unwrap();
        rig.view.run_until_parked();
        assert!(rig.bridge.face_of(at.surface.instance.as_deref().unwrap()).is_some());
    }
    run(&mut rig, cx);
    assert!(!rig.bridge.home_save_pending());
    assert!(rig.store.get::<Layout>(PART).unwrap().is_none());
    runtime.block_on(world.kernel.close());
}

fn targets(view: &mut VisualTestContext, role: Role, label: &str, disabled: bool) -> Vec<Point<Pixels>> {
    view.run_until_parked();
    view.update(|window, _| {
        let tree = window.last_a11y_tree_update().unwrap();
        let scale = 2.0 * f64::from(window.scale_factor());
        tree.nodes.iter().filter_map(|(_, node)| {
            if node.role() != role || node.label() != Some(label) {
                return None;
            }
            assert_eq!(node.is_disabled(), disabled, "{label}");
            let rect = node.bounds().unwrap();
            Some(point(px(((rect.x0 + rect.x1) / scale) as f32), px(((rect.y0 + rect.y1) / scale) as f32)))
        }).collect()
    })
}

impl Rig {
    fn rebuild(&mut self) {
        let mut layout = Layout::default();
        for plugin in [RUST, NODE] {
            layout.add(plugin, "meter", WidgetSize::S).unwrap();
        }
        let kept = Kept { glance: None, layout: Some(layout), old: None, done: Default::default(), store: self.store.clone() };
        self.view.update(|window, cx| self.island.update(cx, |island, cx| {
            self.bridge.begin_home(|_| {}, island, window, cx);
            self.bridge.kept(kept, island, window, cx);
            self.bridge.welcome(Welcome::Idle, cx);
            self.bridge.open_home(island, window, cx);
            self.bridge.home_seen(true, cx);
        }));
        self.view.run_until_parked();
    }

    fn advance(&mut self, time: Duration) {
        self.view.run_until_parked();
        self.view.executor().advance_clock(time);
        self.view.update(|window, _| window.refresh());
        self.view.run_until_parked();
    }

    fn button(&mut self, label: &str) -> Point<Pixels> {
        let found = targets(&mut self.view, Role::Button, label, false);
        assert_eq!(found.len(), 1, "{label}");
        found[0]
    }

    fn click(&mut self, label: &str) {
        let at = self.button(label);
        self.view.simulate_click(at, Modifiers::default());
        self.view.run_until_parked();
    }

    fn expect(&mut self, editing: bool) {
        let (shown, hidden) = if editing { ("完成调整", "调整布局") } else { ("调整布局", "完成调整") };
        self.button(shown);
        assert!(targets(&mut self.view, Role::Button, hidden, false).is_empty());
        self.view.update(|_, cx| assert_eq!(self.bridge.board().unwrap().read(cx).is_editing(), editing));
    }
}

#[gpui::test]
fn one_header_follows_both_cards_and_every_way_out_of_editing(cx: &mut TestAppContext) {
    home(cx, |rig, _| {
        let board = rig.bridge.board().unwrap();
        let changes = rig.view.update(|_, cx| cx.new(|cx| {
            cx.observe(&board, |changes: &mut Vec<bool>, board, cx| {
                let editing = board.read(cx).is_editing();
                if editing != changes.last().copied().unwrap_or(false) {
                    changes.push(editing);
                }
            }).detach();
            Vec::new()
        }));
        rig.expect(false);
        rig.click("调整布局");
        rig.expect(true);
        rig.click("完成调整");
        rig.expect(true);
        rig.advance(Motion::STANDARD.press_gap + Duration::from_millis(1));
        rig.click("完成调整");
        rig.expect(false);
        for index in [1, 2] {
            let label = format!("读数，第 {index} 个，共 2 个，1 乘 1");
            let at = targets(&mut rig.view, Role::ListItem, &label, false)[0];
            rig.view.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
            rig.advance(Duration::from_secs_f64(HOLD_MS / 1000.0) + Duration::from_millis(1));
            rig.view.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
            rig.expect(true);
            if index == 1 {
                rig.click("完成");
            } else {
                rig.view.update(|window, cx| window.focus(&board.read(cx).focus_handle(cx), cx));
                rig.view.simulate_keystrokes("escape");
            }
            rig.expect(false);
        }
        rig.view.update(|_, cx| assert_eq!(changes.read(cx).as_slice(), &[true, false, true, false, true, false]));
    });
}

struct Previews(Rc<Bridge>, WindowHandle<FreshSettings>);

impl Render for Previews {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entry = HeaderEntry { key: ADJUST.into(), plugin: Default::default(), pages: vec![HOME.into()] };
        let settings = self.1.update(cx, |_, settings, cx| {
            assert!(!self.0.faces.borrow().previews.contains(&settings.window_handle().window_id()));
            self.0.header(&entry, settings, cx)
        }).unwrap();
        let picture = self.0.page_picture(&self.0.home_entry(), size(px(300.0), px(160.0)), window, cx);
        let registered = self.0.header(&entry, window, cx);
        div().flex().flex_col()
            .child(div().id("settings").child(settings))
            .child(div().id("registered").child(registered))
            .child(picture)
    }
}

#[gpui::test]
fn neither_preview_offers_to_start_or_finish_the_live_edit(cx: &mut TestAppContext) {
    home(cx, |rig, cx| {
        let kept = rig.store.clone();
        let opened = OpenFresh { source: Arc::new(Desk::new(kept.clone())), kept, island: None };
        let settings = cx.add_window(move |window, cx| FreshSettings::new_offscreen(opened, window, cx));
        let previews = Previews(rig.bridge.clone(), settings);
        let (_, view) = cx.add_window_view(move |_, _| previews);
        view.simulate_resize(size(px(360.0), px(300.0)));
        view.simulate_accessibility_activation();
        for editing in [false, true] {
            view.update(|window, _| window.refresh());
            let buttons = targets(view, Role::Button, "调整布局", true);
            assert_eq!(buttons.len(), 2);
            assert!(targets(view, Role::Button, "完成调整", false).is_empty());
            for at in buttons {
                view.simulate_click(at, Modifiers::default());
                rig.expect(editing);
            }
            rig.advance(Motion::STANDARD.press_gap + Duration::from_millis(1));
            rig.click(if editing { "完成调整" } else { "调整布局" });
            rig.expect(!editing);
        }
    });
}

#[gpui::test]
fn a_late_finish_cannot_follow_the_header_to_a_rebuilt_home(cx: &mut TestAppContext) {
    home(cx, |rig, _| {
        rig.click("调整布局");
        rig.expect(true);
        let old = rig.bridge.board().unwrap();
        let finish = adjust::press(&rig.bridge);
        rig.rebuild();
        let new = rig.bridge.board().unwrap();
        assert_ne!(old.entity_id(), new.entity_id());
        rig.expect(false);
        rig.click("调整布局");
        rig.expect(true);
        rig.view.update(&finish);
        rig.expect(true);
        rig.view.update(|_, cx| assert!(old.read(cx).is_editing()));
        drop(old);
        rig.view.update(finish);
        rig.expect(true);
        rig.view.update(|_, cx| Theme::new(&Spec { lang: Lang::En, ..Spec::default() }).install(cx));
        rig.advance(Motion::STANDARD.press_gap + Duration::from_millis(1));
        rig.click("Finish editing layout");
        rig.button("Edit layout");
        rig.view.update(|_, cx| assert!(!new.read(cx).is_editing()));
    });
}

#[gpui::test]
fn loading_storage_and_leaving_home_each_block_an_already_drawn_button(cx: &mut TestAppContext) {
    home(cx, |rig, _| {
        let board = rig.bridge.board().unwrap();
        rig.view.update(|_, cx| board.update(cx, |board, cx| {
            let mut layout = board.layout().clone();
            layout.items[1].new_page = true;
            board.set_layout(layout, cx);
        }));
        rig.click("调整布局");
        rig.view.update(|_, cx| board.update(cx, |board, cx| {
            board.turn_to(1, cx);
            assert_eq!(board.page(), 1);
        }));
        rig.expect(true);
        let finish = adjust::press(&rig.bridge);
        rig.view.update(|window, cx| {
            rig.island.update(cx, |island, cx| {
                let mut other = rig.bridge.home_entry();
                other.key = "other#page".into();
                island.set_pages(vec![rig.bridge.home_entry(), other], cx);
                island.go("other#page", window, cx);
            });
            finish(window, cx);
            assert!(board.read(cx).is_editing());
        });
        rig.advance(Duration::from_secs(1));
        rig.view.update(|_, cx| assert!(!board.read(cx).is_editing()));
        for label in ["调整布局", "完成调整"] {
            assert!(targets(&mut rig.view, Role::Button, label, false).is_empty());
        }
        rig.view.update(|window, cx| rig.island.update(cx, |island, cx| island.go(HOME, window, cx)));
        rig.advance(Duration::from_secs(1));
        rig.expect(false);
        rig.view.update(|window, cx| {
            assert!(board.read(cx).focus_handle(cx).is_rendered(window));
            let mut home = rig.bridge.home.borrow_mut();
            let home = home.as_mut().unwrap();
            assert!(home.seen && home.save.ready());
            home.save = save::State::new(board.entity_id(), super::PART);
        });
        rig.click("调整布局");
        rig.expect(false);
        rig.view.update(|_, cx| rig.island.update(cx, |island, cx| rig.bridge.book(island, cx)));
        rig.advance(Duration::from_secs(1));
        assert!(targets(&mut rig.view, Role::Button, "调整布局", false).is_empty());
    });
}
