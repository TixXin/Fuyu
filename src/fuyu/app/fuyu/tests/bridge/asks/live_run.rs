use std::sync::atomic::Ordering;

use app_kernel::Patience;
use fuyu_api::{LiveValue, Outbound, PluginRuntime::{self, Node, Rust}};

use super::*;

const ID: &str = "@a/one";
const PAGE: &str = "@a/one#main";

fn price(seq: u64, value: f64) -> Outbound {
    Outbound::LivePut { name: "price".into(), seq, value: LiveValue::Number(value) }
}

pub(super) fn publish(rig: &Rig, plugin: &str, values: impl IntoIterator<Item = (u64, f64)>) {
    let updates: Vec<_> = values.into_iter().map(|(seq, value)| price(seq, value)).collect();
    rig.runtime.block_on(rig.world.kernel.command(plugin, "prices", Some(json!(updates)))).unwrap();
}

fn replace(rig: &Rig, script: &str, kind: PluginRuntime, start: Option<f64>) {
    rig.world.fakes.script(script, move || {
        let mut usual = reading_price();
        Box::new(move |message, out| {
            if matches!(message, Inbound::Start(_)) && let Some(value) = start {
                out.said.push(price(1, value));
            }
            usual(message, out)
        })
    });
    let page = point("island.page/v2", "main", "");
    let spec = format!("runtime = \"{}\"\npoints = [{page}]", kind.as_str());
    let folder = rig.world.package(ID, "1.0.0", script, &spec);
    if kind == Node {
        rig.world.fakes.node.store(true, Ordering::SeqCst);
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    rig.runtime.block_on(rig.world.kernel.install(folder, false, Patience::User)).unwrap();
    rig.runtime.block_on(rig.world.up(ID));
}

#[gpui::test]
fn an_accepted_run_starts_at_one_and_a_silent_replacement_shows_no_price(cx: &mut TestAppContext) {
    let mut rig = Rig::new(cx, &[]);
    replace(&rig, "original", Rust, Some(30.0));
    rig.frame(cx);
    rig.ready(cx);
    rig.open(cx, PAGE);
    rig.see(cx, "启动时先送来的价格", |frame, _| frame.contains("Price 30"));
    for (name, kind, next) in [("same", Rust, 12.0), ("node", Node, 13.0), ("wasm", Rust, 14.0)] {
        publish(&rig, ID, [(3, 33.0)]);
        rig.see(cx, "旧运行的第三笔", |frame, _| frame.contains("Price 33"));
        replace(&rig, name, kind, Some(next));
        let expected = format!("Price {next}");
        rig.see(cx, "接纳时发出的第一笔", |frame, _| frame.contains(&expected));
    }
    replace(&rig, "silent", Node, None);
    rig.see(cx, "新运行还没有价格", |frame, _| frame.contains("Price —"));
    rig.fold(cx);
    rig.frame(cx);
    rig.open(cx, PAGE);
    rig.see(cx, "重新打开也不能沿用旧价", |frame, _| frame.contains("Price —"));
    publish(&rig, ID, [(1, 17.0)]);
    rig.see(cx, "重新打开后收到的第一笔", |frame, _| frame.contains("Price 17"));
    rig.close(cx);
}

#[gpui::test]
fn a_burst_ends_at_the_latest_price_without_any_more_page_requests(cx: &mut TestAppContext) {
    let points = [point("island.page/v2", "main", "")];
    let mut rig = Rig::with(cx, reading_price, &[(ID, &points)], |_| {});
    rig.ready(cx);
    rig.open(cx, PAGE);
    rig.see(cx, "初始价格为空", |frame, _| frame.contains("Price —"));
    let before = rig.world.heard(ID, "render");
    publish(&rig, ID, (1..=512).map(|seq| (seq, seq as f64)));
    publish(&rig, ID, [(512, 90.0), (1, 91.0)]);
    rig.see(cx, "同序号和旧序号均无效", |frame, _| frame.contains("Price 512"));
    assert_eq!(rig.world.heard(ID, "render"), before);
    rig.close(cx);
}
