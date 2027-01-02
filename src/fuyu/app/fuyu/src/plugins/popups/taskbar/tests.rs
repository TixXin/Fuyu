use std::sync::Mutex;

use app_kernel::Why;
use app_kit::{Spec, Theme, install};
use app_shell_core::taskbar::{Bar, LOOK_AGAIN_MS, Part};
use app_shell_ui::taskbar::Bars;
use app_system_base::flow::{Flow, Heard, begin};
use fuyu_api::{Caller, PointEntry};
use fuyu_contracts_island::{CloseWindow, OpenInstance, WindowInfo};
use fuyu_system_capture::screen::Rect as Bounds;
use gpui::TestAppContext;
use serde_json::{Value, json};
use tokio::runtime::{Builder, Runtime};

use super::*;
use crate::offer::fake;

const OTHER: &str = r"\\.\DISPLAY2";
const PRIMARY_SCREEN: Rect = Rect::new(0, 0, 1920, 1080);
const SECOND_SCREEN: Rect = Rect::new(1920, 0, 1920, 1080);

fn primary_bar() -> Bar {
    Bar {
        id: 7,
        area: Rect::new(0, 1032, 1920, 48),
        screen: PRIMARY_SCREEN,
        scale: 1.0,
        primary: true,
        covered: false,
        light: false,
        parts: Some(vec![Part::Tray(Rect::new(1700, 1032, 220, 48))]),
    }
}

fn second_bar() -> Bar {
    Bar {
        id: 8,
        area: Rect::new(1920, 1032, 1920, 48),
        screen: SECOND_SCREEN,
        scale: 1.0,
        primary: false,
        covered: false,
        light: false,
        parts: Some(vec![Part::Tray(Rect::new(3620, 1032, 220, 48))]),
    }
}

fn strip_manifest(extra: &str) -> String {
    format!(
        r#"points = [{{ kind = "plugin-window/v1", id = "strip", window = "taskbar", title = {{ zh = "小条", en = "Strip" }}{extra} }}]"#
    )
}

struct Rig {
    bridge: Rc<Bridge>,
    world: fake::World,
    runtime: Runtime,
    bars: Arc<Mutex<Vec<Bar>>>,
    dismissed: Rc<RefCell<BTreeSet<String>>>,
}

impl Rig {
    fn new(cx: &mut TestAppContext, bars: Vec<Bar>, supported: bool) -> Self {
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async {
            let world = fake::World::new();
            world.fakes.script("ok", fake::quiet);
            world
        });
        let bars = Arc::new(Mutex::new(bars));
        let dismissed = Rc::new(RefCell::new(BTreeSet::new()));
        let bridge = Self::make_bridge(&world, &bars, &dismissed, supported);
        Self { bridge, world, runtime, bars, dismissed }
    }

    fn make_bridge(
        world: &fake::World,
        bars: &Arc<Mutex<Vec<Bar>>>,
        dismissed: &Rc<RefCell<BTreeSet<String>>>,
        supported: bool,
    ) -> Rc<Bridge> {
        let (bridge, _) = Bridge::new(false);
        bridge.kernel.replace(Some(world.kernel.clone()));
        bridge.places.taskbar_supported.set(Some(supported));
        let seen = Arc::clone(bars);
        let eyes: Bars = Arc::new(move || seen.lock().unwrap().clone());
        bridge.places.taskbar_eyes.replace(Some(eyes));
        let kept = Rc::clone(dismissed);
        let initial = dismissed.borrow().clone();
        bridge.keeps_taskbar_dismissed(initial, move |set, _| {
            *kept.borrow_mut() = set;
        });
        bridge
    }

    fn install(&self, plugin: &str, extra: &str) {
        self.runtime.block_on(async {
            self.world.install(plugin, "ok", &strip_manifest(extra)).await;
            self.world.up(plugin).await;
        });
    }

    fn listen(&self, plugin: &str) -> (Heard, Flow) {
        let heard = Heard::default();
        let mut flow = self.bridge.places.changes.listen(plugin, heard.out());
        assert!(begin(&mut flow).is_pending());
        (heard, flow)
    }

    fn tick(&self, cx: &mut TestAppContext) {
        cx.executor()
            .advance_clock(std::time::Duration::from_secs_f64(LOOK_AGAIN_MS / 1000.0));
        cx.run_until_parked();
    }

    fn finish(self, cx: &mut TestAppContext) {
        cx.update(|cx| self.bridge.flush_for_quit(cx));
        cx.run_until_parked();
        self.runtime.block_on(self.world.kernel.close());
    }
}

#[test]
fn a_setting_can_override_the_manifest_and_choose_primary_again() {
    let mut point: PointEntry = serde_json::from_value(json!({
        "kind": "plugin-window/v1", "id": "strip", "window": "taskbar",
        "title": { "zh": "小条", "en": "Strip" }
    }))
    .unwrap();
    let default = TaskbarWindow::of(&point).unwrap().unwrap();
    assert_eq!(default.screens, TaskbarScreens::Primary);
    assert!(!default.auto_open);
    point.extra.insert("screen".into(), json!(OTHER));
    point.extra.insert("screen_setting".into(), json!("display"));
    point.extra.insert("auto_open".into(), json!(true));
    let declared = TaskbarWindow::of(&point).unwrap().unwrap();
    assert_eq!(declared.screen_setting.as_deref(), Some("display"));
    assert!(declared.auto_open);
    assert_eq!(
        declared.resolve_screens(None).unwrap(),
        TaskbarScreens::Display(OTHER.into())
    );
    assert_eq!(
        declared.resolve_screens(Some(&json!("primary"))).unwrap(),
        TaskbarScreens::Primary
    );
    assert_eq!(
        declared.resolve_screens(Some(&json!("all"))).unwrap(),
        TaskbarScreens::All
    );
    for bad in [
        json!(null),
        json!(42),
        json!(""),
        json!("left"),
        json!(r"\\.\DISPLAY0"),
    ] {
        assert!(declared.resolve_screens(Some(&bad)).unwrap_err().is(Failure::BAD_PARAMS));
        point.extra.insert("screen".into(), bad);
        assert!(TaskbarWindow::of(&point).is_err());
    }
    point.extra.remove("screen");
    point.extra.insert("screen_setting".into(), json!(false));
    assert!(TaskbarWindow::of(&point).is_err());
}

#[test]
fn a_display_can_move_and_return_with_a_new_windows_number() {
    let display = |id: &str, x| {
        let bounds = Bounds::new(x, -80, 1920, 1080);
        Display::new(id.into(), bounds, bounds, 1.5, false)
    };
    let native = |id: &str, x| {
        let area = Pixels::new(x, -80, 1920, 1080);
        Screen { id: id.into(), area, work: area, scale: 1.5, primary: false, notch: None }
    };
    let mut monitor = Monitor::default();
    let first = display(OTHER, -1920);
    assert_eq!(
        monitor.locate(OTHER, &[first], &[native("device-a", -1920)]),
        Some(Rect::new(-1920, -80, 1920, 1080))
    );
    assert_eq!(monitor.locate(OTHER, &[], &[]), None);
    let reused = display(OTHER, 1920);
    assert_eq!(monitor.locate(OTHER, &[reused], &[native("device-b", 1920)]), None);
    let next = display(r"\\.\DISPLAY4", 3840);
    assert_eq!(
        monitor.locate(OTHER, &[next], &[native("device-a", 3840)]),
        Some(Rect::new(3840, -80, 1920, 1080))
    );
}

#[gpui::test]
fn auto_open_appears_on_all_screens_and_unplug_replug_updates_windows(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, vec![primary_bar(), second_bar()], true);
    rig.install("@a/all", r#", screen = "all", auto_open = true"#);
    cx.update(|cx| rig.bridge.sync_windows(cx));
    cx.run_until_parked();
    let at = At::new("@a/all", Point::Window, "strip");
    assert_eq!(cx.windows().len(), 2);
    assert_eq!(cx.read(|cx| rig.bridge.strip_windows(&at, cx).len()), 2);
    assert!(rig.bridge.popups.borrow()[&at].host.info.borrow().visible);

    *rig.bars.lock().unwrap() = vec![primary_bar()];
    rig.tick(cx);
    assert_eq!(cx.windows().len(), 1);
    assert_eq!(cx.read(|cx| rig.bridge.strip_windows(&at, cx).len()), 1);

    *rig.bars.lock().unwrap() = vec![primary_bar(), second_bar()];
    rig.tick(cx);
    assert_eq!(cx.windows().len(), 2);
    assert_eq!(cx.read(|cx| rig.bridge.strip_windows(&at, cx).len()), 2);
    rig.finish(cx);
}

#[gpui::test]
fn different_screens_coexist_while_same_screen_is_mutually_exclusive(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, vec![primary_bar(), second_bar()], true);
    rig.install("@a/main", r#", screen = "primary""#);
    rig.install("@b/all", r#", screen = "all""#);
    rig.install("@c/rival", r#", screen = "primary""#);

    let open = || OpenInstance { window: "strip".into(), ..Default::default() };
    cx.update(|cx| rig.bridge.show_window("@a/main", open(), false, cx)).unwrap();
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);

    let rival = cx.update(|cx| rig.bridge.show_window("@c/rival", open(), false, cx));
    assert!(rival.err().unwrap().is("busy"));

    cx.update(|cx| rig.bridge.show_window("@b/all", open(), false, cx)).unwrap();
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 2);
    let all_at = At::new("@b/all", Point::Window, "strip");
    assert_eq!(cx.read(|cx| rig.bridge.strip_windows(&all_at, cx).len()), 1);

    cx.update(|cx| rig.bridge.close_popup("@a/main", "strip", cx));
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| rig.bridge.strip_windows(&all_at, cx).len()), 2);
    assert_eq!(cx.windows().len(), 2);
    rig.finish(cx);
}

#[gpui::test]
fn dismissed_by_user_does_not_reopen_until_reopened_manually(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, vec![primary_bar()], true);
    rig.install("@a/auto", r#", screen = "primary", auto_open = true"#);

    cx.update(|cx| rig.bridge.sync_windows(cx));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);

    let host = cx.update(|cx| rig.bridge.window_host(cx));
    let caller = Caller::of(&"@a/auto".into()).with_by_user(true);
    let closed = cx.spawn(async move |_| {
        host.close_window(caller, CloseWindow::new("strip".into())).await
    });
    cx.run_until_parked();
    assert!(rig.runtime.block_on(closed).is_ok());
    assert!(cx.windows().is_empty());
    assert!(rig.dismissed.borrow().contains("@a/auto#strip"));

    let restarted = Rig::make_bridge(&rig.world, &rig.bars, &rig.dismissed, true);
    cx.update(|cx| restarted.sync_windows(cx));
    cx.run_until_parked();
    assert!(cx.windows().is_empty());

    cx.update(|cx| restarted.press_popup("@a/auto", "strip", cx));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    assert!(!rig.dismissed.borrow().contains("@a/auto#strip"));
    cx.update(|cx| restarted.flush_for_quit(cx));
    cx.run_until_parked();
    assert!(cx.windows().is_empty());

    let again = Rig::make_bridge(&rig.world, &rig.bars, &rig.dismissed, true);
    cx.update(|cx| again.sync_windows(cx));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    cx.update(|cx| again.flush_for_quit(cx));
    cx.run_until_parked();
    rig.finish(cx);
}

#[gpui::test]
fn macos_returns_unsupported_and_never_auto_opens(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, vec![primary_bar()], false);
    rig.install("@a/mac", r#", screen = "all", auto_open = true"#);

    cx.update(|cx| rig.bridge.sync_windows(cx));
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
    assert!(rig.bridge.popups.borrow().is_empty());

    let open = OpenInstance { window: "strip".into(), ..Default::default() };
    let result = cx.update(|cx| rig.bridge.show_window("@a/mac", open, false, cx));
    assert!(result.err().unwrap().is(Failure::UNSUPPORTED));
    assert!(cx.windows().is_empty());
    rig.finish(cx);
}

#[gpui::test]
fn disabling_plugin_closes_all_taskbar_strips_and_releases_slots(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, vec![primary_bar(), second_bar()], true);
    rig.install("@a/stop", r#", screen = "all", auto_open = true"#);
    let (heard, _flow) = rig.listen("@a/stop");

    cx.update(|cx| rig.bridge.sync_windows(cx));
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 2);
    assert_eq!(rig.bridge.places.taskbar_slots.borrow().owned_by("@a/stop#strip").len(), 2);
    _ = heard.take();

    rig.runtime.block_on(rig.world.kernel.turn_off("@a/stop", Why::User)).unwrap();
    cx.update(|cx| {
        rig.bridge.sync_windows(cx);
        rig.bridge.popups_gone(&"@a/stop".into(), cx);
    });
    cx.run_until_parked();

    assert!(cx.windows().is_empty());
    assert!(rig.bridge.popups.borrow().is_empty());
    assert!(rig.bridge.places.taskbar_slots.borrow().owned_by("@a/stop#strip").is_empty());
    assert!(!rig.dismissed.borrow().contains("@a/stop#strip"));
    let events: Vec<WindowInfo> = heard
        .take()
        .into_iter()
        .map(|raw: Value| serde_json::from_value(raw).unwrap())
        .collect();
    assert!(events.iter().any(|info| info.id == "strip" && info.closed && !info.visible));
    rig.finish(cx);
}

#[gpui::test]
fn auto_open_waiting_for_a_bar_rejects_manual_open_without_hanging_and_recovers(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, Vec::new(), true);
    rig.install("@a/wait", r#", screen = "primary", auto_open = true"#);

    cx.update(|cx| rig.bridge.sync_windows(cx));
    cx.run_until_parked();
    let at = At::new("@a/wait", Point::Window, "strip");
    assert!(cx.windows().is_empty());
    assert!(rig.bridge.popups.borrow().contains_key(&at));
    assert!(!rig.bridge.popups.borrow()[&at].host.info.borrow().visible);

    let host = cx.update(|cx| rig.bridge.window_host(cx));
    let caller = Caller::of(&"@a/wait".into()).with_by_user(true);
    let opened = cx.spawn(async move |_| {
        host.open_window(caller, OpenInstance { window: "strip".into(), ..Default::default() }).await
    });
    cx.run_until_parked();
    let err = rig.runtime.block_on(opened).unwrap_err();
    assert!(err.is(Failure::NOT_FOUND));
    assert!(rig.bridge.popups.borrow().contains_key(&at));

    *rig.bars.lock().unwrap() = vec![primary_bar()];
    rig.tick(cx);
    assert_eq!(cx.windows().len(), 1);
    assert!(rig.bridge.popups.borrow()[&at].host.info.borrow().visible);
    rig.finish(cx);
}

#[gpui::test]
fn covering_primary_on_all_screens_keeps_secondary_visible_and_rival_does_not_loop(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, vec![primary_bar(), second_bar()], true);
    rig.install("@a/all", r#", screen = "all", auto_open = true"#);
    let (heard, _flow) = rig.listen("@a/all");

    cx.update(|cx| rig.bridge.sync_windows(cx));
    cx.run_until_parked();
    let at = At::new("@a/all", Point::Window, "strip");
    let rival_at = At::new("@b/rival", Point::Window, "strip");
    assert_eq!(cx.windows().len(), 2);
    rig.install("@b/rival", r#", screen = "all", auto_open = true"#);
    cx.update(|cx| rig.bridge.sync_windows(cx));
    cx.run_until_parked();
    assert!(!rig.bridge.popups.borrow().contains_key(&rival_at));

    cx.update(|cx| rig.bridge.sync_windows(cx));
    cx.run_until_parked();
    assert!(!rig.bridge.popups.borrow().contains_key(&rival_at));
    assert!(rig.bridge.places.taskbar_auto_tried.borrow().contains("@b/rival#strip"));
    _ = heard.take();

    let mut covered_primary = primary_bar();
    covered_primary.covered = true;
    *rig.bars.lock().unwrap() = vec![covered_primary, second_bar()];
    rig.tick(cx);

    assert!(rig.bridge.popups.borrow()[&at].host.info.borrow().visible);
    let events: Vec<WindowInfo> = heard
        .take()
        .into_iter()
        .map(|raw: Value| serde_json::from_value(raw).unwrap())
        .collect();
    assert!(!events.iter().any(|info| !info.visible));
    rig.finish(cx);
}
