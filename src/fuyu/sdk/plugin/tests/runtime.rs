use std::sync::Arc;

use fuyu_plugin::api::{BoxFuture, Caller, Inbound, Outbound, UserAct, raw, read_batch};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Action, Trail, button, column, input, text};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface, Texts, parse_texts, service};
use serde::{Deserialize, Serialize};
use serde_json::json;

service! {
    pub trait Well as WellV1 = "well/v1" {
        async fn draw(u32) -> u32;
        stream fn fill(()) -> u32;
        event rained -> u32;
        state level(u32) -> u32;
    }
}

struct Fixed;

impl Well for Fixed {
    fn draw(&self, _caller: Caller, request: u32) -> BoxFuture<'_, Result<u32, Failure>> {
        Box::pin(async move {
            if request > 5 { Err(Failure::new("dry", "no water")) } else { Ok(request * 2) }
        })
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Water {
    cups: u32,
    #[serde(default)]
    note: String,
    #[serde(skip)]
    last_error: String,
}

#[derive(Serialize, Deserialize)]
enum Act {
    Drink,
    Twice,
    Draw(u32),
    Drawn(Result<u32, Failure>),
    Rain(u32),
    Note,
}

impl Plugin for Water {
    type Act = Act;

    const TEXT: Texts = Texts { zh: "[w]\ncups = \"{n} 杯\"", en: "[w]\ncups = \"{n} cups\"" };

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(WellV1::rained(), (), Act::Rain);
        self.mark(cx);
    }

    fn watch_failed(&mut self, _: fuyu_plugin::Watch, failure: Failure, _: bool, _: &mut Cx<Act>) {
        self.last_error = failure.code;
    }

    fn events_missed(&mut self, _: fuyu_plugin::Watch, from: u64, to: u64, _: &mut Cx<Act>) {
        self.note = format!("{from}-{to}");
    }

    fn command(&mut self, _: &str, cx: &mut Cx<Act>) {
        cx.watch(WellV1::level(), 1, Act::Rain);
        cx.watch(WellV1::level(), 2, Act::Rain);
        cx.publish_for(WellV1::level(), 2, &self.cups);
    }

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        column([
            Node::from(text(env.tf("w.cups", &[("n", &self.cups)]))),
            text(self.last_error.as_str()).into(),
            button("drink").on(Act::Drink).into(),
            button("twice").on(Act::Twice).into(),
            button("draw").on(Act::Draw(2)).into(),
            button("drain").on(Act::Draw(9)).into(),
            input("note", "note").submit(Act::Note).into(),
        ])
        .into()
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Drink => self.cups += 1,
            Act::Twice => {
                cx.post(Act::Drink);
                cx.post(Act::Drink);
            }
            Act::Draw(amount) => {
                let well = cx.service::<WellV1>();
                cx.run(async move { well.draw(Caller::default(), amount).await }, Act::Drawn);
            }
            Act::Drawn(Ok(cups)) => self.cups += cups,
            Act::Drawn(Err(failure)) => self.last_error = failure.code,
            Act::Rain(cups) => {
                self.cups += cups;
                if cups == 7 {
                    let well = cx.service::<WellV1>();
                    cx.run(async move { well.draw(Caller::default(), 1).await }, |_| Act::Draw(3));
                } else if cups == 8 {
                    cx.post(Act::Draw(2));
                    let handle = cx.handle();
                    let well = cx.service::<WellV1>();
                    cx.send(async move {
                        handle.post(Act::Draw(3));
                        let (out, _) = fuyu_plugin::each(move |n| handle.post(Act::Draw(n)));
                        well.fill(Caller::default(), (), out).await
                    });
                }
            }
            Act::Note => self.note = cx.value().unwrap_or_default(),
        }
        self.mark(cx);
    }
}

impl Water {
    fn mark(&self, cx: &mut Cx<Act>) {
        let count = cx.tf("w.cups", &[("n", &self.cups)]);
        cx.trail("cups", &Trail { text: count, name: "water".into(), ..Trail::default() });
    }
}

fn page() -> Surface {
    Surface::page("water")
}

#[test]
fn acts_change_state_and_the_new_state_is_handed_over() {
    let mut fake = Fake::<Water>::new().start();
    assert_eq!(fake.saved(), None);
    fake.click(&page(), "drink");
    fake.click(&page(), "twice");
    fake.submit(&page(), "note", "hot");
    assert_eq!(fake.saved(), Some(&json!({"cups": 3, "note": "hot"})));
    assert_eq!(fake.trail("cups").unwrap().text, "3 杯");

    let again = Fake::<Water>::new().state(fake.stop()).locale("en").start();
    assert_eq!(again.trail("cups").unwrap().text, "3 cups");
}

#[test]
fn only_a_visible_surface_is_asked_to_redraw() {
    let mut fake = Fake::<Water>::new().start();
    fake.click(&page(), "drink");
    assert_eq!(fake.take_changed(), []);
    fake.show(&page());
    fake.click(&page(), "drink");
    assert_eq!(fake.take_changed(), [page()]);
}

#[test]
fn a_call_comes_back_as_an_act_whether_it_worked_or_not() {
    let mut fake = Fake::<Water>::new().serve::<WellV1>(Arc::new(Fixed)).start();
    fake.click(&page(), "draw");
    assert_eq!(fake.plugin().cups, 4);
    fake.click(&page(), "drain");
    assert_eq!(fake.plugin().last_error, "dry");
}

#[test]
fn a_call_nobody_answers_waits_and_the_page_still_works() {
    let mut fake = Fake::<Water>::new().start();
    fake.click(&page(), "draw");
    fake.click(&page(), "drink");
    let call = fake.calls()[0].clone();
    assert_eq!((call.service.as_str(), call.method.as_str(), &call.body), ("well/v1", "draw", &json!(2)));
    fake.reply(call.id, &7);
    assert_eq!(fake.plugin().cups, 8);
    assert!(fake.calls().is_empty());
}

#[test]
fn a_subscription_turns_into_acts() {
    let mut fake = Fake::<Water>::new().start();
    assert_eq!(fake.emit(WellV1::rained(), &5), 1);
    assert_eq!(fake.plugin().cups, 5);
}

#[test]
fn a_subscription_has_its_own_failure_and_gap_callbacks_and_survives_a_retry() {
    let mut fake = Fake::<Water>::new().start();
    fake.send(Inbound::WatchFailed {
        watch: 1,
        failure: Failure::new("offline", "lost"),
        retrying: true,
    });
    assert_eq!(fake.plugin().last_error, "offline");
    fake.send(Inbound::Gap { watch: 1, from: 3, to: 8 });
    assert_eq!(fake.plugin().note, "3-8");
    fake.emit(WellV1::rained(), &4);
    assert_eq!(fake.plugin().cups, 4);
    fake.send(Inbound::Failed { id: 1, failure: Failure::new("no-method", "old host") });
    assert_eq!(fake.plugin().last_error, "no-method");
    assert_eq!(fake.emit(WellV1::rained(), &9), 0);
    assert_eq!(fake.plugin().cups, 4);
}

#[test]
fn a_parameterized_publication_carries_its_parameter_and_the_fake_filters_by_it() {
    let mut fake = Fake::<Water>::new().strict().start();
    fake.command("level");
    assert_eq!(fake.emit(WellV1::level(), &9), 0);
    assert_eq!(fake.emit_for(WellV1::level(), 2, &5), 1);
    assert_eq!(fake.plugin().cups, 5);
    let mut runtime = fuyu_plugin::Runtime::<Water>::default();
    let out = runtime.turn(vec![Ok(Inbound::Command { id: 1, command: "level".into(), input: None })]);
    assert!(out.iter().any(|message| matches!(message,
        Outbound::Publish { param: Some(param), full: true, body, during: Some(1), .. }
            if param.get() == "2" && body.get() == "0"
    )));
}

#[test]
fn calls_caused_by_an_event_say_so_all_the_way_down_the_chain() {
    let mut fake = Fake::<Water>::new().start();
    fake.emit(WellV1::rained(), &7);
    let first = fake.calls()[0].clone();
    assert!(first.during.is_some());
    fake.reply(first.id, &2);
    assert_eq!(fake.calls()[0].during, first.during);

    fake.click(&page(), "draw");
    let clicked = fake.calls().last().unwrap().during;
    assert!(clicked.is_some() && clicked != first.during);
}

#[test]
fn posts_from_an_event_its_task_and_a_stream_part_keep_the_same_cause() {
    let mut fake = Fake::<Water>::new().start();
    fake.emit(WellV1::rained(), &8);
    let fill = fake.calls().iter().find(|call| call.method == "fill").unwrap().clone();
    assert!(fill.during.is_some());
    fake.send(Inbound::Part { id: fill.id, body: raw(&4).unwrap() });
    assert_eq!(fake.calls().len(), 4);
    for call in fake.calls() {
        assert_eq!(call.during, fill.during, "{}", call.body);
    }
}

#[test]
#[should_panic(expected = "插件启动失败")]
fn state_that_cannot_be_read_stops_the_start_instead_of_being_overwritten() {
    Fake::<Water>::new().state(json!({"cups": "many"})).start();
}

#[derive(Default, Serialize, Deserialize)]
struct Grid {
    revision: u32,
    cells: std::collections::BTreeMap<(u32, u32), u32>,
}

impl Plugin for Grid {
    type Act = bool;

    fn view(&self, _surface: &Surface, _env: &Env) -> Node {
        text("").into()
    }

    fn act(&mut self, put: bool, _cx: &mut Cx<bool>) {
        self.revision += 1;
        if put {
            self.cells.insert((1, 2), 3);
        } else {
            self.cells.clear();
        }
    }
}

#[test]
fn a_state_that_cannot_be_encoded_leaves_the_last_good_state_until_recovery() {
    let mut fake = Fake::<Grid>::new().start();
    let change = |put: bool| UserAct { action: Action::of(&put), ..UserAct::default() };
    fake.act(&page(), change(false));
    let good = json!({"revision": 1, "cells": {}});
    assert_eq!(fake.saved(), Some(&good));
    fake.act(&page(), change(true));
    assert!(serde_json::to_vec(fake.plugin()).is_err());
    assert_eq!(fake.saved(), Some(&good));
    fake.act(&page(), change(false));
    assert_eq!(fake.saved(), Some(&json!({"revision": 3, "cells": {}})));
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Secretive {
    cups: u32,
    #[serde(skip)]
    words: String,
    #[serde(skip)]
    told: Vec<bool>,
}

#[derive(Serialize, Deserialize)]
enum Say {
    Words(String),
}

impl Plugin for Secretive {
    type Act = Say;

    fn view(&self, _surface: &Surface, _env: &Env) -> Node {
        text(self.words.as_str()).into()
    }

    fn act(&mut self, Say::Words(words): Say, _cx: &mut Cx<Say>) {
        self.words = words;
    }

    fn settings_changed(&mut self, cx: &mut Cx<Say>) {
        self.cups = cx.setting::<u32>("pairs") * 2;
        self.words = cx.setting("words");
    }

    fn in_memory(&self) -> Option<serde_json::Value> {
        (!self.words.is_empty()).then(|| json!(self.words))
    }

    fn bring_back(&mut self, kept: serde_json::Value) {
        self.words = kept.as_str().unwrap_or_default().to_owned();
    }

    fn state_saved(&mut self, saved: bool, _cx: &mut Cx<Say>) {
        self.told.push(saved);
    }

    fn stop(&mut self, _cx: &mut Cx<Say>) {
        self.words.push('.');
    }
}

fn say(fake: &mut Fake<Secretive>, words: &str) {
    let act = fuyu_plugin::api::UserAct { action: fuyu_plugin::view::Action::of(&Say::Words(words.to_owned())), ..Default::default() };
    fake.act(&page(), act);
}

#[test]
fn settings_alone_hand_over_derived_state_and_memory_in_the_same_turn() {
    let mut fake = Fake::<Secretive>::new().start();
    fake.change_settings([("pairs".into(), json!(3)), ("words".into(), json!("warm"))].into());
    assert_eq!(fake.saved(), Some(&json!({"cups": 6})));
    assert_eq!(fake.in_memory(), Some(&json!("warm")));
}

#[test]
fn what_stays_in_memory_is_handed_over_apart_from_the_state_and_comes_back() {
    let mut fake = Fake::<Secretive>::new().start();
    assert_eq!(fake.in_memory(), None);
    say(&mut fake, "private");
    assert_eq!(fake.in_memory(), Some(&json!("private")));
    let state = fake.stop();
    assert!(!state.to_string().contains("private"));
    let kept = fake.in_memory().cloned().unwrap();
    assert_eq!(kept, json!("private."));

    let mut fake = Fake::<Secretive>::new().state(state).memory(kept).start();
    assert_eq!(fake.plugin().words, "private.");
    say(&mut fake, "");
    assert_eq!(fake.in_memory(), None);
    fake.state_saved(false);
    fake.state_saved(true);
    assert_eq!(fake.plugin().told, [false, true]);

    let fake = Fake::<Secretive>::new().memory(json!({ "of": "another version" })).start();
    assert_eq!((fake.plugin().words.as_str(), fake.in_memory()), ("", None));
}

#[test]
fn a_message_from_a_newer_host_is_answered_unsupported() {
    let mut guest = fuyu_plugin::Runtime::<Water>::default();
    let out = guest.turn(read_batch::<Inbound>(br#"[
        {"dance":{"id":9}},
        {"act":{"surface":{"point":"future/v1","id":"a"},"act":{"action":"\"Drink\""}}},
        {"render":{"id":10,"surface":{"point":"future/v1","id":"a"},"frame":{"width":2,"height":3,"dark":false}}}
    ]"#));
    let wire = serde_json::to_value(&out).unwrap();
    assert_eq!(guest.plugin().cups, 0);
    assert_eq!(out.len(), 2);
    for (index, id) in [9, 10].into_iter().enumerate() {
        assert_eq!(wire[index]["failed"]["id"], id);
        assert_eq!(wire[index]["failed"]["failure"]["code"], "unsupported");
    }
}

#[test]
fn texts_read_the_flat_form_and_refuse_anything_else() {
    let read = parse_texts("# note\n[a]\nx = \"say \\\"hi\\\"\"\ny = 'C:\\path'\n").unwrap();
    assert_eq!(read["a.x"], "say \"hi\"");
    assert_eq!(read["a.y"], "C:\\path");
    assert!(parse_texts("x = 1").is_err());
    assert!(parse_texts("x = \"a\"\nx = \"b\"").is_err());
}

#[derive(Default, Serialize, Deserialize)]
struct Closing(u32);

impl Plugin for Closing {
    type Act = u32;

    fn view(&self, _: &Surface, _: &Env) -> Node {
        text("closing").into()
    }

    fn act(&mut self, amount: u32, cx: &mut Cx<u32>) {
        self.0 += amount;
        let well = cx.service::<WellV1>();
        cx.send(async move { well.draw(Caller::default(), 1).await.map(drop) });
    }

    fn stop(&mut self, cx: &mut Cx<u32>) {
        let well = cx.service::<WellV1>();
        cx.run(async move { well.draw(Caller::default(), 2).await }, Result::unwrap);
    }
}

#[test]
fn stopping_waits_for_the_action_and_the_call_it_sends() {
    let mut guest = fuyu_plugin::Runtime::<Closing>::default();
    let mut out = guest.turn(vec![Ok(Inbound::Stop { id: 42 })]);
    for value in [4, 2] {
        assert!(!out.iter().any(|msg| matches!(msg, Outbound::Done { id: 42, .. })));
        let call = out.iter().find_map(|msg| match msg {
            Outbound::Call { id, .. } => Some(*id),
            _ => None,
        }).unwrap();
        out = guest.turn(vec![Ok(Inbound::Done { id: call, body: raw(&value).unwrap() })]);
    }
    assert!(matches!(out.last(), Some(Outbound::Done { id: 42, body }) if body.get() == "4"));
}

#[test]
fn strict_memory_refuses_oversize_content_without_losing_the_previous_value() {
    let mut fake = Fake::<Secretive>::new().strict().start();
    say(&mut fake, "kept");
    say(&mut fake, &"a".repeat(1 << 20));
    assert_eq!(fake.in_memory(), Some(&json!("kept")));
    assert!(fake.plugin().told.is_empty());
}
