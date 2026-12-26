use std::sync::Arc;

use fuyu_plugin::api::{BoxFuture, Caller, Inbound, Outbound, UserAct, raw, read_batch};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Action, text};
use fuyu_plugin::{Cx, Env, Failure, Handle, Node, Plugin, Reply, Runtime, SettingKey, Surface, generate_settings, service};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

service! {
    trait Counter as CounterV1 = "counter/v1" {
        async fn increment(u64) -> u64;
    }
}

service! {
    trait Clock as ClockV1 = "timer/v1" {
        async fn now(()) -> Value;
        event clock -> Value;
    }
}

struct Service(Handle<Act>);

impl Counter for Service {
    fn increment(&self, _: Caller, amount: u64) -> BoxFuture<'_, Result<u64, Failure>> {
        Box::pin(async move {
            let time = self.0.now_ms();
            self.0.request(|reply| Act::Increment(amount + time, reply)).await
        })
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Example {
    count: u64,
    note: String,
    #[serde(skip)]
    saved: Vec<bool>,
    #[serde(skip)]
    clock: Option<Handle<Act>>,
}

#[derive(Serialize, Deserialize)]
enum Act {
    Rows,
    Both,
    FullFirst,
    Full,
    Refresh,
    Save(usize),
    #[serde(skip)]
    Increment(u64, Reply<u64>),
}

impl Plugin for Example {
    type Act = Act;

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.clock = Some(cx.handle());
        cx.provide::<CounterV1>(Arc::new(Service(cx.handle())));
        cx.watch(ClockV1::clock(), (), |_| Act::Full);
    }

    fn view(&self, _: &Surface, env: &Env) -> Node {
        let count = SettingKey::<i64>::new("count", Some("30"));
        let display = match count.read(env) {
            Ok(value) => value.to_string(),
            Err(failure) => failure.code,
        };
        text(display).into()
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Increment(0, _) => {}
            Act::Increment(amount, reply) => {
                self.count += amount;
                reply.send(Ok(self.count));
            }
            Act::Rows => {
                cx.only_rows_changed(&Surface::page("a"), "items");
                cx.only_rows_changed(&Surface::page("a"), "items");
            }
            Act::Both => {
                cx.only_rows_changed(&Surface::page("a"), "items");
                cx.post(Act::Full);
            }
            Act::FullFirst => cx.post(Act::Rows),
            Act::Full => assert_eq!(cx.utc_offset_minutes(), cx.time().utc_offset_minutes),
            Act::Save(n) => self.note = "x".repeat(n),
            Act::Refresh => {
                let timer = cx.client::<ClockV1>();
                cx.run(async move { timer.now(Caller::default(), ()).await }, |_| Act::Full);
            }
        }
    }

    fn state_saved(&mut self, saved: bool, _: &mut Cx<Act>) {
        self.saved.push(saved);
    }
}

fn act(host: &mut Fake<Example>, action: Act) {
    host.act(&Surface::page("a"), UserAct { action: Action::of(&action), ..Default::default() });
}

#[test]
fn only_rows_suppresses_other_pages_but_a_full_refresh_wins_in_either_order() {
    let mut host = Fake::<Example>::new().start();
    let a = Surface::page("a");
    let b = Surface::page("b");
    host.show(&a);
    host.show(&b);
    act(&mut host, Act::Rows);
    assert_eq!(host.take_refreshes(), [(a.clone(), Some("items".into()))]);
    act(&mut host, Act::Both);
    assert_eq!(host.take_refreshes(), [(a.clone(), None), (b.clone(), None)]);
    act(&mut host, Act::FullFirst);
    assert_eq!(host.take_refreshes(), [(a, None), (b, None)]);
}

#[test]
fn a_service_waits_for_the_plugin_and_sees_the_injected_clock() {
    let mut runtime = Runtime::<Example>::default();
    runtime.set_clock(40);
    runtime.turn(read_batch(br#"[{"start":{"id":1,"protocol":1,"settings":{},"locale":"en","utc_offset_min":480,"data_dir":""}}]"#));
    let out = runtime.turn(vec![Ok(Inbound::Call {
        id: 8, service: "counter/v1".into(), method: "increment".into(), body: raw(&2).unwrap(), caller: vec![],
    })]);
    assert!(out.iter().any(|m| matches!(m, Outbound::Done { id: 8, body } if body.get() == "42")));
    assert!(out.iter().any(|m| matches!(m, Outbound::State { body } if body.get().contains("\"count\":42"))));
    runtime.set_clock(0);
    let out = runtime.turn(vec![Ok(Inbound::Call {
        id: 9, service: "counter/v1".into(), method: "increment".into(), body: raw(&0).unwrap(), caller: vec![],
    })]);
    assert!(out.iter().any(|m| matches!(m, Outbound::Failed { id: 9, failure } if failure.is(Failure::CANCELLED))));
}

#[test]
fn a_single_sample_tracks_time_zone_changes_from_both_timer_paths() {
    let mut host = Fake::<Example>::new().at(99).utc_offset(480).start();
    let clock = host.plugin().clock.clone().unwrap();
    assert_eq!(clock.time().local_ms, 28_800_099);
    host.pass(1);
    host.emit(ClockV1::clock(), &json!({"unixMs": 100, "utcOffsetMinutes": -60}));
    assert_eq!(clock.time().local_ms, -3_599_900);
    act(&mut host, Act::Refresh);
    let id = host.calls()[0].id;
    host.reply(id, &json!({"unixMs": 100, "utcOffsetMinutes": 345}));
    assert_eq!(clock.time().utc_offset_minutes, 345);
    assert_eq!(clock.now_ms(), 100);
}

#[test]
fn strict_host_keeps_last_good_state_and_reports_failure_then_recovery() {
    let mut host = Fake::<Example>::new().strict().start();
    act(&mut host, Act::Save(1));
    let old = host.saved().cloned();
    act(&mut host, Act::Save(1 << 20));
    assert_eq!(host.saved(), old.as_ref());
    assert_eq!(host.plugin().saved, [false]);
    act(&mut host, Act::Save(2));
    assert_eq!(host.saved().unwrap()["note"], "xx");
    assert_eq!(host.plugin().saved, [false, true]);
}

#[test]
fn settings_keep_zero_separate_from_errors_and_only_default_missing_values() {
    let mut host = Fake::<Example>::new().start();
    let page = Surface::page("a");
    assert_eq!(host.texts(&page), ["30"]);
    for (value, expected) in [(json!(" 7 "), "7"), (json!(0), "0"), (json!(false), "bad-params"), (json!("wrong"), "bad-params")] {
        host.change_settings([("count".into(), value)].into());
        assert_eq!(host.texts(&page), [expected]);
    }
    let generated = generate_settings(r#"
        [package.metadata.fuyu]
        settings = [{ key = "refreshMinutes", kind = "select", title = { zh = "分钟", en = "Minutes" }, default = 30 }]
    "#).unwrap();
    assert!(generated.contains("REFRESH_MINUTES: ::fuyu_plugin::SettingKey<i64>"));
    assert!(generated.contains(r#"new("refreshMinutes", Some("30"))"#));
}
