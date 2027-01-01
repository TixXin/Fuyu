use app_kernel::{News, Patience, Why};
use app_kit::{Spec, Theme, install};
use fuyu_api::{Outbound, PluginRuntime::{self, Node as Js, Rust}};
use serde_json::{Value, json};
use tokio::runtime::{Builder, Runtime};

use super::*;
use crate::plugins::Teller;

mod cards;

const A: &str = "@a/meter";
const B: &str = "@b/meter";
const POINTS: &str = r#"points = [
    { kind = "widget/v2", id = "meter", title = { zh = "水位", en = "Level" } },
    { kind = "island.page/v2", id = "main", title = { zh = "页面", en = "Page" } }
]"#;

fn level(seq: u64, value: f64) -> Outbound {
    Outbound::LivePut { name: "level".into(), seq, value: LiveValue::Number(value) }
}

fn meter(first: Option<f64>, reject: bool) -> fake::Act {
    let mut usual = fake::plain(&[], |_, _| Ok(()));
    Box::new(move |message, out| {
        match message {
            Inbound::Start(_) => {
                if let Some(value) = first {
                    out.said.push(level(1, value));
                }
                usual(message, out)?;
            }
            Inbound::Render { id, .. } if reject => out.done(*id, Value::Null),
            Inbound::RenderWidget { id, .. } => out.done(*id, json!(plain("level"))),
            Inbound::Command { id, input, .. } => {
                if let Some(batch) = input {
                    out.said.extend(serde_json::from_value::<Vec<Outbound>>(batch.clone()).unwrap());
                }
                out.done(*id, Value::Null);
            }
            _ => usual(message, out)?,
        }
        Ok(())
    })
}

struct Meters {
    runtime: Runtime,
    world: fake::World,
    bridge: Rc<Bridge>,
    teller: Teller,
}

impl Meters {
    fn new(cx: &mut TestAppContext) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async { fake::World::new() });
        world.fakes.node.store(true, Ordering::SeqCst);
        let (bridge, teller) = Bridge::new(false);
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        Self { runtime, world, bridge, teller }
    }

    fn settings(cx: &mut TestAppContext) -> Self {
        let meters = Self::new(cx);
        cx.update(|cx| meters.bridge.feed_settings(cx));
        meters.teller.ready(meters.world.kernel.clone());
        meters.flush(cx);
        meters
    }

    fn load(&self, plugin: &str, name: &str, kind: PluginRuntime, first: Option<f64>, reject: bool) {
        self.world.fakes.script(name, move || meter(first, reject));
        let spec = format!("runtime = \"{}\"\n{POINTS}", kind.as_str());
        let package = self.world.package(plugin, "1.0.0", name, &spec);
        if kind == Js {
            std::fs::rename(package.join("plugin.wasm"), package.join("plugin.mjs")).unwrap();
        }
        self.runtime.block_on(async {
            let result = self.world.kernel.install(package, false, Patience::User).await;
            assert_eq!(result.is_err(), reject, "{result:?}");
            self.world.up(plugin).await;
        });
    }

    fn send(&self, plugin: &str, batch: &[Outbound]) {
        self.runtime.block_on(self.world.kernel.command(plugin, "levels", Some(json!(batch)))).unwrap();
    }

    fn flush(&self, cx: &mut TestAppContext) {
        for notice in fake::lock(&self.world.news).drain(..) {
            self.teller.news(notice);
        }
        cx.run_until_parked();
    }

    fn value(&self, plugin: &str) -> Option<Live> {
        self.bridge.bindings.borrow().channels.get(&key(&plugin.into(), "level"))?.now.clone()
    }

    fn bind(&self, cx: &mut TestAppContext) -> Entity<Page> {
        let page = cx.new(|_| Page::new(|_| {}));
        draw(&page, plain("level"), cx);
        let at = At::new(A, Point::Settings, "levels");
        self.bridge.shown.borrow_mut().insert(at.clone());
        cx.update(|cx| self.bridge.bind(&at, &page, cx));
        page
    }
}

impl Drop for Meters {
    fn drop(&mut self) {
        self.runtime.block_on(self.world.kernel.close());
    }
}

fn writable(page: &Entity<Page>, cx: &mut TestAppContext) -> bool {
    cx.update(|cx| page.read(cx).writers().active().any(|writer| writer.as_ref() == "level"))
}

fn observe(page: &Entity<Page>, cx: &mut TestAppContext) -> Entity<usize> {
    cx.new(|cx| {
        cx.observe(page, |changes: &mut usize, _, _| *changes += 1).detach();
        0
    })
}

#[gpui::test]
fn before_notices_arrive_a_new_page_must_not_inherit_the_old_value_or_its_writer(cx: &mut TestAppContext) {
    let rig = Meters::settings(cx);
    rig.load(A, "old", Rust, None, false);
    rig.load(B, "other", Js, Some(0.7), false);
    rig.send(A, &[level(3, 0.3)]);
    rig.flush(cx);
    let old = rig.bind(cx);
    assert!(writable(&old, cx));
    let changes = observe(&old, cx);
    rig.load(A, "silent", Js, None, false);
    let page = rig.bind(cx);
    assert!(!writable(&old, cx));
    assert!(!writable(&page, cx));
    assert_eq!(cx.update(|cx| *changes.read(cx)), 1);
    assert_eq!(rig.value(A), None);
    assert_eq!(rig.value(B), Some(Live::number(0.7)));
    rig.flush(cx);
    let page = rig.bind(cx);
    assert!(!writable(&page, cx));
    let changes = observe(&page, cx);
    rig.send(A, &[
        Outbound::LivePut { name: "level".into(), seq: 100, value: LiveValue::Samples(vec![]) },
        level(1, 0.1),
    ]);
    rig.flush(cx);
    assert_eq!(rig.value(A), Some(Live::number(0.1)));
    assert!(writable(&page, cx));
    assert_eq!(cx.update(|cx| *changes.read(cx)), 1);
    assert_eq!(rig.world.heard(A, "render"), 1);
}

#[gpui::test]
fn only_a_successful_run_can_publish_and_the_original_restarts_at_one_after_rejection(cx: &mut TestAppContext) {
    let rig = Meters::settings(cx);
    rig.load(A, "working", Js, Some(0.1), false);
    rig.send(A, &[level(3, 0.3)]);
    rig.flush(cx);
    assert_eq!(rig.value(A), Some(Live::number(0.3)));
    let before = rig.world.heard(A, "render");
    rig.load(A, "broken", Rust, Some(0.8), true);
    assert_eq!(rig.world.heard(A, "render"), before + 1);
    {
        let news = fake::lock(&rig.world.news);
        let values: Vec<_> = news.iter().filter_map(|news| match news {
            News::Live { value, .. } => Some(value.clone()),
            _ => None,
        }).collect();
        assert_eq!(values, [LiveValue::Number(0.1)]);
    }
    rig.flush(cx);
    assert_eq!(rig.value(A), Some(Live::number(0.1)));
    rig.send(A, &[level(3, 0.4)]);
    rig.flush(cx);
    assert_eq!(rig.value(A), Some(Live::number(0.4)));
    rig.runtime.block_on(async {
        rig.world.kernel.turn_off(A, Why::User).await.unwrap();
        rig.world.kernel.turn_on(A).await.unwrap();
        rig.world.up(A).await;
    });
    rig.flush(cx);
    assert_eq!(rig.value(A), Some(Live::number(0.1)));
    assert_eq!(rig.world.heard(A, "render"), before + 1);
}

#[gpui::test]
fn a_delayed_old_value_is_rejected_before_the_following_update_notice_is_consumed(cx: &mut TestAppContext) {
    let rig = Meters::settings(cx);
    rig.load(A, "first", Rust, Some(0.3), false);
    rig.flush(cx);
    let page = rig.bind(cx);
    let changes = observe(&page, cx);
    rig.send(A, &[level(99, 0.99)]);
    let pending = std::mem::take(&mut *fake::lock(&rig.world.news));
    assert!(pending.iter().any(|notice| matches!(notice, News::Live { seq: 99, .. })));
    for notice in pending {
        rig.teller.news(notice);
    }
    rig.load(A, "second", Rust, Some(0.1), false);
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| *changes.read(cx)), 1);
    assert_eq!(rig.value(A), None);
    assert!(!writable(&page, cx));
    rig.flush(cx);
    assert_eq!(rig.value(A), Some(Live::number(0.1)));
    assert_eq!(rig.world.heard(A, "render"), 1);
}

#[gpui::test]
fn mail_from_an_old_kernel_cannot_change_the_new_reading_or_clear_another_meter(cx: &mut TestAppContext) {
    let rig = Meters::settings(cx);
    let old = Meters::new(cx);
    old.load(A, "departed", Rust, None, false);
    old.send(A, &[level(99, 0.99)]);
    old.runtime.block_on(old.world.kernel.turn_off(A, Why::User)).unwrap();
    rig.load(A, "current", Js, Some(0.1), false);
    rig.load(B, "other", Rust, Some(0.4), false);
    rig.flush(cx);
    let page = rig.bind(cx);
    let changes = observe(&page, cx);
    for notice in fake::lock(&old.world.news).drain(..) {
        rig.teller.news(notice);
    }
    cx.run_until_parked();
    assert_eq!(cx.update(|cx| *changes.read(cx)), 0);
    assert!(writable(&page, cx));
    assert_eq!(rig.value(A), Some(Live::number(0.1)));
    assert_eq!(rig.value(B), Some(Live::number(0.4)));
    rig.send(A, &[level(2, 0.2)]);
    rig.flush(cx);
    assert_eq!(cx.update(|cx| *changes.read(cx)), 1);
}
