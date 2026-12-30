use std::{path::PathBuf, sync::{Mutex, atomic::Ordering::SeqCst}};

use fuyu_api::{BoxFuture, Caller, Failure, PluginRuntime::{self, Node as NodeRuntime, Rust}, UserAct, service};
use fuyu_view::{Action, List, button, row_item};

use super::*;

const SEAL: &str = "confirm:save";

service! {
    trait Probe as ProbeV1 = "probe/v1" {
        async fn observe((String, u64)) -> ();
    }
}

#[derive(Default)]
struct Calls(Mutex<Vec<(String, u64, Caller)>>);

impl Probe for Calls {
    fn observe(&self, caller: Caller, (name, seq): (String, u64)) -> BoxFuture<'_, Result<(), Failure>> {
        fake::lock(&self.0).push((name, seq, caller));
        Box::pin(async { Ok(()) })
    }
}

fn package(world: &fake::World, name: &'static str, kind: PluginRuntime) -> PathBuf {
    world.fakes.script(name, move || Box::new(move |message, out| {
        match message {
            Inbound::Start(start) => out.done(start.id, json!({"serves": []})),
            Inbound::Stop { id } | Inbound::Command { id, .. } => out.done(*id, Value::Null),
            Inbound::Render { id, .. } => {
                let row = row_item("choice", "选项").extra(button("确认").on(false).seals(SEAL));
                let tree = column([
                    Node::from(input("label", "标签").submit("send")),
                    Node::from(List::of("items", [row])),
                ]);
                out.done(*id, json!(Node::from(tree)));
            }
            Inbound::Act { seq, .. } => {
                out.call("probe/v1", "observe", json!([name, seq]), Some(*seq));
            }
            _ => {}
        }
        Ok(())
    }));
    let folder = world.package(ID, "1.0.0", name, &format!("runtime = \"{}\"\n{DECLARATION}", kind.as_str()));
    if kind == NodeRuntime {
        world.fakes.node.store(true, SeqCst);
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    folder
}

fn enter(block: &Block, text: &str, cx: &mut TestAppContext) {
    cx.update(|cx| {
        let input = block.page.read(cx).input("label").unwrap();
        input.update(cx, |_, cx| cx.emit(InputSent::Entered(text.to_owned().into())));
    });
}

fn submitted(text: &str) -> Event {
    Event::Act(UserAct::new(Action::of(&"send")).with_value(Some(json!(text))))
}

fn pressed() -> Event {
    let act = UserAct::new(Action::of(&false)).with_list(Some("items".into())).with_row(Some("choice".into()));
    Event::Press { act, seal: SEAL.into() }
}

struct Rig {
    pair: Pair,
    calls: Arc<Calls>,
}

impl Rig {
    fn new(cx: &mut TestAppContext, kind: PluginRuntime) -> Self {
        let calls = Arc::new(Calls::default());
        let pair = Pair::with_package(cx, |world| {
            world.kernel.system("probe", |_| {}, |ctx| {
                ctx.provide::<ProbeV1>(calls.clone());
                Ok(())
            }).unwrap();
            package(world, "first", kind)
        });
        Self { pair, calls }
    }

    fn pending(&self, block: &Block, event: Event) -> Msg {
        Msg::Told {
            at: block.at.clone(), source: block.page.entity_id(),
            version: self.pair.bridge.refresh.borrow().version(&block.local, ""), event,
        }
    }

    fn deliver(&self, cx: &mut TestAppContext, message: Msg) {
        assert!(self.pair.bridge.route_settings(message, &mut cx.to_async()).is_none());
    }

    fn received(&self, cx: &mut TestAppContext, package: &str, expected: &[Option<&str>]) {
        cx.run_until_parked();
        self.pair.runtime.block_on(self.pair.world.kernel.command(ID, "sync", None)).unwrap();
        let messages: Vec<_> = self.pair.messages().into_iter().filter_map(|message| match message {
            Inbound::Act { surface, act, seq } => Some((surface, act, seq)),
            _ => None,
        }).collect();
        assert_eq!(messages.len(), expected.len());
        self.pair.wait(cx, |_| fake::lock(&self.calls.0).len() >= expected.len());
        let calls = fake::lock(&self.calls.0);
        assert_eq!(calls.len(), expected.len());
        for ((surface, act, seq), value) in messages.into_iter().zip(expected) {
            assert_eq!(surface, self.pair.at.surface);
            let (name, _, caller) = calls.iter().find(|(_, id, _)| *id == seq).unwrap();
            assert_eq!(name, package);
            assert!(caller.by_user);
            if let Some(text) = value {
                assert_eq!(act.action, Action::of(&"send"));
                assert_eq!(act.value, Some(json!(text)));
                assert!(act.list.is_none() && act.row.is_none() && caller.click.is_none());
            } else {
                assert_eq!(act.action, Action::of(&false));
                assert_eq!(act.list.as_deref(), Some("items"));
                assert_eq!(act.row.as_deref(), Some("choice"));
                assert!(act.value.is_none());
                let click = caller.click.as_ref().unwrap();
                assert!(click.take(SEAL) && !click.take(SEAL));
            }
        }
    }

    fn close(self, cx: &mut TestAppContext, handles: &[WindowHandle<Second>]) {
        for handle in handles {
            handle.update(cx, |_, window, _| window.remove_window()).unwrap();
        }
        cx.run_until_parked();
        self.pair.finish();
    }
}

#[gpui::test]
fn delayed_actions_from_a_replaced_package_never_reach_the_new_form(cx: &mut TestAppContext) {
    for (before, after) in [(Rust, Rust), (NodeRuntime, NodeRuntime), (Rust, NodeRuntime), (NodeRuntime, Rust)] {
        let rig = Rig::new(cx, before);
        let handle = rig.pair.second(cx);
        let old = rig.pair.block(handle.window_id()).unwrap();
        let slot = old.current().unwrap();
        let late_input = rig.pending(&old, submitted("旧输入"));
        let late_button = rig.pending(&old, pressed());
        let world = &rig.pair.world;
        let folder = package(world, "next", after);
        rig.pair.runtime.block_on(world.kernel.install(folder, false, Patience::User)).unwrap();
        assert!(slot.active() && slot.render_owner().is_none());
        let launches = world.fakes.launches.load(SeqCst);
        rig.deliver(cx, late_input);
        rig.deliver(cx, rig.pending(&old, pressed()));
        assert_eq!(world.fakes.launches.load(SeqCst), launches);
        rig.pair.wait(cx, |_| rig.pair.bridge.settings_views.at(&rig.pair.at).is_empty());

        let entry = rig.pair.entry();
        handle.update(cx, |second, window, cx| second.show(vec![entry], window, cx)).unwrap();
        rig.pair.wait(cx, |_| rig.pair.page(handle.window_id()).is_some());
        let current = rig.pair.block(handle.window_id()).unwrap();
        assert_ne!(old.page.entity_id(), current.page.entity_id());
        rig.deliver(cx, late_button);
        rig.deliver(cx, rig.pending(&current, Event::Act(UserAct::default())));
        rig.deliver(cx, rig.pending(&current, Event::Press { act: UserAct::default(), seal: SEAL.into() }));
        rig.received(cx, "next", &[]);
        enter(&current, "新输入", cx);
        cx.run_until_parked();
        rig.deliver(cx, rig.pending(&current, pressed()));
        rig.received(cx, "next", &[Some("新输入"), None]);
        rig.close(cx, &[handle]);
    }
}

#[gpui::test]
fn matching_keys_in_two_windows_do_not_redirect_events_after_a_form_change(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let left = rig.pair.second(cx);
        let right = rig.pair.second(cx);
        let a = rig.pair.block(left.window_id()).unwrap();
        let b = rig.pair.block(right.window_id()).unwrap();
        assert_eq!(a.current().unwrap().key, b.current().unwrap().key);
        assert_ne!(a.page.entity_id(), b.page.entity_id());
        rig.pair.bridge.tell_settings(&a.local, b.page.entity_id(), submitted("错窗"));
        let late = [rig.pending(&a, submitted("旧表单")), rig.pending(&a, pressed())];
        let entry = rig.pair.entry();
        left.update(cx, |second, window, cx| {
            second.views.close(cx);
            *second = Second::new(window, cx);
            second.show(vec![entry], window, cx);
            cx.notify();
        }).unwrap();
        rig.pair.wait(cx, |_| rig.pair.page(left.window_id()).is_some());
        let current = rig.pair.block(left.window_id()).unwrap();
        assert_ne!(a.page.entity_id(), current.page.entity_id());
        assert!(Rc::ptr_eq(&b, &rig.pair.block(right.window_id()).unwrap()));
        for message in late { rig.deliver(cx, message); }
        enter(&current, "左", cx);
        cx.run_until_parked();
        enter(&b, "右", cx);
        cx.run_until_parked();
        rig.pair.bridge.tell_settings(&b.local, b.page.entity_id(), pressed());
        rig.received(cx, "first", &[Some("左"), Some("右"), None]);
        rig.close(cx, &[left, right]);
    }
}

#[gpui::test]
fn redraw_invalidates_buffered_events_but_both_new_submits_arrive(cx: &mut TestAppContext) {
    for kind in [Rust, NodeRuntime] {
        let rig = Rig::new(cx, kind);
        let handle = rig.pair.second(cx);
        let block = rig.pair.block(handle.window_id()).unwrap();
        let request = block.request.get();
        let late = [rig.pending(&block, submitted("重画前")), rig.pending(&block, pressed())];
        handle.update(cx, |second, _, cx| second.type_caption(Some("draft"), cx)).unwrap();
        rig.pair.wait(cx, |_| rig.pair.caption(handle.window_id()) == Some(json!("draft")));
        assert!(Rc::ptr_eq(&block, &rig.pair.block(handle.window_id()).unwrap()));
        assert_ne!(request, block.request.get());
        for message in late { rig.deliver(cx, message); }
        enter(&block, "第一条", cx);
        enter(&block, "第二条", cx);
        rig.received(cx, "first", &[Some("第一条"), Some("第二条")]);
        rig.close(cx, &[handle]);
    }
}
