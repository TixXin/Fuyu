use std::{rc::Rc, sync::atomic::Ordering};

use app_kernel::{Limits, Patience, Why};
use app_shell_ui::{Host, Island, Room};
use fuyu_api::{Inbound, Outbound, Point, Surface, raw};
use futures::future::BoxFuture;
use fuyu_view::{Action, Amount, Trail};
use gpui::{TestAppContext, WindowHandle};
use serde_json::{Value, json};
use tokio::runtime::{Builder, Runtime};

use super::*;
use crate::{offer::fake, plugins::bridge::{At, Msg}};

const RUST: &str = "@one/sample";
const NODE: &str = "@two/sample";
const BOTH: [&str; 2] = [RUST, NODE];
const MANIFEST: &str = r#"points = [
    { kind = "island.page/v2", id = "main", title = { zh = "主页", en = "Home" } },
    { kind = "island.collapsed/v2", id = "job", title = { zh = "进度", en = "Progress" } }
]
commands = [{ id = "put", title = { zh = "发布", en = "Publish" } }]"#;

fn surface() -> Surface {
    Surface::new(Point::Collapsed, "job").with_instance(Some("a#b".into()))
}

fn progress(action: Action, value: f64) -> Value {
    json!(Trail::new().with_name("进度".into()).with_on(action).with_progress(Some(Amount::Value(value))))
}

async fn install(world: &fake::World, plugin: &str, script: &str) {
    world.fakes.script(script, || fake::plain(&[], |message, out| {
        if let Inbound::Command { id, input, .. } = message {
            if let Some(item) = input {
                out.said.push(Outbound::Put { surface: surface(), content: raw(item).unwrap() });
            }
            out.done(*id, Value::Null);
        }
        Ok(())
    }));
    if plugin == NODE {
        world.fakes.node.store(true, Ordering::SeqCst);
        let folder = world.package(plugin, "1.0.0", script, &format!("runtime = \"node\"\n{MANIFEST}"));
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        world.kernel.install(folder, false, Patience::User).await.unwrap();
    } else {
        world.install(plugin, script, MANIFEST).await;
    }
    world.up(plugin).await;
}

struct Rig {
    runtime: Runtime,
    world: fake::World,
    bridge: Rc<Bridge>,
    island: WindowHandle<Island>,
}

impl Rig {
    fn new(cx: &mut TestAppContext) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async {
            let world = fake::World::with(Limits { queued: 4, ..fake::quick() });
            for plugin in BOTH {
                install(&world, plugin, "original").await;
            }
            world
        });
        let (bridge, _) = Bridge::new(true);
        bridge.kernel.replace(Some(world.kernel.clone()));
        cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
        let host = bridge.clone();
        let island = cx.add_window(move |_, _| {
            Island::new(host, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
        });
        Self { runtime, world, bridge, island }
    }

    fn put(&self, plugin: &str, value: Value) {
        self.runtime.block_on(self.world.kernel.command(plugin, "put", Some(value))).unwrap();
    }

    fn draw(&self, cx: &mut TestAppContext, plugin: &str) -> TrailTarget {
        self.island.update(cx, |_, _, cx| self.bridge.read_all(Point::Collapsed, Bridge::trails, cx)).unwrap();
        cx.run_until_parked();
        self.island.update(cx, |island, _, _| island.trail_target(&format!("{plugin}#job"))).unwrap().unwrap()
    }

    fn pending(&self, cx: &mut TestAppContext, target: &TrailTarget) -> BoxFuture<'static, AnswerOutcome> {
        let Continue(Ok(mut wait)) = cx.update(|cx| self.bridge.submit_trail(target, cx)) else { panic!() };
        assert!(wait.as_mut().now_or_never().is_none());
        wait
    }

    fn immediate(&self, cx: &mut TestAppContext, target: &TrailTarget) -> TrailReply {
        let Break(reply) = cx.update(|cx| self.bridge.submit_trail(target, cx)) else { panic!() };
        reply
    }

    fn acts(&self, plugin: &str) -> Vec<(Surface, Action)> {
        self.runtime.block_on(self.world.kernel.command(plugin, "put", None)).unwrap();
        fake::lock(&self.world.fakes.heard).iter()
            .filter(|(owner, _)| owner.as_ref() == plugin)
            .filter_map(|(_, text)| match serde_json::from_str::<Inbound>(text).unwrap() {
                Inbound::Act { surface, act, .. } => Some((surface, act.action)),
                _ => None,
            }).collect()
    }

    fn retries(&self) -> Vec<At> {
        let mut messages = self.bridge.messages.borrow_mut();
        let mut retries = Vec::new();
        while let Ok(message) = messages.as_mut().unwrap().try_recv() {
            if let Msg::RetryView(at) = message {
                retries.push(at);
            }
        }
        retries
    }

    fn finish(self, cx: &mut TestAppContext) {
        self.island.update(cx, |_, window, _| window.remove_window()).unwrap();
        cx.run_until_parked();
        self.runtime.block_on(self.world.kernel.close());
    }
}

#[gpui::test]
fn identical_neighbouring_buttons_keep_their_install_and_each_real_click(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    let action = Action::of(&"retry-view");
    for plugin in BOTH {
        rig.put(plugin, progress(action.clone(), 0.1));
    }
    let buttons = BOTH.map(|plugin| rig.draw(cx, plugin));
    let mut expected = [0, 0];
    for (i, target) in buttons.iter().enumerate() {
        rig.put(BOTH[i], progress(action.clone(), 0.6));
        let wait = rig.pending(cx, target);
        assert_eq!(rig.runtime.block_on(wait), AnswerOutcome::Queued);
        expected[i] += 1;
        for (plugin, count) in BOTH.into_iter().zip(expected) {
            assert_eq!(rig.acts(plugin), vec![(surface(), action.clone()); count]);
        }
        assert_eq!(rig.draw(cx, BOTH[i]), *target);
        let first = rig.pending(cx, target);
        let second = rig.pending(cx, target);
        assert_eq!(rig.runtime.block_on(second), AnswerOutcome::Queued);
        assert_eq!(first.now_or_never(), Some(AnswerOutcome::Queued));
        expected[i] += 2;
        assert_eq!(rig.acts(BOTH[i]), vec![(surface(), action.clone()); expected[i]]);
        drop(rig.pending(cx, target));
        expected[i] += 1;
        assert_eq!(rig.acts(BOTH[i]), vec![(surface(), action.clone()); expected[i]]);
        assert_eq!(cx.update(|cx| rig.bridge.try_trail(target, cx)), TrailReply::Accepted);
        expected[i] += 1;
        assert_eq!(rig.acts(BOTH[i]), vec![(surface(), action.clone()); expected[i]]);
    }
    assert!(rig.retries().is_empty());
    rig.finish(cx);
}

#[gpui::test]
fn losing_posted_mail_and_rejecting_a_new_post_have_different_results(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    for plugin in BOTH {
        rig.put(plugin, progress(Action::of(&false), 0.1));
    }
    let targets = BOTH.map(|plugin| rig.draw(cx, plugin));
    let pending = targets.each_ref().map(|target| rig.pending(cx, target));
    drop(rig.runtime);
    for (target, receipt) in targets.iter().zip(pending) {
        assert_eq!(receipt.now_or_never(), Some(AnswerOutcome::Unknown));
        let refused = cx.update(|cx| rig.bridge.submit_trail(target, cx));
        assert!(matches!(refused, Continue(Err(AnswerOutcome::NotQueued))));
        assert_eq!(cx.update(|cx| rig.bridge.try_trail(target, cx)), TrailReply::Rejected);
    }
    rig.island.update(cx, |_, window, _| window.remove_window()).unwrap();
    cx.run_until_parked();
}

#[gpui::test]
fn the_refused_click_never_reappears_and_a_new_click_can_use_the_same_row(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    for plugin in BOTH {
        rig.put(plugin, progress(Action::of(&false), 0.1));
        let target = rig.draw(cx, plugin);
        for n in 0..5 {
            rig.world.kernel.drive(plugin, "fill".into(), f64::from(n), n == 4);
        }
        let refused = rig.pending(cx, &target);
        rig.runtime.block_on(rig.world.until(|world| {
            fake::lock(&world.fakes.heard).iter().any(|(owner, text)| owner.as_ref() == plugin
                && matches!(serde_json::from_str::<Inbound>(text), Ok(Inbound::Drive { final_value: true, .. })))
        }));
        assert!(rig.acts(plugin).is_empty());
        let retry = rig.pending(cx, &target);
        assert_eq!(rig.runtime.block_on(retry), AnswerOutcome::Queued);
        assert_eq!(refused.now_or_never(), Some(AnswerOutcome::NotQueued));
        assert_eq!(rig.acts(plugin), [(surface(), Action::of(&false))]);
    }
    rig.finish(cx);
}

#[gpui::test]
fn opening_a_page_redrawing_locally_and_rejecting_old_bindings_never_post(cx: &mut TestAppContext) {
    let rig = Rig::new(cx);
    for plugin in BOTH {
        rig.put(plugin, progress(Action::default(), 0.1));
        let open = rig.draw(cx, plugin);
        assert_eq!(rig.immediate(cx, &open), TrailReply::Open(format!("{plugin}#main").into()));
        rig.put(plugin, json!(7));
        let retry = rig.draw(cx, plugin);
        assert_eq!(rig.immediate(cx, &open), TrailReply::Rejected);
        assert_eq!(rig.immediate(cx, &retry), TrailReply::Accepted);
        assert_eq!(rig.retries(), [At { plugin: plugin.into(), surface: surface() }]);
        let content = progress(Action::of(&0), 0.3);
        rig.put(plugin, content.clone());
        let before = rig.draw(cx, plugin);
        assert_eq!(rig.immediate(cx, &retry), TrailReply::Rejected);
        rig.runtime.block_on(install(&rig.world, plugin, "replacement"));
        rig.put(plugin, content);
        assert_eq!(rig.immediate(cx, &before), TrailReply::Rejected);
        let current = rig.draw(cx, plugin);
        assert_ne!(before.id(), current.id());
        assert!(rig.acts(plugin).is_empty() && rig.retries().is_empty());
        rig.runtime.block_on(rig.world.kernel.turn_off(plugin, Why::User)).unwrap();
        assert_eq!(rig.immediate(cx, &current), TrailReply::Rejected);
    }
    rig.finish(cx);
}
