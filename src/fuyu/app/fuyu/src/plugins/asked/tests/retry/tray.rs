use std::{cell::RefCell, rc::Rc, sync::atomic::Ordering::SeqCst};

use app_kernel::{Ending, Patience, Refusal, Status, SwitchAction::Retry, SwitchOutcome, SwitchStart, Why};
use app_kit::{Lang, Spec, Theme};
use app_shell_core::{place::Rect, tray::{Deed, Display, TraySettings}};
use app_shell_native::Pixels;
use app_shell_ui::{Standing, tray::{TrayCard, TrayHost}};
use fuyu_api::PluginRuntime::{self, Node, Rust};
use gpui::{
    AppContext, Entity, InputEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseUpEvent,
    Point, TestAppContext, VisualTestContext, accesskit, point, px,
};
use tokio::runtime::{Builder, Runtime};

use super::{Bridge, Mark, TARGETS, World, activity, fault, lock, mark, package, saved, snapshot};
use crate::offer::fake::quiet;

const CARD: &str = r#"points = [{ kind = "tray.card/v2", id = "clock", title = { zh = "钟", en = "Clock" } }]"#;
type Spot = Point<gpui::Pixels>;

struct Tray {
    runtime: Runtime,
    world: World,
    bridge: Rc<Bridge>,
    card: Entity<TrayCard>,
    submitted: Rc<RefCell<Vec<Deed>>>,
    window: VisualTestContext,
}

fn suspend(world: &World) {
    lock(&world.fakes.refuse).push(Refusal::Suspended("same failure".into()));
}

async fn broken(world: &World, id: &str) {
    world.until(|w| matches!(w.kernel.status(id), Some(Status::Broken { .. }))).await;
    assert!(snapshot(world, id).can_retry());
}

async fn replace(world: &World, id: &str, runtime: PluginRuntime, script: &str) {
    let old = snapshot(world, id);
    let folder = package(world, id, runtime, script, CARD);
    world.fakes.script(script, quiet);
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up(id).await;
    world.kernel.turn_off(id, fault()).await.unwrap();
    suspend(world);
    let outcome = world.kernel.apply_plugin_switch(&snapshot(world, id), Retry).await;
    assert_eq!(outcome, Ok(SwitchOutcome::Enabled { written: true, start: SwitchStart::Requested }));
    broken(world, id).await;
    assert!(!old.same_installation(&snapshot(world, id)));
}

impl Tray {
    fn open(cx: &mut TestAppContext, first: &str, other: &str) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async {
            let world = World::new();
            world.fakes.node.store(true, SeqCst);
            world.fakes.script("first", quiet);
            for (id, kind, _) in TARGETS {
                let folder = package(&world, id, kind, "first", CARD);
                suspend(&world);
                world.kernel.install(folder, false, Patience::User).await.unwrap();
                broken(&world, id).await;
            }
            world
        });
        let (bridge, _) = Bridge::new(false);
        bridge.kernel.replace(Some(world.kernel.clone()));
        let screen = Display {
            area: Rect::new(0, 0, 1920, 1080),
            work: Rect::new(0, 0, 1920, 1040),
            scale: 1.0,
        };
        let before = cx.windows();
        let card = cx.update(|cx| {
            let card = cx.new(|cx| TrayCard::headless(bridge.clone(), vec![screen], (1710, 1060), cx));
            bridge.set_tray(card.clone(), cx);
            let cards = &card.read(cx).state().cards;
            assert_eq!(cards.len(), 2);
            assert_eq!(cards[0].title, cards[1].title);
            assert_eq!(cards[0].from, cards[1].from);
            assert!(cards.iter().all(|card| card.standing == Standing::Stuck));
            card.update(cx, |tray, cx| {
                tray.set_settings(TraySettings {
                    cards: vec![first.into(), other.into()],
                    ..TraySettings::default()
                }, cx);
                tray.clicked(Pixels::new(1700, 1050, 24, 24), cx);
            });
            card
        });
        let submitted = Rc::new(RefCell::new(Vec::new()));
        let (heard, weak) = (submitted.clone(), card.downgrade());
        bridge.on_tray_deed(move |deed, cx| {
            assert!(weak.read_with(cx, |tray, cx| tray.is_open(cx)).unwrap());
            heard.borrow_mut().push(deed);
        });
        cx.run_until_parked();
        let handle = cx.windows().into_iter().find(|window| !before.contains(window)).unwrap();
        let mut window = VisualTestContext::from_window(handle, cx);
        window.simulate_accessibility_activation();
        window.update(|window, _| window.refresh());
        window.run_until_parked();
        Self { runtime, world, bridge, card, submitted, window }
    }

    fn sync(&mut self) {
        self.window.cx.update(|cx| self.bridge.sync_tray(cx));
        self.window.run_until_parked();
    }

    fn button(&mut self, index: usize) -> (accesskit::NodeId, Spot) {
        self.window.update(|window, _| {
            let scale = f64::from(window.scale_factor());
            let tree = window.last_a11y_tree_update().unwrap();
            let mut buttons: Vec<_> = tree.nodes.iter().filter_map(|(id, node)| {
                if node.role() != gpui::Role::Button || node.label() != Some("Retry") { return None }
                assert!(node.supports_action(accesskit::Action::Click));
                let area = node.bounds().unwrap();
                let mid = |a, b| px(((a + b) / 2.0 / scale) as f32);
                Some((*id, point(mid(area.x0, area.x1), mid(area.y0, area.y1))))
            }).collect();
            buttons.sort_by(|a, b| a.1.y.partial_cmp(&b.1.y).unwrap());
            buttons[index]
        })
    }

    fn down(&mut self, at: Spot) {
        self.window.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    }

    fn up(&mut self, at: Spot) {
        self.window.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    }

    fn release<R>(&mut self, at: Spot, before_defer: impl FnOnce(&Runtime, &World) -> R) -> R {
        self.window.update(|window, cx| {
            let up = MouseUpEvent { position: at, button: MouseButton::Left, click_count: 1, ..Default::default() };
            window.dispatch_event(up.to_platform_input(), cx);
            assert!(self.submitted.borrow().is_empty());
            before_defer(&self.runtime, &self.world)
        })
    }

    fn rejected(&mut self, before: Mark) {
        self.window.run_until_parked();
        assert!(self.submitted.borrow().is_empty());
        assert_eq!(mark(&self.world), before);
    }

    fn started(&mut self, id: &str, other: &str, before: Mark) {
        self.window.run_until_parked();
        assert_eq!(self.submitted.take(), [Deed::Retry { plugin: id.into() }]);
        assert_eq!(mark(&self.world), before);
        let neighbour = activity(&self.world, other);
        let starts = self.world.heard(id, "\"start\"");
        self.runtime.block_on(self.world.up(id));
        self.window.run_until_parked();
        let after = mark(&self.world);
        assert_eq!(after.roster, before.roster);
        assert_eq!(after.refreshes, before.refreshes + 1);
        assert_eq!(after.launches, before.launches + 1);
        assert_eq!(self.world.heard(id, "\"start\""), starts + 1);
        assert_eq!(self.world.kernel.status(id), Some(Status::Running));
        assert_eq!(activity(&self.world, other), neighbour);
    }

    fn close(mut self) {
        self.bridge.tray_card.take();
        self.window.update(|window, _| window.remove_window());
        self.window.run_until_parked();
        self.runtime.block_on(self.world.kernel.close());
    }
}

fn each(cx: &mut TestAppContext, run: impl Fn(&mut Tray, &str, PluginRuntime, &str)) {
    cx.update(|cx| app_kit::install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
    for (id, kind, other) in TARGETS {
        let mut tray = Tray::open(cx, id, other);
        run(&mut tray, id, kind, other);
        tray.close();
    }
}

#[gpui::test]
fn a_retry_only_submits_once_and_the_other_clock_can_still_retry(cx: &mut TestAppContext) {
    each(cx, |tray, id, _, other| {
        let first = tray.button(0).1;
        let second = tray.button(1).1;
        let before = mark(&tray.world);
        tray.window.cx.update(|cx| tray.bridge.deed(Deed::Retry { plugin: id.into() }, cx));
        tray.rejected(before);
        let before = mark(&tray.world);
        tray.window.simulate_click(first, Modifiers::default());
        tray.started(id, other, before);
        let running = mark(&tray.world);
        tray.window.simulate_click(first, Modifiers::default());
        tray.rejected(running);
        let before = mark(&tray.world);
        tray.window.simulate_click(second, Modifiers::default());
        tray.started(other, id, before);
    });
}

#[gpui::test]
fn an_unsynced_button_rejects_overwrite_reinstall_and_runtime_change(cx: &mut TestAppContext) {
    each(cx, |tray, id, kind, other| {
        for script in ["overwrite", "reinstall", "switch"] {
            let (old, at) = tray.button(0);
            let neighbour = tray.button(1);
            let drawn = tray.window.cx.read(|cx| tray.card.read(cx).state().clone());
            let original = snapshot(&tray.world, id);
            if script == "reinstall" {
                tray.runtime.block_on(tray.world.kernel.uninstall(id, true)).unwrap();
                let missing = mark(&tray.world);
                tray.window.simulate_click(at, Modifiers::default());
                tray.rejected(missing);
                let folder = package(&tray.world, id, kind, script, CARD);
                tray.world.fakes.script(script, quiet);
                suspend(&tray.world);
                tray.runtime.block_on(tray.world.kernel.install(folder, false, Patience::User)).unwrap();
                tray.runtime.block_on(broken(&tray.world, id));
            } else {
                let next = if script != "switch" { kind } else if kind == Node { Rust } else { Node };
                tray.runtime.block_on(replace(&tray.world, id, next, script));
            }
            assert!(!original.same_installation(&snapshot(&tray.world, id)));
            let before = mark(&tray.world);
            tray.window.simulate_click(at, Modifiers::default());
            tray.rejected(before);
            tray.sync();
            if script == "overwrite" {
                tray.window.cx.read(|cx| assert_eq!(tray.card.read(cx).state(), &drawn));
            }
            assert_ne!(old, tray.button(0).0);
            assert_eq!(at, tray.button(0).1);
            assert_eq!(neighbour, tray.button(1));
        }
        let before = mark(&tray.world);
        let fresh = tray.button(0).1;
        tray.window.simulate_click(fresh, Modifiers::default());
        tray.started(id, other, before);
    });
}

#[gpui::test]
fn only_a_change_to_the_held_installation_cancels_the_mouse_press(cx: &mut TestAppContext) {
    each(cx, |tray, id, kind, other| {
        let (old, at) = tray.button(0);
        tray.down(at);
        tray.runtime.block_on(replace(&tray.world, id, kind, "new"));
        let before = mark(&tray.world);
        tray.sync();
        let fresh = tray.button(0);
        assert_ne!(old, fresh.0);
        assert_eq!(at, fresh.1);
        tray.up(at);
        tray.rejected(before);
        tray.down(at);
        tray.runtime.block_on(replace(&tray.world, other, if kind == Node { Rust } else { Node }, "other"));
        let before = mark(&tray.world);
        tray.sync();
        assert_eq!(fresh, tray.button(0));
        tray.up(at);
        tray.started(id, other, before);
    });
}

#[gpui::test]
fn overwrite_between_mouse_up_and_defer_cannot_retarget_the_submission(cx: &mut TestAppContext) {
    each(cx, |tray, id, kind, other| {
        let at = tray.button(0).1;
        tray.down(at);
        let before = tray.release(at, |runtime, world| {
            runtime.block_on(replace(world, id, kind, "after-release"));
            mark(world)
        });
        tray.rejected(before);
        let before = mark(&tray.world);
        let neighbour = tray.button(1).1;
        tray.down(neighbour);
        tray.release(neighbour, |_, _| {});
        tray.started(other, id, before);
    });
}

#[gpui::test]
fn replacement_after_submission_still_meets_the_original_switch_at_apply(cx: &mut TestAppContext) {
    each(cx, |tray, id, kind, other| {
        let at = tray.button(0).1;
        tray.down(at);
        tray.release(at, |_, _| {});
        assert_eq!(tray.submitted.take(), [Deed::Retry { plugin: id.into() }]);
        tray.runtime.block_on(replace(&tray.world, id, kind, "after-submit"));
        let before = mark(&tray.world);
        tray.window.run_until_parked();
        let neighbour = tray.button(1).1;
        tray.window.simulate_click(neighbour, Modifiers::default());
        tray.started(other, id, before);
        assert!(matches!(tray.world.kernel.status(id), Some(Status::Broken { .. })));
    });
}

#[gpui::test]
fn enter_and_space_cannot_finish_an_old_press_on_a_new_card(cx: &mut TestAppContext) {
    each(cx, |tray, id, kind, other| {
        let key = if kind == Rust { "enter" } else { "space" };
        let first = tray.button(0).0;
        let focused = |tray: &mut Tray| tray.window.update(|window, _| window.last_a11y_tree_update().unwrap().focus);
        for _ in 0..20 {
            if focused(tray) == first { break }
            tray.window.simulate_keystrokes("right");
        }
        assert_eq!(focused(tray), first);
        tray.window.simulate_keystrokes(key);
        tray.runtime.block_on(replace(&tray.world, id, kind, "during-key"));
        let before = mark(&tray.world);
        tray.sync();
        assert_eq!(focused(tray), tray.button(0).0);
        let up = || KeyUpEvent { keystroke: Keystroke::parse(key).unwrap() };
        tray.window.simulate_event(up());
        tray.rejected(before);
        let before = mark(&tray.world);
        tray.window.simulate_keystrokes(key);
        tray.window.simulate_event(up());
        tray.started(id, other, before);
    });
}

#[gpui::test]
fn a_disabled_installation_is_never_enabled_by_the_old_button(cx: &mut TestAppContext) {
    each(cx, |tray, id, _, other| {
        let at = tray.button(0).1;
        tray.runtime.block_on(tray.world.kernel.turn_off(id, Why::User)).unwrap();
        let before = mark(&tray.world);
        tray.window.simulate_click(at, Modifiers::default());
        tray.rejected(before);
        assert_eq!(saved(&tray.world, id), Some(Why::User));
        let before = mark(&tray.world);
        let neighbour = tray.button(1).1;
        tray.window.simulate_click(neighbour, Modifiers::default());
        tray.started(other, id, before);
        assert_eq!(saved(&tray.world, id), Some(Why::User));
    });
}

#[gpui::test]
fn a_trial_and_a_hunt_reject_an_unsynced_press(cx: &mut TestAppContext) {
    each(cx, |tray, id, kind, _| {
        let at = tray.button(0).1;
        tray.world.fakes.script("trial", || Box::new(|_, _| Ok(())));
        let folder = package(&tray.world, id, kind, "trial", CARD);
        let kernel = tray.world.kernel.clone();
        let starts = tray.world.heard(id, "\"start\"");
        let trial = tray.runtime.spawn(async move { kernel.install(folder, false, Patience::User).await });
        tray.runtime.block_on(tray.world.until(|w| w.heard(id, "\"start\"") > starts));
        assert!(snapshot(&tray.world, id).update_pending());
        let before = mark(&tray.world);
        tray.window.simulate_click(at, Modifiers::default());
        tray.rejected(before);
        tray.world.fakes.end(id, &Ending::ProcessLost { running: false, alone: true });
        assert!(tray.runtime.block_on(trial).unwrap().is_err());
        tray.runtime.block_on(broken(&tray.world, id));
        tray.sync();
        let at = tray.button(0).1;
        tray.runtime.block_on(tray.world.kernel.begin_hunt()).unwrap();
        assert!(snapshot(&tray.world, id).hunted());
        let before = mark(&tray.world);
        tray.window.simulate_click(at, Modifiers::default());
        tray.rejected(before);
        tray.runtime.block_on(tray.world.kernel.end_hunt()).unwrap();
    });
}

#[gpui::test]
fn a_submitted_start_can_still_fail_before_running(cx: &mut TestAppContext) {
    each(cx, |tray, id, _, other| {
        let before = mark(&tray.world);
        let starts = tray.world.heard(id, "\"start\"");
        let untouched = activity(&tray.world, other);
        suspend(&tray.world);
        let at = tray.button(0).1;
        tray.window.simulate_click(at, Modifiers::default());
        assert_eq!(tray.submitted.take(), [Deed::Retry { plugin: id.into() }]);
        tray.runtime.block_on(tray.world.until(|w| w.fakes.launches.load(SeqCst) > before.launches));
        tray.runtime.block_on(broken(&tray.world, id));
        tray.window.run_until_parked();
        let after = mark(&tray.world);
        assert_eq!(after.refreshes, before.refreshes + 1);
        assert_eq!(after.launches, before.launches + 1);
        assert_eq!(tray.world.heard(id, "\"start\""), starts);
        assert_eq!(activity(&tray.world, other), untouched);
    });
}
