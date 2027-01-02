use std::{cell::Cell, sync::atomic::Ordering};

use app_kernel::{Patience, Why};
use app_shell_settings::{PLUGINS, PROVIDERS};
use futures::{FutureExt, channel::oneshot};
use fuyu_api::PluginRuntime::{self, Node, Rust};
use gpui::TestAppContext;
use tokio::runtime::Runtime;

use super::*;
use super::super::tests::{page, settings};
use crate::offer::fake;

const ID: &str = "@one/clock";
const OTHER: &str = "@two/clock";
const FIELDS: &str = r#"
points = [{ kind = "widget/v2", id = "clock", settings = true, title = { zh = "钟", en = "Clock" } }]
settings = [{ key = "size", kind = "number", default = 3, title = { zh = "大小", en = "Size" } }]
"#;

fn target() -> Target {
    Target::Plugin(ID.into())
}

fn field(page: &'static str) -> Target {
    Target::Field { page, plugin: Some(ID.into()), key: "size".into() }
}

struct Fixture<'a> {
    runtime: &'a Runtime,
    world: fake::World,
    kind: PluginRuntime,
    settings: Settings,
}

fn both(cx: &mut TestAppContext, check: impl Fn(&Fixture, &mut TestAppContext)) {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    cx.update(|cx| cx.set_quit_mode(gpui::QuitMode::Explicit));
    for kind in [Rust, Node] {
        let world = runtime.block_on(async { fake::World::new() });
        world.fakes.node.store(true, Ordering::SeqCst);
        let settings = settings(world.home.path(), cx);
        settings.desk.ready(world.kernel.clone());
        let f = Fixture { runtime: &runtime, world, kind, settings };
        f.put(ID, "first", kind);
        check(&f, cx);
        if let Some(window) = f.settings.fresh_window() {
            window.update(cx, |_, window, _| window.remove_window()).unwrap();
        }
        cx.run_until_parked();
        assert!(cx.windows().is_empty());
        runtime.block_on(f.world.kernel.close());
    }
}

impl Fixture<'_> {
    fn put(&self, id: &str, script: &str, kind: PluginRuntime) {
        self.world.fakes.script(script, fake::quiet);
        let spec = if kind == Node { format!("runtime = \"node\"\n{FIELDS}") } else { FIELDS.to_owned() };
        let folder = self.world.package(id, "1.0.0", script, &spec);
        if kind == Node {
            std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        }
        self.runtime.block_on(async {
            self.world.kernel.install(folder, false, Patience::User).await.unwrap();
            self.world.up(id).await;
        });
        let state = installed(&self.world.kernel, id).unwrap();
        assert_eq!((state.runtime, state.version.as_deref()), (kind, Some("1.0.0")));
    }

    fn other_kind(&self) -> PluginRuntime {
        if self.kind == Rust { Node } else { Rust }
    }

    fn hold_close(&self, cx: &mut TestAppContext) -> oneshot::Sender<()> {
        let (done, waited) = oneshot::channel();
        cx.update(|cx| {
            let gate = cx.spawn(async move |_| waited.await.unwrap()).shared();
            self.settings.push_closing(gate, cx);
        });
        done
    }

    fn open_tray(&self, cx: &mut TestAppContext) -> WindowId {
        cx.update(|cx| self.settings.show(Target::Page("tray"), cx));
        cx.run_until_parked();
        assert_eq!(page(&self.settings, cx), "tray");
        self.settings.fresh_window().unwrap().window_id()
    }

    fn expect_closed(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        assert!(cx.windows().is_empty());
        assert!(matches!(*self.settings.fresh.borrow(), Fresh::Closed));
        assert!(self.settings.fresh_entity.borrow().is_none());
    }
}

#[derive(Default)]
struct Attempts {
    requests: usize,
    visits: Vec<Target>,
    raises: Rc<Cell<usize>>,
}

impl Attempts {
    fn ask(&mut self, settings: &Settings, target: Target) -> Opening {
        self.requests += 1;
        Opening::new(settings.receive(Some(target), None).unwrap())
    }

    fn arrive(&mut self, settings: &Settings, request: &Opening, id: WindowId, cx: &mut TestAppContext) {
        request.deliver(settings, |target, _| {
            self.visits.push(target);
            true
        });
        let count = self.raises.clone();
        cx.update(|cx| request.defer_raise(settings, id, move || count.set(count.get() + 1), cx));
    }

    fn expect(&self, requests: usize, visits: &[Target], raises: usize, cx: &mut TestAppContext) {
        cx.run_until_parked();
        assert_eq!((self.requests, self.visits.as_slice(), self.raises.get()), (requests, visits, raises));
    }
}

#[gpui::test]
fn a_replacement_during_close_or_window_creation_cancels_the_only_reason_to_open(cx: &mut TestAppContext) {
    both(cx, |f, cx| {
        let s = &f.settings;
        let done = f.hold_close(cx);
        cx.update(|cx| s.show(target(), cx));
        cx.run_until_parked();
        assert!(s.opening().is_some() && cx.windows().is_empty());
        let last_write = f.hold_close(cx);
        done.send(()).unwrap();
        cx.run_until_parked();
        assert!(s.opening().is_some() && cx.windows().is_empty());
        f.put(ID, "second", f.kind);
        last_write.send(()).unwrap();
        f.expect_closed(cx);

        cx.update(|cx| s.show_without_island(target(), cx));
        assert!(s.opening().is_some());
        f.put(ID, "switched", f.other_kind());
        f.expect_closed(cx);
        cx.update(|cx| s.show(target(), cx));
        cx.run_until_parked();
        assert_eq!(page(s, cx), format!("plugin:{ID}"));
        assert_eq!(cx.windows().len(), 1);
    });
}

#[gpui::test]
fn opening_keeps_the_new_selection_even_if_an_old_origin_arrives_last(cx: &mut TestAppContext) {
    both(cx, |f, cx| {
        let s = &f.settings;
        let done = f.hold_close(cx);
        let old = PluginOrigin::capture(&s.desk, &target()).unwrap();
        cx.update(|cx| s.show(target(), cx));
        f.put(ID, "second", f.kind);
        cx.update(|cx| {
            s.show(target(), cx);
            let accepted = s.opening().unwrap();
            s.show_with_origin(target(), Some(old), cx);
            assert!(accepted.wants_window(s));
        });
        done.send(()).unwrap();
        cx.run_until_parked();
        assert_eq!(page(s, cx), format!("plugin:{ID}"));
        let window = s.fresh_window().unwrap();
        window.update(cx, |_, window, _| window.remove_window()).unwrap();
        f.expect_closed(cx);
        let done = f.hold_close(cx);
        cx.update(|cx| {
            s.show(field(PLUGINS), cx);
            s.show(Target::Page("network"), cx);
        });
        f.put(ID, "third", f.kind);
        done.send(()).unwrap();
        cx.run_until_parked();
        assert_eq!(page(s, cx), "network");
        assert_ne!(window.window_id(), s.fresh_window().unwrap().window_id());
        assert_eq!(cx.windows().len(), 1);
    });
}

#[gpui::test]
fn an_existing_window_rejects_same_version_cross_runtime_and_restored_packages(cx: &mut TestAppContext) {
    both(cx, |f, cx| {
        let s = &f.settings;
        let id = f.open_tray(cx);
        let mut seen = Attempts::default();
        let original = f.world.kernel.plugins().remove(0).manifest.unwrap();
        let first = seen.ask(s, target());
        f.put(ID, "second", f.kind);
        cx.update(|cx| s.show_visit(first.visit.clone(), None, cx));
        seen.arrive(s, &first, id, cx);
        seen.expect(1, &[], 0, cx);
        assert_eq!(page(s, cx), "tray");

        let second = seen.ask(s, field(PLUGINS));
        f.put(ID, "other", f.other_kind());
        seen.arrive(s, &second, id, cx);
        seen.expect(2, &[], 0, cx);

        f.put(ID, "first", f.kind);
        let restored = seen.ask(s, target());
        f.put(ID, "second", f.kind);
        f.put(ID, "first", f.kind);
        seen.arrive(s, &restored, id, cx);
        seen.expect(3, &[], 0, cx);
        assert_eq!(installed(&f.world.kernel, ID).unwrap().matches_manifest(&original), Some(false));
        let current = seen.ask(s, target());
        seen.arrive(s, &current, id, cx);
        seen.expect(4, &[target()], 1, cx);
    });
}

#[gpui::test]
fn a_queued_raise_expires_on_replace_or_another_visit_to_the_same_page(cx: &mut TestAppContext) {
    both(cx, |f, cx| {
        let s = &f.settings;
        let id = f.open_tray(cx);
        let mut seen = Attempts::default();
        let first = seen.ask(s, target());
        seen.arrive(s, &first, id, cx);
        f.put(ID, "next", f.kind);
        seen.expect(1, &[target()], 0, cx);

        let second = seen.ask(s, target());
        seen.arrive(s, &second, id, cx);
        let third = seen.ask(s, target());
        seen.arrive(s, &third, id, cx);
        seen.expect(3, &[target(), target(), target()], 1, cx);
        let last = seen.ask(s, Target::Page("network"));
        seen.arrive(s, &third, id, cx);
        seen.arrive(s, &last, id, cx);
        seen.expect(4, &[target(), target(), target(), Target::Page("network")], 2, cx);
    });
}

#[gpui::test]
fn a_callback_can_navigate_again_and_cannot_raise_a_reopened_window(cx: &mut TestAppContext) {
    both(cx, |f, cx| {
        let s = &f.settings;
        let old_id = f.open_tray(cx);
        let old = Opening::new(s.receive(Some(target()), None).unwrap());
        let count = Rc::new(Cell::new(0));
        cx.update(|cx| {
            assert!(old.deliver(s, |_, _| {
                s.show(Target::Page("network"), cx);
                true
            }));
            let raised = count.clone();
            old.defer_raise(s, old_id, move || raised.set(raised.get() + 1), cx);
        });
        cx.run_until_parked();
        assert_eq!(page(s, cx), "network");
        assert_eq!(count.get(), 0);

        let handle = s.fresh_window().unwrap();
        let mut seen = Attempts::default();
        let closing = seen.ask(s, target());
        seen.arrive(s, &closing, old_id, cx);
        handle.update(cx, |_, window, _| window.remove_window()).unwrap();
        f.expect_closed(cx);
        let new_id = f.open_tray(cx);
        assert_ne!(old_id, new_id);
        seen.expect(1, &[target()], 0, cx);
        let current = seen.ask(s, target());
        seen.arrive(s, &current, new_id, cx);
        seen.expect(2, &[target(), target()], 1, cx);
    });
}

#[gpui::test]
fn editing_values_and_replacing_a_namesake_do_not_cancel_a_visit(cx: &mut TestAppContext) {
    both(cx, |f, cx| {
        let s = &f.settings;
        f.put(OTHER, "namesake", f.kind);
        let done = f.hold_close(cx);
        let owner = PluginOrigin::capture(&s.desk, &target()).unwrap();
        cx.update(|cx| s.show_with_origin(field(PLUGINS), Some(owner), cx));
        f.world.kernel.set(ID, "size", Some(9.into())).unwrap();
        f.put(OTHER, "replaced", f.other_kind());
        done.send(()).unwrap();
        cx.run_until_parked();
        assert_eq!(page(s, cx), format!("plugin:{ID}"));
        assert_eq!(f.world.kernel.settings(ID).unwrap()["size"], 9);
        let id = f.open_tray(cx);
        let wrong = PluginOrigin::capture(&s.desk, &Target::Plugin(OTHER.into())).unwrap();
        cx.update(|cx| s.show_with_origin(target(), Some(wrong), cx));
        assert_eq!(page(s, cx), "tray");
        f.runtime.block_on(f.world.kernel.turn_off(ID, Why::User)).unwrap();
        cx.update(|cx| s.show_without_island(target(), cx));
        cx.run_until_parked();
        assert_eq!(s.fresh_window().unwrap().window_id(), id);
        assert_eq!(page(s, cx), format!("plugin:{ID}"));
    });
}

#[gpui::test]
fn a_retired_kernel_or_an_expired_selection_cannot_replace_an_ordinary_request(cx: &mut TestAppContext) {
    both(cx, |f, cx| {
        let s = &f.settings;
        let id = f.open_tray(cx);
        let mut seen = Attempts::default();
        let original = seen.ask(s, target());
        let other = f.runtime.block_on(async { fake::World::new() });
        s.desk.ready(other.kernel.clone());
        seen.arrive(s, &original, id, cx);
        seen.expect(1, &[], 0, cx);
        s.desk.ready(f.world.kernel.clone());
        let wrong_kernel = PluginOrigin {
            kernel: Arc::downgrade(&other.kernel),
            owner: installed(&f.world.kernel, ID).unwrap(),
        };
        let next = seen.ask(s, Target::Page("network"));
        cx.update(|cx| s.show_with_origin(target(), Some(wrong_kernel), cx));
        let stale = PluginOrigin::capture(&s.desk, &target()).unwrap();
        f.runtime.block_on(f.world.kernel.uninstall(ID, false)).unwrap();
        cx.update(|cx| s.show_with_origin(target(), Some(stale), cx));
        seen.arrive(s, &next, id, cx);
        seen.expect(2, &[Target::Page("network")], 1, cx);
        assert_eq!(page(s, cx), "tray");
        f.runtime.block_on(other.kernel.close());
    });
}

#[gpui::test]
fn failure_drops_the_request_but_keeps_the_quit_fallback(cx: &mut TestAppContext) {
    both(cx, |f, cx| {
        let s = &f.settings;
        let mut seen = Attempts::default();
        let failed = seen.ask(s, target());
        s.fresh.replace(Fresh::Opening(failed.clone()));
        let fallback = cx.update(|cx| {
            s.ask_quit(cx);
            s.attach_opened(Err(std::io::Error::other("boom").into()), cx)
        });
        assert!(fallback);
        f.expect_closed(cx);
        assert!(!failed.deliver(s, |_, _| panic!("开窗失败后不能访问插件页")));
        let id = f.open_tray(cx);
        seen.arrive(s, &failed, id, cx);
        seen.expect(1, &[], 0, cx);
        cx.update(|cx| s.show(target(), cx));
        cx.run_until_parked();
        assert_eq!(page(s, cx), format!("plugin:{ID}"));
    });
}

#[gpui::test]
fn a_plain_open_or_quit_prompt_survives_the_loss_of_its_plugin_target(cx: &mut TestAppContext) {
    both(cx, |f, cx| {
        let s = &f.settings;
        for quit in [false, true] {
            let done = f.hold_close(cx);
            cx.update(|cx| {
                s.show(target(), cx);
                if quit { s.ask_quit(cx); } else { s.show_fresh(None, cx); }
            });
            f.put(ID, if quit { "quit" } else { "plain" }, f.kind);
            done.send(()).unwrap();
            cx.run_until_parked();
            assert_eq!(cx.windows().len(), 1);
            assert_eq!(page(s, cx), "look");
            let handle = s.fresh_window().unwrap();
            handle.update(cx, |_, window, _| window.remove_window()).unwrap();
            f.expect_closed(cx);
        }
    });
}

#[gpui::test]
fn shutdown_while_closing_rejects_new_requests_and_still_waits_for_writes(cx: &mut TestAppContext) {
    both(cx, |f, cx| {
        let s = &f.settings;
        let done = f.hold_close(cx);
        cx.update(|cx| s.show(target(), cx));
        let pending = s.opening().unwrap();
        let drained = cx.update(|cx| s.flush_for_quit(cx)).unwrap();
        cx.update(|cx| s.show(Target::Overview, cx));
        cx.run_until_parked();
        assert!(drained.peek().is_none() && cx.windows().is_empty());
        assert!(!pending.deliver(s, |_, _| panic!("退出时不能导航")));
        done.send(()).unwrap();
        f.expect_closed(cx);
        assert!(drained.peek().is_some());
        cx.update(|cx| s.show(target(), cx));
        f.expect_closed(cx);
    });
}

#[gpui::test]
fn shutdown_after_creation_started_or_before_a_queued_raise_cancels_it(cx: &mut TestAppContext) {
    both(cx, |f, cx| {
        let s = &f.settings;
        cx.update(|cx| {
            s.show(target(), cx);
            assert!(s.flush_for_quit(cx).is_none());
        });
        f.expect_closed(cx);
    });
    both(cx, |f, cx| {
        let s = &f.settings;
        let id = f.open_tray(cx);
        let mut seen = Attempts::default();
        let visit = seen.ask(s, target());
        seen.arrive(s, &visit, id, cx);
        let drained = cx.update(|cx| s.flush_for_quit(cx)).unwrap();
        seen.expect(1, &[target()], 0, cx);
        assert!(drained.now_or_never().is_some());
    });
}

#[gpui::test]
fn unknown_targets_still_reach_the_market_and_special_routes_keep_their_destination(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let cold = settings(folder.path(), cx);
    let waiting = Opening::new(cold.receive(Some(target()), None).unwrap());
    let mut visits = Vec::new();
    waiting.deliver(&cold, |target, _| {
        visits.push(target);
        true
    });
    assert_eq!(visits, [target()]);

    both(cx, |f, cx| {
        let s = &f.settings;
        cx.update(|cx| s.show(Target::Plugin("@missing/clock".into()), cx));
        cx.run_until_parked();
        assert_eq!(page(s, cx), MARKET);
        cx.update(|cx| s.show(Target::Plugin("deputy".into()), cx));
        cx.run_until_parked();
        assert_eq!(page(s, cx), PROVIDERS);
        let request = s.receive(Some(field("pluginMarket")), None).unwrap();
        f.put(ID, "second", f.kind);
        cx.update(|cx| s.show_visit(request, None, cx));
        cx.run_until_parked();
        assert_eq!(page(s, cx), MARKET);
    });
}

#[gpui::test]
fn cold_open_keeps_plugin_origin_across_initial_reload(cx: &mut TestAppContext) {
    both(cx, |f, cx| {
        let s = &f.settings;
        let given = app_shell_settings::OpenFresh { source: s.desk(), kept: s.kept().clone(), island: None };
        let window = cx.add_window(move |window, cx| FreshSettings::new_offscreen(given, window, cx));
        let request = Opening::new(s.receive(Some(target()), None).unwrap());
        s.fresh.replace(Fresh::Opening(request));
        cx.update(|cx| assert!(!s.attach_opened(Ok(window), cx)));
        f.put(ID, "reinstalled", f.kind);
        cx.run_until_parked();
        assert_eq!(page(s, cx), "look");

        window.update(cx, |_, window, _| window.remove_window()).unwrap();
        f.expect_closed(cx);
        cx.update(|cx| s.show(target(), cx));
        cx.run_until_parked();
        assert_eq!(page(s, cx), format!("plugin:{ID}"));
    });
}
