mod plain;
mod receipt;

use std::{cell::OnceCell, rc::Rc, sync::atomic::Ordering};

use app_kernel::{AnswerOutcome, Limits, Patience, Status, Why};
use app_shell_ui::{Deed, Host};
use fuyu_api::{Inbound, Outbound, PluginRuntime::{self, Node, Rust}, Surface, raw};
use fuyu_view::{Button, IconSource, button};
use gpui::TestAppContext;
use serde_json::{Value, json};
use tokio::{runtime::{Builder, Runtime}, sync::{Notify, oneshot}};

use super::{Action, Assets, At, Bridge, Hover, HoverEntry, Point, convert};
use crate::{offer::fake, plugins::{failed::Fallback, placed::decode}};

const ONE: &str = "@one/save";
const TWO: &str = "@two/save";
const MANIFEST: &str = r#"
points = [
    { kind = "island.hover/v2", id = "save", title = { zh = "保存", en = "Save" } },
    { kind = "island.page/v2", id = "main", title = { zh = "主页", en = "Home" } }
]
commands = [{ id = "save", title = { zh = "保存", en = "Save" } }]"#;
const RAW: &str = r#"{ "command": "save", "file": "a#b\nc" }"#;
const NONE: Assets<'static> = Assets { svg: &|_| None, picture: &|_| None };

#[test]
fn short_labels_keep_distinct_endings_for_speech_in_both_languages() {
    for prefix in [
        "将当前选中的所有记录连同附加说明和图片一起导出到".repeat(3),
        "Save the selected items together with their notes and attachments to ".to_owned(),
    ] {
        let left = format!("{prefix}A");
        let right = format!("{prefix}B");
        let buttons = vec![
            button(format!("  {left}\t")).with_name("\n \t".into()).on(1),
            button(&right).on(2),
        ];
        let card = Hover::new().with_title(prefix).with_buttons(buttons);
        let entry = convert::hover(ONE, "save", &card, None, NONE);
        let [a, b] = entry.buttons.as_slice() else { panic!("two actions expected") };
        assert_eq!(a.label, b.label);
        assert!(a.label.chars().count() <= 24 && a.label.ends_with('…'));
        assert_eq!(a.name.as_ref(), left.as_str());
        assert_eq!(b.name.as_ref(), right.as_str());
        assert!(entry.title.chars().count() <= 64);
        let named = button("Save").with_name(format!("\n{right}  ")).on(2);
        let named = convert::hover(ONE, "save", &card.with_buttons(vec![named]), None, NONE);
        assert_eq!(named.buttons[0].name.as_ref(), right.as_str());
        assert_eq!(named.buttons[0].label.as_ref(), "Save");
    }
}

#[test]
fn an_icon_can_fall_back_to_the_card_but_never_to_a_wire_action() {
    let buttons = vec![
        Button::icon_only("save", " \t Save\r\n  draft ").on("private"),
        Button::icon_only("save", "\0\u{200b}\u{200d}\u{2066} ").on("private"),
    ];
    let card = Hover::new().with_buttons(buttons);
    let made = convert::hover(ONE, "save", &card, None, NONE);
    assert!(made.buttons[0].label.is_empty() && made.buttons[0].icon.is_some());
    assert_eq!(made.buttons[0].name.as_ref(), "Save draft");
    assert!(made.buttons[1].label.is_empty() && made.buttons[1].name.is_empty());
    let long = "保存到共享目录".repeat(14);
    let missing = button("").icon_of(IconSource::Asset("gone.svg".into())).with_name(long.clone());
    let card = Hover::new().with_buttons(vec![missing]);
    let made = convert::hover(ONE, "save", &card, None, NONE);
    assert!(made.buttons[0].icon.is_none());
    assert!(made.buttons[0].label.chars().count() <= 24);
    assert_eq!(made.buttons[0].name.as_ref(), long.as_str());
}

fn surface() -> Surface {
    Surface::new(Point::Hover, "save").with_instance(Some("draft#1".into()))
}

fn sample(title: &str) -> Hover {
    let mut plain = button("Save");
    plain.on = Action::new(RAW.into());
    let sealed = plain.clone().seals("record\n7").confirm("Sure?").shortcut("Ctrl+S");
    Hover::new().with_title(title.into()).with_on(Action::of(&"retry-view")).with_buttons(vec![plain, sealed])
}

fn script() -> fake::Act {
    fake::plain(&[], |message, out| {
        match message {
            Inbound::Start(start) => out.said.push(Outbound::Put {
                surface: surface(), content: raw(&sample(&start.locale)).unwrap(),
            }),
            Inbound::Command { id, input, .. } => {
                if let Some(value) = input {
                    out.said.push(if matches!(value, Value::Bool(false)) {
                        Outbound::Remove { surface: surface() }
                    } else {
                        Outbound::Put { surface: surface(), content: raw(value).unwrap() }
                    });
                }
                out.done(*id, Value::Null);
            }
            _ => {}
        }
        Ok(())
    })
}

struct Rig {
    bridge: Rc<Bridge>,
    world: fake::World,
    runtime: Runtime,
    app: OnceCell<gpui::AsyncApp>,
}

impl Rig {
    fn new() -> Self {
        Self::with(Rust, fake::quick(), script)
    }

    fn with(kind: PluginRuntime, limits: Limits, make: impl Fn() -> fake::Act + Send + Sync + 'static) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async {
            let world = fake::World::with(limits);
            world.fakes.script("cards", make);
            install(&world, ONE, "cards", kind).await;
            world
        });
        let (bridge, _) = Bridge::new(true);
        bridge.kernel.replace(Some(world.kernel.clone()));
        Self { bridge, world, runtime, app: OnceCell::new() }
    }

    fn change(&self, input: Value) {
        self.runtime.block_on(self.world.kernel.command(ONE, "save", Some(input))).unwrap();
    }

    fn draw(&self, cx: &mut TestAppContext) -> Vec<HoverEntry> {
        self.app.get_or_init(|| cx.to_async());
        let kernel = &self.world.kernel;
        let items = kernel.placed(Point::Hover).into_iter().map(|placed| {
            let view = decode::<Hover>(placed.content.get().as_bytes()).unwrap();
            (placed, view)
        }).collect();
        let cards = cx.update(|cx| self.bridge.hover_entries(kernel, items, cx));
        let keys = cards.iter().map(|card| card.key.clone()).collect();
        self.tell(cx, Deed::HoverSeen { keys });
        cx.run_until_parked();
        self.bridge.hovered.borrow().entries.clone()
    }

    fn current(&self) -> HoverEntry {
        self.bridge.hovered.borrow().entries[0].clone()
    }

    fn tell(&self, cx: &mut TestAppContext, deed: Deed) {
        cx.update(|cx| self.bridge.told(deed, cx));
    }

    fn heard(&self, plugin: &str) -> Vec<Inbound> {
        self.runtime.block_on(self.world.kernel.command(plugin, "save", None)).unwrap();
        fake::lock(&self.world.fakes.heard).iter()
            .filter(|(owner, _)| owner.as_ref() == plugin)
            .map(|(_, text)| serde_json::from_str(text).unwrap())
            .collect()
    }

    fn acts(&self, plugin: &str) -> Vec<Action> {
        self.heard(plugin).into_iter().filter_map(|message| {
            let Inbound::Act { surface: target, act, seq } = message else { return None };
            assert_eq!(target, surface());
            assert_ne!(seq, 0);
            Some(act.action)
        }).collect()
    }

    fn finish(self) {
        self.runtime.block_on(self.world.kernel.close());
    }
}

async fn install(world: &fake::World, plugin: &str, code: &str, kind: PluginRuntime) {
    if kind == Node {
        world.fakes.node.store(true, Ordering::SeqCst);
        let folder = world.package(plugin, "1.0.0", code, &format!("runtime = \"node\"\n{MANIFEST}"));
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        world.kernel.install(folder, false, Patience::User).await.unwrap();
    } else {
        world.install(plugin, code, MANIFEST).await;
    }
    world.up(plugin).await;
}

fn press(entry: &HoverEntry, button: usize) -> Deed {
    Deed::HoverPressed { key: entry.key.clone(), action: Some(entry.buttons[button].action.clone()) }
}

fn legacy(entry: &HoverEntry) -> Deed {
    Deed::HoverPressed { key: entry.key.clone(), action: None }
}

#[gpui::test]
fn a_full_queue_releases_only_the_original_button_for_a_fresh_confirmation(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        full_queue(kind, cx);
    }
}

fn full_queue(kind: PluginRuntime, cx: &mut TestAppContext) {
    let drained = std::sync::Arc::new(Notify::new());
    let signal = drained.clone();
    let rig = Rig::with(kind, Limits { queued: 4, ..fake::quick() }, move || {
        let signal = signal.clone();
        let mut play = script();
        Box::new(move |input, out| {
            if matches!(input, Inbound::Drive { final_value: true, .. }) {
                signal.notify_one();
            }
            play(input, out)
        })
    });
    let card = rig.draw(cx).remove(0);
    assert!(rig.acts(ONE).is_empty());
    for step in 0..5 {
        rig.world.kernel.drive(ONE, "step".into(), f64::from(step), step == 4);
    }
    rig.tell(cx, press(&card, 1));
    rig.tell(cx, press(&card, 1));
    cx.run_until_parked();
    assert!(rig.current().buttons[1].busy);
    rig.runtime.block_on(async {
        tokio::time::timeout(std::time::Duration::from_secs(5), drained.notified()).await.unwrap();
    });
    cx.run_until_parked();
    let retry = rig.current();
    assert!(retry.buttons[1].name.contains("没排上"));
    assert!(!retry.buttons[1].busy && !retry.buttons[1].disabled);
    assert_ne!(press(&retry, 1), press(&card, 1));
    assert_eq!(retry.buttons[0], card.buttons[0]);
    assert!(rig.acts(ONE).is_empty());
    assert_eq!(rig.draw(cx).as_slice(), std::slice::from_ref(&retry));
    rig.tell(cx, press(&card, 1));
    assert!(rig.acts(ONE).is_empty());
    rig.tell(cx, press(&retry, 1));
    rig.tell(cx, press(&card, 1));
    rig.tell(cx, press(&retry, 1));
    assert_eq!(rig.acts(ONE), [Action::new(RAW.into())]);
    cx.run_until_parked();
    assert!(rig.current().buttons[1].name.contains("已排队"));
    rig.tell(cx, press(&retry, 1));
    assert_eq!(rig.acts(ONE), [Action::new(RAW.into())]);
    rig.finish();
}

fn pending(rig: &Rig, card: &HoverEntry, index: usize) -> oneshot::Sender<AnswerOutcome> {
    let (reply, receipt) = oneshot::channel();
    rig.app.get().unwrap().update(|cx| {
        rig.bridge.press_hover_with(&card.key, Some(card.buttons[index].action.clone()), cx, |_, _, _, at| {
            assert_eq!(at, index);
            receipt
        });
    });
    assert!(!reply.is_closed());
    reply
}

#[gpui::test]
fn a_late_refusal_cannot_unlock_a_neighbour_or_an_identical_repost(cx: &mut TestAppContext) {
    let rig = Rig::new();
    let a = button("甲").on(false).seals("相同").confirm("确认？");
    let b = button("乙").on(false).seals("相同").confirm("确认？");
    let view = Hover::new().with_buttons(vec![a.clone(), b.clone()]);
    rig.change(json!(view));
    let old = rig.draw(cx).remove(0);
    let late = pending(&rig, &old, 0);
    rig.tell(cx, press(&old, 1));
    assert_eq!(rig.acts(ONE), [Action::of(&false)]);
    rig.change(Value::Bool(false));
    rig.change(json!(view));
    let new = rig.draw(cx).remove(0);
    assert_ne!(old.revision, new.revision);
    let neighbour = pending(&rig, &new, 1);
    rig.tell(cx, press(&new, 0));
    assert_eq!(rig.acts(ONE), vec![Action::of(&false); 2]);
    assert!(late.send(AnswerOutcome::NotQueued).is_err());
    for entry in [&old, &new] {
        rig.tell(cx, press(entry, 0));
        rig.tell(cx, press(entry, 1));
    }
    assert_eq!(rig.acts(ONE), vec![Action::of(&false); 2]);
    rig.change(json!(view.with_buttons(vec![b, a])));
    let reordered = rig.draw(cx).remove(0);
    rig.tell(cx, press(&reordered, 0));
    assert!(neighbour.send(AnswerOutcome::NotQueued).is_err());
    rig.tell(cx, press(&new, 1));
    rig.tell(cx, press(&reordered, 0));
    assert_eq!(rig.acts(ONE), vec![Action::of(&false); 3]);
    rig.finish();
}

#[gpui::test]
fn a_refusal_does_not_rebind_a_button_to_a_same_version_reinstall(cx: &mut TestAppContext) {
    let rig = Rig::new();
    let old = rig.draw(cx).remove(0);
    let refusal = pending(&rig, &old, 1);
    rig.world.fakes.script("replacement", script);
    rig.runtime.block_on(rig.world.install(ONE, "replacement", MANIFEST));
    rig.runtime.block_on(rig.world.up(ONE));
    refusal.send(AnswerOutcome::NotQueued).unwrap();
    rig.tell(cx, press(&old, 1));
    let new = rig.draw(cx).remove(0);
    assert_eq!(old.revision, new.revision);
    assert_ne!(press(&old, 1), press(&new, 1));
    rig.tell(cx, press(&old, 1));
    assert!(rig.acts(ONE).is_empty());
    rig.tell(cx, press(&new, 1));
    rig.tell(cx, press(&new, 1));
    assert_eq!(rig.acts(ONE), [Action::new(RAW.into())]);
    rig.finish();
}

#[gpui::test]
fn a_missing_kernel_cannot_spend_a_sealed_action(cx: &mut TestAppContext) {
    let rig = Rig::new();
    let card = rig.draw(cx).remove(0);
    let kernel = rig.bridge.kernel.take();
    rig.tell(cx, press(&card, 1));
    rig.bridge.kernel.replace(kernel);
    rig.tell(cx, press(&card, 1));
    rig.tell(cx, press(&card, 1));
    assert_eq!(rig.acts(ONE), [Action::new(RAW.into())]);
    rig.finish();
}

#[gpui::test]
fn rust_and_node_keep_their_own_targets_even_with_the_same_action_and_id(cx: &mut TestAppContext) {
    let rig = Rig::new();
    let first = rig.draw(cx).remove(0);
    rig.runtime.block_on(install(&rig.world, TWO, "cards", Node));
    let both = rig.draw(cx);
    let one = both.iter().find(|entry| entry.plugin.as_ref() == ONE).unwrap();
    let two = both.iter().find(|entry| entry.plugin.as_ref() == TWO).unwrap();
    assert_eq!(one, &first);
    assert_ne!(press(one, 0), press(one, 1));
    assert_eq!(one.buttons[1].delay_ms, 500);
    assert_eq!(one.buttons[1].confirm.as_deref(), Some("Sure?"));
    assert_eq!(one.buttons[1].shortcut.as_ref(), "Ctrl+S");
    for wrong in [one.buttons[0].action.clone(), RAW.to_owned(), "sealed record\n7".into()] {
        rig.tell(cx, Deed::HoverPressed { key: two.key.clone(), action: Some(wrong) });
    }
    for _ in 0..2 {
        rig.tell(cx, press(one, 0));
        rig.tell(cx, press(one, 1));
    }
    let mut redrawn = rig.draw(cx);
    let bound = redrawn.iter_mut().find(|entry| entry.plugin.as_ref() == ONE).unwrap();
    assert!(bound.buttons[1].busy && bound.buttons[1].disabled);
    assert_eq!(press(bound, 1), press(one, 1));
    bound.buttons[1] = one.buttons[1].clone();
    assert_eq!(redrawn, both);
    rig.tell(cx, press(one, 1));
    assert_eq!(rig.acts(ONE), vec![Action::new(RAW.into()); 3]);
    assert!(rig.acts(TWO).is_empty());
    rig.tell(cx, press(two, 0));
    rig.tell(cx, legacy(two));
    rig.tell(cx, Deed::HoverSeen { keys: Vec::new() });
    rig.tell(cx, press(two, 0));
    assert_eq!(rig.acts(TWO), [Action::new(RAW.into()), Action::of(&"retry-view")]);
    let visibility: Vec<_> = rig.heard(TWO).into_iter().filter_map(|msg| match msg {
        Inbound::Visible { surface, visible } => Some((surface, visible)),
        _ => None,
    }).collect();
    assert_eq!(visibility, [(surface(), true), (surface(), false)]);
    rig.finish();
}

#[gpui::test]
fn changing_the_language_rejects_late_clicks_before_and_after_redraw(cx: &mut TestAppContext) {
    let rig = Rig::new();
    let old = rig.draw(cx).remove(0);
    rig.bridge.speak(false);
    rig.world.kernel.set_locale("en-US");
    rig.runtime.block_on(rig.world.until(|world| {
        world.kernel.status(ONE) == Some(Status::Running)
            && world.kernel.placed(Point::Hover).iter().any(|card| card.revision != old.revision)
    }));
    let stale = || [legacy(&old), old.body_press().unwrap(), press(&old, 0), press(&old, 1)];
    for deed in stale() {
        rig.tell(cx, deed);
    }
    let new = rig.draw(cx).remove(0);
    assert_eq!(new.key, old.key);
    assert_eq!(new.title.as_ref(), "en-US");
    assert_ne!(new.revision, old.revision);
    for deed in stale() {
        rig.tell(cx, deed);
    }
    assert!(rig.acts(ONE).is_empty());
    rig.tell(cx, press(&new, 0));
    rig.tell(cx, new.body_press().unwrap());
    assert_eq!(rig.acts(ONE), [Action::new(RAW.into()), Action::of(&"retry-view")]);
    rig.tell(cx, Deed::HoverSeen { keys: Vec::new() });
    rig.tell(cx, Deed::HoverSeen { keys: vec![new.key.clone()] });
    rig.tell(cx, old.body_press().unwrap());
    rig.tell(cx, legacy(&new));
    assert_eq!(rig.acts(ONE), [Action::new(RAW.into()), Action::of(&"retry-view"), Action::of(&"retry-view")]);
    rig.finish();
}

#[gpui::test]
fn a_duplicate_action_does_not_borrow_an_enabled_neighbours_button(cx: &mut TestAppContext) {
    let rig = Rig::new();
    let send = button("Save").on("save");
    let blocked = send.clone().disabled(true);
    let card = Hover::new().with_title("Save".into());
    rig.change(json!(card.clone().with_buttons(vec![blocked.clone(), send.clone()])));
    let old = rig.draw(cx).remove(0);
    assert_ne!(press(&old, 0), press(&old, 1));
    rig.tell(cx, press(&old, 0));
    rig.change(json!(card.with_buttons(vec![send, blocked])));
    let new = rig.draw(cx).remove(0);
    rig.tell(cx, press(&old, 1));
    rig.tell(cx, press(&new, 1));
    assert!(rig.acts(ONE).is_empty());
    rig.tell(cx, press(&new, 0));
    assert_eq!(rig.acts(ONE), [Action::of(&"save")]);
    rig.finish();
}

#[gpui::test]
fn disabled_busy_removed_and_withdrawn_targets_cannot_fall_through_to_a_page(cx: &mut TestAppContext) {
    let rig = Rig::new();
    let old = rig.draw(cx).remove(0);
    let unavailable = vec![button("A").on("save").disabled(true), button("B").on("save").busy(true)];
    rig.change(json!(Hover::new().with_buttons(unavailable)));
    let page = rig.draw(cx).remove(0);
    assert_eq!(page.page.as_deref(), Some("@one/save#main"));
    assert!(page.body_press().is_none());
    for card in [&old, &page] {
        for deed in [press(card, 0), press(card, 1), legacy(card)] {
            rig.tell(cx, deed);
        }
    }
    rig.change(json!(Hover::new().with_on(Action::of(&"save"))));
    let body = rig.draw(cx).remove(0);
    rig.tell(cx, press(&old, 0));
    rig.tell(cx, legacy(&old));
    rig.change(Value::Bool(false));
    rig.tell(cx, body.body_press().unwrap());
    assert!(rig.draw(cx).is_empty());
    assert!(rig.acts(ONE).is_empty());
    rig.finish();
}

#[gpui::test]
fn even_an_identical_placement_cannot_be_replayed_across_a_package_swap_or_pause(cx: &mut TestAppContext) {
    let rig = Rig::new();
    let old = rig.draw(cx).remove(0);
    let next = rig.world.package(ONE, "2.0.0", "cards", MANIFEST);
    let kernel = &rig.world.kernel;
    rig.runtime.block_on(kernel.install(next, false, Patience::User)).unwrap();
    rig.runtime.block_on(rig.world.up(ONE));
    rig.tell(cx, press(&old, 0));
    let new = rig.draw(cx).remove(0);
    assert_eq!(old.revision, new.revision);
    rig.tell(cx, press(&old, 0));
    rig.tell(cx, old.body_press().unwrap());
    assert!(rig.acts(ONE).is_empty());
    rig.tell(cx, press(&new, 0));
    assert_eq!(rig.acts(ONE), [Action::new(RAW.into())]);
    rig.runtime.block_on(kernel.turn_off(ONE, Why::Paused)).unwrap();
    rig.tell(cx, press(&new, 0));
    rig.bridge.hovers_gone(ONE);
    rig.runtime.block_on(kernel.turn_on(ONE)).unwrap();
    rig.runtime.block_on(rig.world.up(ONE));
    let reopened = rig.draw(cx).remove(0);
    rig.tell(cx, press(&new, 0));
    rig.tell(cx, press(&reopened, 0));
    assert_eq!(rig.acts(ONE), vec![Action::new(RAW.into()); 2]);
    rig.finish();
}

#[gpui::test]
fn only_a_failed_card_can_use_the_host_retry(cx: &mut TestAppContext) {
    let rig = Rig::new();
    let old = rig.draw(cx).remove(0);
    rig.change(json!({ "title": 7 }));
    let placed = rig.world.kernel.placed(Point::Hover).remove(0);
    assert!(decode::<Hover>(placed.content.get().as_bytes()).is_err());
    let at = At { plugin: placed.plugin.clone(), surface: placed.surface.clone() };
    rig.bridge.failed.borrow_mut().insert(at.clone());
    let failed = cx.update(|cx| {
        rig.bridge.hover_entries(&rig.world.kernel, vec![(placed, Hover::missing(true))], cx).remove(0)
    });
    rig.tell(cx, press(&old, 0));
    rig.tell(cx, failed.body_press().unwrap());
    rig.bridge.failed.borrow_mut().remove(&at);
    rig.tell(cx, failed.body_press().unwrap());
    assert!(rig.acts(ONE).is_empty());
    rig.change(json!(sample("Save")));
    let current = rig.draw(cx).remove(0);
    rig.tell(cx, failed.body_press().unwrap());
    rig.tell(cx, current.body_press().unwrap());
    assert_eq!(rig.acts(ONE), [Action::of(&"retry-view")]);
    rig.finish();
}
