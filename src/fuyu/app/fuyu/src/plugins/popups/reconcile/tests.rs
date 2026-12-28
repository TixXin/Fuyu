use std::{rc::Rc, sync::{Arc, atomic::Ordering}};

use app_kernel::{Patience, Plugin, Status, Why};
use app_kit::{Spec, Theme, install};
use app_shell_core::place::Rect;
use app_shell_ui::{PopupDeed, PopupHost};
use app_system_base::flow::{Flow, Heard, begin};
use fuyu_api::Failure;
use fuyu_contracts_island::{OpenInstance, UpdateWindow, WindowInfo};
use futures::channel::oneshot;
use gpui::TestAppContext;
use serde_json::json;
use tokio::runtime::{Builder, Runtime};

use super::{Bridge, Inside};
use crate::offer::fake;

const ONE: &str = "@a/one";
const OTHER: &str = "@b/two";
const BAR: &str = r#"window = "small", edge = { side = "bottom", thickness = 40 }"#;
const AUTO: &str = r#"window = "small", edge = { side = "right", thickness = 56, auto_hide = true }"#;
const PLAIN: &str = r#"window = "small""#;

fn manifest(fields: &str) -> String {
    format!(r#"points = [
        {{ kind = "plugin-window/v1", id = "bar", title = {{ zh = "栏", en = "Bar" }}, {fields} }},
        {{ kind = "plugin-window/v1", id = "peek", title = {{ zh = "预览", en = "Preview" }}, window = "side", beside = "bar" }}
    ]"#)
}

fn bar(instance: Option<&str>) -> OpenInstance {
    OpenInstance { window: "bar".into(), instance: instance.map(str::to_owned), at: None }
}

fn visibility(id: &str, visible: bool) -> UpdateWindow {
    UpdateWindow { id: id.into(), visible: Some(visible), ..UpdateWindow::default() }
}

fn receipt(host: &Inside) -> oneshot::Receiver<Result<(), Failure>> {
    let (send, reply) = oneshot::channel();
    host.answer_when_shown(send);
    reply
}

struct Rig {
    bridge: Rc<Bridge>,
    world: fake::World,
    runtime: Runtime,
    heard: Heard,
    _listening: Flow,
}

impl Rig {
    fn new(cx: &mut TestAppContext, fields: &str) -> Self {
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async {
            let world = fake::World::new();
            world.fakes.script("ok", fake::quiet);
            world.install(ONE, "ok", &manifest(fields)).await;
            world.up(ONE).await;
            world
        });
        let (bridge, _) = Bridge::new(false);
        bridge.kernel.replace(Some(world.kernel.clone()));
        let heard = Heard::default();
        let mut listening = bridge.places.changes.listen(ONE, heard.out());
        assert!(begin(&mut listening).is_pending());
        Self { bridge, world, runtime, heard, _listening: listening }
    }

    fn replace(&self, version: &str, fields: &str) {
        let folder = self.world.package(ONE, version, "ok", &manifest(fields));
        self.runtime.block_on(self.world.kernel.install(folder, false, Patience::User)).unwrap();
    }

    fn open(&self, cx: &mut TestAppContext, owner: &str, request: OpenInstance) -> Rc<Inside> {
        let host = cx.update(|cx| self.bridge.show_window(owner, request, false, cx)).unwrap();
        let mut shown = receipt(&host);
        cx.run_until_parked();
        assert_eq!(shown.try_recv().unwrap(), Some(Ok(())));
        host
    }

    fn hide(&self, cx: &mut TestAppContext, id: &str) {
        let reply = cx.update(|cx| self.bridge.change_window(ONE, visibility(id, false), false, cx));
        assert!(reply.unwrap().is_none());
        cx.run_until_parked();
    }

    fn changes(&self) -> Vec<WindowInfo> {
        self.heard.take().into_iter().map(|event| serde_json::from_value(event).unwrap()).collect()
    }

    fn finish(self, cx: &mut TestAppContext) {
        cx.update(|cx| self.bridge.sync_declarations(&[], cx));
        cx.run_until_parked();
        self.runtime.block_on(self.world.kernel.close());
    }
}

#[gpui::test]
fn a_press_before_sync_replaces_the_bar_and_its_preview_only_once(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, BAR);
    let old = rig.open(cx, ONE, bar(None));
    let preview = rig.open(cx, ONE, OpenInstance { window: "peek".into(), ..OpenInstance::default() });
    _ = rig.heard.take();
    rig.replace("2.0.0", AUTO);
    cx.update(|cx| rig.bridge.press_popup(ONE, "bar", cx));
    cx.run_until_parked();
    let current = rig.bridge.popups.borrow()[&old.at].clone();
    assert!(current.host.info.borrow().visible);
    assert!(old.info.borrow().closed && preview.info.borrow().closed);
    assert!(!rig.bridge.shown.borrow().contains(&preview.at));
    cx.update(|cx| {
        let popup = current.popup().unwrap();
        assert!(popup.read(cx).is_open() && popup.read(cx).edge_layers().is_some());
        rig.bridge.sync_windows(cx);
        PopupHost::failed(&*old, cx);
        old.changed(Rect::new(-1500, 0, 50, 900), true, cx);
        current.host.window.get().unwrap().update(cx, |_, window, cx| {
            old.told(PopupDeed::Seen(false), window, cx);
            old.told(PopupDeed::Seen(true), window, cx);
        }).unwrap();
    });
    assert!(current.host.bridge().is_some());
    assert!(!current.host.info.borrow().click_through);
    let changes = rig.changes();
    let states: Vec<_> = changes.iter().map(|info| (info.id.as_str(), info.visible, info.closed)).collect();
    assert_eq!(states, [("peek", false, true), ("bar", false, true), ("bar", true, false)]);
    rig.finish(cx);
}

#[gpui::test]
fn a_named_open_frees_its_slot_before_admission_and_cancels_old_waiters(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, AUTO);
    rig.runtime.block_on(async {
        rig.world.install(OTHER, "ok", &manifest(AUTO)).await;
        rig.world.up(OTHER).await;
    });
    let other = rig.open(cx, OTHER, bar(Some("two")));
    let first = rig.open(cx, ONE, bar(None));
    let (old, mut waiting) = cx.update(|cx| {
        for n in 0..6 {
            rig.bridge.show_window(ONE, bar(Some(&format!("n{n}"))), false, cx).unwrap();
        }
        let host = rig.bridge.show_window(ONE, bar(Some("two")), false, cx).unwrap();
        let waiting = receipt(&host);
        (host, waiting)
    });
    rig.replace("2.0.0", BAR);
    let next = cx.update(|cx| {
        let next = rig.bridge.show_window(ONE, bar(Some("two")), false, cx).unwrap();
        assert!(first.bridge().is_some() && other.bridge().is_some());
        assert!(rig.bridge.popup(&next.at).unwrap().read(cx).edge_layers().is_none());
        next
    });
    assert!(waiting.try_recv().unwrap().unwrap().unwrap_err().is(Failure::CANCELLED));
    assert!(receipt(&old).try_recv().unwrap().unwrap().unwrap_err().is(Failure::CANCELLED));
    let mut shown = receipt(&next);
    cx.update(|cx| rig.bridge.sync_windows(cx));
    cx.run_until_parked();
    assert_eq!(shown.try_recv().unwrap(), Some(Ok(())));
    assert!(first.info.borrow().closed);
    assert!(other.bridge().is_some() && next.bridge().is_some());
    assert_eq!(rig.bridge.popups.borrow().len(), 2);
    let events = rig.changes();
    let two: Vec<_> = events.iter().filter(|event| event.id == "bar#two").collect();
    assert_eq!(two.len(), 2);
    assert!(two[0].closed && !two[0].visible && two[1].visible && !two[1].closed);
    rig.finish(cx);
}

#[gpui::test]
fn a_hidden_window_can_be_restored_by_the_user_before_sync_only(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, PLAIN);
    let request = bar(Some("two"));
    let old = rig.open(cx, ONE, request.clone());
    rig.hide(cx, &request.id());
    let denied = cx.update(|cx| rig.bridge.change_window(ONE, visibility(&request.id(), true), false, cx));
    assert!(denied.err().unwrap().is(Failure::UNSUPPORTED));
    assert!(!old.info.borrow().visible && !old.info.borrow().closed);
    rig.replace("2.0.0", AUTO);
    let change = UpdateWindow {
        title: Some("New".into()), click_through: Some(false), topmost: Some(false),
        ..visibility(&request.id(), true)
    };
    _ = rig.heard.take();
    let mut shown = cx.update(|cx| {
        let next = rig.bridge.change_window(ONE, change, true, cx).unwrap().unwrap();
        let mut shown = receipt(&next);
        assert_eq!(shown.try_recv().unwrap(), None);
        assert!(old.info.borrow().closed && rig.bridge.is_edge(&next.at, cx));
        shown
    });
    cx.run_until_parked();
    assert_eq!(shown.try_recv().unwrap(), Some(Ok(())));
    let changes = rig.changes();
    assert_eq!(changes.len(), 2);
    assert!(changes[0].closed && !changes[0].visible);
    assert!(changes[1].visible && !changes[1].closed && !changes[1].topmost && !changes[1].click_through);
    assert_eq!(changes[1].title, "New");
    assert_eq!(changes[1].id, "bar#two");
    rig.hide(cx, &request.id());
    _ = rig.heard.take();
    rig.replace("3.0.0", PLAIN);
    cx.update(|cx| rig.bridge.sync_windows(cx));
    cx.run_until_parked();
    assert!(rig.bridge.popups.borrow().is_empty());
    let missing = cx.update(|cx| rig.bridge.change_window(ONE, visibility(&request.id(), true), true, cx));
    let failure = missing.err().unwrap();
    assert!(failure.is(Failure::NOT_FOUND) && failure.message.contains("open_window"));
    let events = rig.changes();
    assert_eq!(events.len(), 1);
    assert!(events[0].closed && !events[0].visible);
    let new = rig.open(cx, ONE, request);
    assert!(!cx.update(|cx| rig.bridge.is_edge(&new.at, cx)));
    rig.finish(cx);
}

#[gpui::test]
fn a_background_restore_never_creates_a_replacement(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, AUTO);
    let old = rig.open(cx, ONE, bar(None));
    rig.hide(cx, "bar");
    _ = rig.heard.take();
    rig.replace("2.0.0", BAR);
    let result = cx.update(|cx| rig.bridge.change_window(ONE, visibility("bar", true), false, cx));
    assert!(result.err().unwrap().is(Failure::UNSUPPORTED));
    cx.update(|cx| rig.bridge.sync_windows(cx));
    cx.run_until_parked();
    assert!(old.info.borrow().closed && rig.bridge.popups.borrow().is_empty());
    let events = rig.changes();
    assert_eq!(events.len(), 1);
    assert!(events[0].closed && !events[0].visible);
    rig.finish(cx);
}

fn with_edge(mut owner: Plugin, edge: serde_json::Value) -> Plugin {
    let manifest = Arc::make_mut(owner.manifest.as_mut().unwrap());
    let bar = manifest.points.iter_mut().find(|point| point.id == "bar").unwrap();
    bar.extra.insert("edge".into(), edge);
    owner
}

#[gpui::test]
fn sync_compares_the_declaration_instead_of_the_live_frame_or_manifest_identity(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, BAR);
    let original = rig.world.kernel.plugins().remove(0);
    let mut same = with_edge(original.clone(), json!({
        "side":"bottom", "thickness":40.0, "display":"primary", "auto_hide":false
    }));
    Arc::make_mut(same.manifest.as_mut().unwrap()).points[0].title.en = "Renamed".into();
    for edge in [
        json!({"side":"bottom", "thickness":40, "auto_hide":true}),
        json!({"side":"right", "thickness":40}),
        json!({"side":"bottom", "thickness":72}),
        json!({"side":"bottom", "thickness":40, "length":640}),
        json!({"side":"bottom", "thickness":40, "display":"21"}),
        json!({"side":"bottom", "thickness":0}),
    ] {
        let old = rig.open(cx, ONE, bar(None));
        let new = with_edge(original.clone(), edge.clone());
        cx.update(|cx| {
            old.changed(Rect::new(-1680, -50, 640, 72), false, cx);
            rig.bridge.sync_declarations(std::slice::from_ref(&same), cx);
            assert!(old.bridge().is_some());
            let again = rig.bridge.show_window(ONE, bar(None), false, cx).unwrap();
            assert!(Rc::ptr_eq(&old, &again));
            _ = rig.heard.take();
            rig.bridge.sync_declarations(&[new], cx);
            rig.bridge.sync_windows(cx);
        });
        cx.run_until_parked();
        assert!(rig.bridge.popups.borrow().is_empty(), "{edge}");
        let events = rig.changes();
        assert_eq!(events.len(), 1, "{edge}");
        assert!(events[0].closed && !events[0].visible);
    }
    rig.finish(cx);
}

#[gpui::test]
fn an_unsettled_package_and_a_failed_upgrade_leave_the_original_window_alone(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, AUTO);
    let old = rig.open(cx, ONE, bar(None));
    let mut trying = with_edge(rig.world.kernel.plugins().remove(0), json!({"side":"right", "thickness":56}));
    _ = rig.heard.take();
    for status in [Status::Starting, Status::Waiting { why: "retry".into() }, Status::Updating] {
        trying.status = status;
        cx.update(|cx| {
            rig.bridge.sync_declarations(std::slice::from_ref(&trying), cx);
            let checked = rig.bridge.reconcile_window(old.at.clone(), Some(&trying), cx);
            assert!(checked.err().unwrap().is(Failure::NOT_READY));
            assert!(old.bridge().is_some() && old.info.borrow().visible);
        });
    }
    rig.world.fakes.script("bad", || Box::new(|_, _| fake::crash()));
    let bad = rig.world.package(ONE, "2.0.0", "bad", &manifest(BAR));
    rig.runtime.block_on(async {
        assert!(rig.world.kernel.install(bad, false, Patience::User).await.is_err());
        rig.world.up(ONE).await;
    });
    cx.update(|cx| rig.bridge.sync_windows(cx));
    let again = rig.open(cx, ONE, bar(None));
    assert!(Rc::ptr_eq(&old, &again));
    assert!(!rig.changes().iter().any(|event| event.closed));
    trying.status = Status::Idle;
    cx.update(|cx| rig.bridge.sync_declarations(&[trying], cx));
    assert!(old.info.borrow().closed);
    rig.finish(cx);
}

#[gpui::test]
fn the_same_edge_survives_a_runtime_change_and_disabling_still_closes_it(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, BAR);
    let request = bar(Some("two"));
    let old = rig.open(cx, ONE, request.clone());
    rig.hide(cx, &request.id());
    _ = rig.heard.take();
    rig.world.fakes.node.store(true, Ordering::SeqCst);
    let fields = r#"window = "small", edge = { side = "bottom", thickness = 40, display = "primary" }"#;
    let package = format!("runtime = \"node\"\n{}", manifest(fields));
    let folder = rig.world.package(ONE, "2.0.0", "ok", &package);
    std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    rig.runtime.block_on(rig.world.kernel.install(folder, false, Patience::User)).unwrap();
    cx.update(|cx| rig.bridge.sync_windows(cx));
    assert!(old.bridge().is_some() && old.hidden.get());
    assert!(rig.changes().is_empty());
    let next = rig.open(cx, ONE, request);
    assert!(Rc::ptr_eq(&old, &next));
    rig.runtime.block_on(rig.world.kernel.turn_off(ONE, Why::User)).unwrap();
    cx.update(|cx| {
        rig.bridge.sync_windows(cx);
        rig.bridge.popups_gone(&ONE.into(), cx);
    });
    assert!(!rig.bridge.active(&old.at));
    assert!(old.info.borrow().closed);
    assert_eq!(rig.changes().iter().filter(|event| event.closed).count(), 1);
    rig.finish(cx);
}

#[gpui::test]
fn a_late_first_frame_after_an_upgrade_cannot_confirm_an_obsolete_open(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, BAR);
    let (old, mut shown) = cx.update(|cx| {
        let host = rig.bridge.show_window(ONE, bar(None), false, cx).unwrap();
        host.changed(Rect::new(-1280, -40, 1280, 40), false, cx);
        assert_eq!(rig.bridge.popup_room(&host.at), Some((1280, 40)));
        let shown = receipt(&host);
        (host, shown)
    });
    rig.replace("2.0.0", AUTO);
    cx.run_until_parked();
    assert!(shown.try_recv().unwrap().unwrap().unwrap_err().is(Failure::CANCELLED));
    assert!(rig.bridge.popup_room(&old.at).is_none());
    assert!(!rig.bridge.active(&old.at));
    let events = rig.changes();
    assert_eq!(events.len(), 1);
    assert!(events[0].closed && !events[0].visible);
    let new = rig.open(cx, ONE, bar(None));
    assert!(new.info.borrow().visible && !new.info.borrow().closed);
    rig.finish(cx);
}

#[gpui::test]
fn returning_to_primary_does_not_wait_for_the_old_display_lookup(cx: &mut TestAppContext) {
    let fields = r#"window = "small", edge = { side = "bottom", thickness = 40, display = "21" }"#;
    let rig = Rig::new(cx, fields);
    let old = cx.update(|cx| rig.bridge.show_window(ONE, bar(None), false, cx)).unwrap();
    let mut waiting = receipt(&old);
    assert_eq!(waiting.try_recv().unwrap(), None);
    rig.replace("2.0.0", BAR);
    let current = rig.open(cx, ONE, bar(None));
    assert!(waiting.try_recv().unwrap().unwrap().unwrap_err().is(Failure::CANCELLED));
    assert!(old.info.borrow().closed && current.info.borrow().visible);
    let changes = rig.changes();
    assert_eq!(changes.len(), 2);
    assert!(changes[0].closed && !changes[0].visible && changes[1].visible);
    rig.finish(cx);
}

#[gpui::test]
fn setting_visible_on_an_open_auto_hide_bar_is_not_a_request_for_a_new_window(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, AUTO);
    let old = rig.open(cx, ONE, bar(None));
    _ = rig.heard.take();
    let visible = |cx: &mut TestAppContext| {
        cx.update(|cx| rig.bridge.change_window(ONE, visibility("bar", true), true, cx))
    };
    assert!(visible(cx).unwrap().is_none());
    assert!(rig.changes().is_empty());
    rig.replace("2.0.0", BAR);
    assert!(visible(cx).err().unwrap().is(Failure::NOT_FOUND));
    cx.run_until_parked();
    assert!(old.info.borrow().closed && rig.bridge.popups.borrow().is_empty());
    let changes = rig.changes();
    assert_eq!(changes.len(), 1);
    assert!(changes[0].closed && !changes[0].visible);
    rig.finish(cx);
}

#[gpui::test]
fn without_a_user_action_a_plugin_gets_one_small_window_and_respects_do_not_disturb(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, PLAIN);
    let quietly = |cx: &mut TestAppContext, instance: Option<&str>| {
        cx.update(|cx| rig.bridge.show_quietly(ONE, bar(instance), cx))
    };
    assert!(quietly(cx, None).err().unwrap().is("busy"));
    rig.bridge.keeps_quiet_from(|_, _| false);
    assert!(quietly(cx, None).err().unwrap().is("busy"));
    assert!(rig.bridge.popups.borrow().is_empty());
    rig.bridge.keeps_quiet_from(|_, _| true);
    let first = quietly(cx, None).ok().unwrap();
    let mut shown = receipt(&first);
    cx.run_until_parked();
    assert_eq!(shown.try_recv().unwrap(), Some(Ok(())));
    assert!(first.quiet.get());
    assert!(Rc::ptr_eq(&first, &quietly(cx, None).ok().unwrap()));
    assert!(quietly(cx, Some("two")).err().unwrap().is("busy"));
    rig.hide(cx, "bar");
    assert!(quietly(cx, None).err().unwrap().is(Failure::UNSUPPORTED));
    assert!(quietly(cx, Some("two")).err().unwrap().is("busy"));
    cx.update(|cx| rig.bridge.close_popup(ONE, "bar", cx));
    cx.run_until_parked();
    assert!(quietly(cx, Some("two")).is_ok());
    let pressed = rig.open(cx, ONE, bar(Some("two")));
    assert!(!pressed.quiet.get());
    rig.finish(cx);
}

#[gpui::test]
fn an_edge_bar_never_opens_without_a_user_action(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, BAR);
    rig.bridge.keeps_quiet_from(|_, _| true);
    let denied = cx.update(|cx| rig.bridge.show_quietly(ONE, bar(None), cx));
    assert!(denied.err().unwrap().is(Failure::UNSUPPORTED));
    assert!(rig.bridge.popups.borrow().is_empty());
    rig.finish(cx);
}
