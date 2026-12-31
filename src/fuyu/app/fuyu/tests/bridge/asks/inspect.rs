use std::sync::{Arc, Mutex, atomic::Ordering};

use app_kernel::{Patience, Why};
use app_shell_core::arbiter::{attention::Cause, banner::{Banner, Button}, lane::Lane};
use app_shell_ui::{Deed, Host};
use app_shell_core::arbiter::banner::Closed as Dismissal;
use fuyu_api::{BoxFuture, Caller, Closed, DeliveryState, Failure, Inbound, Outbound, PluginRuntime, Point, Surface, UserAct, raw};
use fuyu_view::{Action, Banner as Card, Level, button};
use gpui::TestAppContext;
use serde_json::{Value, json};

use super::{Rig, point};
use crate::fake;

const PLUGIN: &str = "@a/decision";
const ID: &str = "question";
const YES: &str = "Ctrl+Alt+Y";
const NO: &str = "Ctrl+Alt+N";

fn posting() -> fake::Act {
    fake::plain(&[], |message, out| {
        if let Inbound::Act { surface, act, .. } = message
            && surface.point == Point::IslandPage
        {
            let surface = Surface::new(Point::Banner, act.action.read::<String>().unwrap());
            out.said.push(match &act.value {
                Some(card) => Outbound::Put { surface, content: raw(card).unwrap() },
                None => Outbound::Remove { surface },
            });
        }
        Ok(())
    })
}

fn setup(cx: &mut TestAppContext, runtime: PluginRuntime) -> Rig {
    let rig = Rig::with(cx, posting, &[], |_| {});
    let points = [
        point("island.page/v2", "main", ""),
        point("island.banner/v2", ID, ""),
        point("island.banner/v2", "next", ""),
    ];
    let mut manifest = format!("points = [{}]\n", points.join(", "));
    manifest.push_str(r#"commands = [{ id = "allow", title = { zh = "允许", en = "Allow" } }]"#);
    if runtime == PluginRuntime::Node {
        rig.world.fakes.node.store(true, Ordering::SeqCst);
        manifest.push_str("\nruntime = \"node\"");
    }
    let folder = rig.world.package(PLUGIN, "1.0.0", "drawing", &manifest);
    if runtime == PluginRuntime::Node {
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    rig.runtime.block_on(rig.world.kernel.install(folder, false, Patience::User)).unwrap();
    rig.runtime.block_on(rig.world.up(PLUGIN));
    assert_eq!(rig.world.kernel.plugins()[0].runtime, runtime);
    rig.ready(cx);
    rig
}

fn question(title: &str, on: &str) -> Card {
    Card::new().with_level(Level::Urgent).with_title(title.into()).with_on(Action::of(&on))
        .with_buttons(vec![
            button("Allow").on("allow").seals("this choice").shortcut(YES),
            button("Deny").on("deny").shortcut(NO),
        ])
}

fn post(rig: &Rig, id: &str, card: Option<&Card>) -> Option<u64> {
    let before = rig.world.kernel.banner_revision(PLUGIN, id);
    let act = UserAct::new(Action::of(&id)).with_value(card.map(|card| json!(card)));
    rig.world.kernel.act(PLUGIN, Surface::page("main"), act);
    rig.runtime.block_on(rig.world.until(|world| world.kernel.banner_revision(PLUGIN, id) != before));
    rig.world.kernel.banner_revision(PLUGIN, id)
}

fn current(rig: &Rig, cx: &mut TestAppContext, id: &str) -> Option<Banner> {
    rig.island.update(cx, |island, _, _| island.desk().banners().banner(PLUGIN, id).cloned()).unwrap()
}

fn show(rig: &mut Rig, cx: &mut TestAppContext, card: &Card) -> Banner {
    let revision = post(rig, ID, Some(card)).unwrap();
    rig.see(cx, "the posted card", |frame, world| {
        frame.contains(&card.title) && events(world).contains(&Event::Shown(revision))
    });
    let banner = current(rig, cx, ID).unwrap();
    assert_eq!(banner.revision, revision);
    banner
}

fn inspect(rig: &Rig, cx: &mut TestAppContext, banner: &Banner, action: &str) -> bool {
    cx.update(|cx| rig.bridge.inspect_banner(banner, action, cx))
}

fn open(rig: &Rig, cx: &mut TestAppContext) {
    rig.island.update(cx, |island, window, cx| island.open_banner(PLUGIN, ID, window, cx)).unwrap();
}

fn key(rig: &Rig, cx: &mut TestAppContext, key: &str) -> bool {
    rig.island.update(cx, |island, window, cx| island.press_card_key(key, window, cx)).unwrap()
}

#[derive(Debug, PartialEq)]
enum Event {
    Shown(u64),
    Act(Action, Option<Value>),
    Closed(Closed),
}

fn events(world: &fake::World) -> Vec<Event> {
    let target = Surface::new(Point::Banner, ID);
    fake::lock(&world.fakes.heard).iter().filter(|(plugin, _)| &**plugin == PLUGIN)
        .filter_map(|(_, text)| match serde_json::from_str::<Inbound>(text).unwrap() {
            Inbound::Delivery { surface, revision, state } if surface == target => {
                assert_eq!(state, DeliveryState::Shown);
                Some(Event::Shown(revision))
            }
            Inbound::Act { surface, act, .. } if surface == target => {
                assert!(act.list.is_none() && act.row.is_none());
                Some(Event::Act(act.action, act.value))
            }
            Inbound::Closed { surface, why } if surface == target => Some(Event::Closed(why)),
            Inbound::Command { .. } => panic!("a banner action must not invoke a command"),
            _ => None,
        }).collect()
}

fn viewed(banner: &Banner, action: &str) -> Event {
    Event::Act(Action::of(&action), Some(json!({ "intent": "inspect", "revision": banner.revision.to_string() })))
}

fn expect(rig: &mut Rig, cx: &mut TestAppContext, expected: &[Event]) {
    rig.see(cx, "the plugin event sequence", |_, world| events(world).len() >= expected.len());
    assert_eq!(events(&rig.world), expected);
}

#[gpui::test]
fn two_inspections_leave_one_answer_even_when_body_button_and_command_share_a_name(cx: &mut TestAppContext) {
    for (runtime, answer) in [(PluginRuntime::Rust, "allow"), (PluginRuntime::Node, "deny")] {
        let mut rig = setup(cx, runtime);
        let card = question("Review", "allow").with_body("Read the details of this request before choosing whether to allow or deny it.".into());
        let banner = show(&mut rig, cx, &card);
        rig.press(cx, &format!("{} {}", banner.title, banner.body));
        open(&rig, cx);
        expect(&mut rig, cx, &[
            Event::Shown(banner.revision), viewed(&banner, "allow"), viewed(&banner, "allow"),
        ]);
        assert_eq!(current(&rig, cx, ID), Some(banner.clone()));
        rig.press(cx, if answer == "allow" { "Allow" } else { "Deny" });
        assert!(!key(&rig, cx, YES));
        assert!(!inspect(&rig, cx, &banner, &card.on.0));
        expect(&mut rig, cx, &[
            Event::Shown(banner.revision), viewed(&banner, "allow"), viewed(&banner, "allow"),
            Event::Act(Action::of(&answer), None), Event::Closed(Closed::Acted),
        ]);
        assert_eq!(rig.world.kernel.banner_revision(PLUGIN, ID), None);
        rig.close(cx);
    }
}

#[gpui::test]
fn a_replacement_rejects_the_old_body_before_and_after_paint_and_resets_confirmation(cx: &mut TestAppContext) {
    let mut rig = setup(cx, PluginRuntime::Rust);
    let mut first = question("Request A", "details");
    first.buttons[1].confirm = "Really?".into();
    let a = show(&mut rig, cx, &first);
    rig.press(cx, "Deny");
    assert!(rig.frame(cx).contains("Really?"));
    let second = first.clone().with_title("Request B".into());
    let revision = post(&rig, ID, Some(&second)).unwrap();
    assert_ne!(revision, a.revision);
    assert_eq!(current(&rig, cx, ID).as_ref(), Some(&a));
    assert!(!inspect(&rig, cx, &a, &first.on.0));
    assert!(!inspect(&rig, cx, &Banner { revision, ..a.clone() }, &second.on.0));
    rig.see(cx, "replacement without the old confirmation", |frame, _| {
        frame.contains("Request B") && frame.contains("Deny") && !frame.contains("Really?")
    });
    let b = current(&rig, cx, ID).unwrap();
    assert_eq!(b.revision, revision);
    assert!(!inspect(&rig, cx, &a, &second.on.0));
    rig.press(cx, "Deny");
    open(&rig, cx);
    assert!(rig.frame(cx).contains("Really?"));
    rig.press(cx, "Really?");
    expect(&mut rig, cx, &[
        Event::Shown(a.revision), Event::Shown(b.revision), viewed(&b, "details"),
        Event::Act(Action::of(&"deny"), None), Event::Closed(Closed::Acted),
    ]);
    rig.close(cx);
}

#[gpui::test]
fn withdrawal_reposting_and_hiding_retire_each_inspection(cx: &mut TestAppContext) {
    let mut rig = setup(cx, PluginRuntime::Rust);
    let card = question("Request", "details");
    let a = show(&mut rig, cx, &card);
    assert!(inspect(&rig, cx, &a, &card.on.0));
    assert_eq!(post(&rig, ID, None), None);
    assert!(!inspect(&rig, cx, &a, &card.on.0));
    expect(&mut rig, cx, &[
        Event::Shown(a.revision), viewed(&a, "details"), Event::Closed(Closed::Withdrawn),
    ]);
    rig.frame(cx);
    assert!(current(&rig, cx, ID).is_none());
    let b = show(&mut rig, cx, &card);
    assert_ne!(a.revision, b.revision);
    assert!(!inspect(&rig, cx, &a, &card.on.0));
    assert!(inspect(&rig, cx, &b, &card.on.0));
    rig.island.update(cx, |island, window, cx| island.show(false, window, cx)).unwrap();
    assert!(!inspect(&rig, cx, &b, &card.on.0));
    assert!(current(&rig, cx, ID).is_none());
    expect(&mut rig, cx, &[
        Event::Shown(a.revision), viewed(&a, "details"), Event::Closed(Closed::Withdrawn),
        Event::Shown(b.revision), viewed(&b, "details"), Event::Closed(Closed::HandedBack),
    ]);
    rig.close(cx);
}

#[gpui::test]
fn only_the_current_body_is_accepted_and_stopping_does_not_need_a_repaint(cx: &mut TestAppContext) {
    let mut rig = setup(cx, PluginRuntime::Node);
    let card = question("Current", "details");
    let banner = show(&mut rig, cx, &card);
    let allow = Action::of(&"allow");
    for action in ["", &banner.buttons[0].action, &banner.buttons[1].action, &allow.0] {
        assert!(!inspect(&rig, cx, &banner, action));
    }
    let offer = Banner {
        plugin: "fuyu".into(), id: "install @a/decision".into(),
        lane: Lane::NeedsYou, cause: Cause::NeedsAnswer,
        buttons: ["yes:aa-1", "no:aa-1"].map(|action| Button { action: action.into(), ..Button::default() }).into(),
        ..Banner::default()
    };
    assert!(!inspect(&rig, cx, &offer, &offer.buttons[1].action));
    for invalid in [
        Banner { plugin: "@a/other".into(), ..banner.clone() },
        Banner { id: "other".into(), ..banner.clone() },
        Banner { revision: 0, ..banner.clone() },
        Banner { sealed: false, ..banner.clone() },
        Banner { revision: banner.revision, ..offer },
    ] {
        assert!(!inspect(&rig, cx, &invalid, &card.on.0));
    }
    let revision = post(&rig, "next", Some(&question("Queued", "details"))).unwrap();
    rig.see(cx, "queued request", |_, world| world.heard(PLUGIN, r#""queued""#) == 1);
    let next = current(&rig, cx, "next").unwrap();
    assert_eq!(next.revision, revision);
    assert!(!inspect(&rig, cx, &next, &card.on.0));
    rig.island.update(cx, |island, window, cx| {
        island.toast_pressed(PLUGIN, ID, None, window, cx);
        island.toast_pressed(PLUGIN, ID, Some(&banner.buttons[0].action), window, cx);
    }).unwrap();
    assert!(inspect(&rig, cx, &banner, &card.on.0));
    expect(&mut rig, cx, &[Event::Shown(banner.revision), viewed(&banner, "details")]);
    rig.runtime.block_on(rig.world.kernel.turn_off(PLUGIN, Why::User)).unwrap();
    assert!(!inspect(&rig, cx, &banner, &card.on.0));
    rig.frame(cx);
    assert!(current(&rig, cx, ID).is_none() && current(&rig, cx, "next").is_none());
    assert_eq!(events(&rig.world), [Event::Shown(banner.revision), viewed(&banner, "details")]);
    rig.close(cx);
}

#[gpui::test]
fn a_button_spends_the_answer_before_close_and_stops_further_inspections(cx: &mut TestAppContext) {
    let mut rig = setup(cx, PluginRuntime::Rust);
    let card = question("Request", "details");
    let banner = show(&mut rig, cx, &card);
    let press = || Deed::BannerPressed {
        plugin: PLUGIN.into(), id: ID.into(), action: banner.buttons[1].action.clone(),
    };
    assert!(inspect(&rig, cx, &banner, &card.on.0));
    cx.update(|cx| rig.bridge.told(press(), cx));
    assert_eq!(rig.bridge.banner_revision(PLUGIN, ID), Some(banner.revision));
    assert!(!inspect(&rig, cx, &banner, &card.on.0));
    cx.update(|cx| rig.bridge.told(press(), cx));
    rig.press(cx, "Deny");
    cx.update(|cx| rig.bridge.told(Deed::BannerClosed { plugin: PLUGIN.into(), id: ID.into(), why: Dismissal::Acted }, cx));
    expect(&mut rig, cx, &[
        Event::Shown(banner.revision), viewed(&banner, "details"),
        Event::Act(Action::of(&"deny"), None), Event::Closed(Closed::Acted),
    ]);
    rig.close(cx);
}

#[gpui::test]
fn opening_details_does_not_mark_the_card_as_read_or_skip_the_button_delay(cx: &mut TestAppContext) {
    let mut rig = setup(cx, PluginRuntime::Rust);
    let lines = (0..60).map(|n| fuyu_view::text(format!("Line {n}")));
    let content = fuyu_view::column(lines);
    let mut card = question("Long request", "details").with_content(Some(Box::new(content.into())));
    card.buttons[0].after_reading = true;
    let banner = show(&mut rig, cx, &card);
    rig.see(cx, "more text to read", |frame, _| frame.contains("往下还有"));
    let delay = u64::from(banner.buttons[0].delay_ms);
    rig.window.executor().advance_clock(std::time::Duration::from_millis(delay));
    rig.frame(cx);
    open(&rig, cx);
    assert!(key(&rig, cx, YES));
    assert!(current(&rig, cx, ID).is_some());
    for _ in 0..30 {
        if !rig.island.update(cx, |island, _, cx| island.page_card(cx)).unwrap() {
            break;
        }
        rig.frame(cx);
    }
    assert!(!rig.frame(cx).contains("往下还有"));
    open(&rig, cx);
    assert!(key(&rig, cx, YES));
    assert!(current(&rig, cx, ID).is_some());
    rig.press(cx, "Allow");
    expect(&mut rig, cx, &[
        Event::Shown(banner.revision), viewed(&banner, "details"), viewed(&banner, "details"),
        Event::Act(Action::of(&"allow"), None), Event::Closed(Closed::Acted),
    ]);
    rig.close(cx);
}

#[gpui::test]
fn travelling_body_does_not_make_a_confirmation_button_available_on_the_toast(cx: &mut TestAppContext) {
    let mut rig = setup(cx, PluginRuntime::Node);
    let card = question("Travelling", "details").with_buttons(vec![
        button("Allow").on("allow").confirm("Really?"),
        button("Deny").on("deny"),
    ]);
    let banner = show(&mut rig, cx, &card);
    rig.island.update(cx, |island, window, cx| {
        island.show(false, window, cx);
        island.toast_pressed(PLUGIN, ID, Some(&banner.buttons[0].action), window, cx);
        island.toast_pressed(PLUGIN, ID, None, window, cx);
        for _ in 0..2 {
            island.toast_pressed(PLUGIN, ID, Some(&banner.buttons[1].action), window, cx);
        }
        island.toast_pressed(PLUGIN, ID, None, window, cx);
    }).unwrap();
    expect(&mut rig, cx, &[
        Event::Shown(banner.revision), viewed(&banner, "details"),
        Event::Act(Action::of(&"deny"), None), Event::Closed(Closed::Acted),
    ]);
    rig.close(cx);
}

#[gpui::test]
fn ordinary_body_actions_close_once_and_a_question_without_on_opens_its_page(cx: &mut TestAppContext) {
    let mut rig = setup(cx, PluginRuntime::Rust);
    let card = question("Ordinary", "details").with_buttons(Vec::new());
    let plain = show(&mut rig, cx, &card);
    assert!(!inspect(&rig, cx, &plain, &card.on.0));
    rig.press(cx, "Ordinary");
    open(&rig, cx);
    expect(&mut rig, cx, &[
        Event::Shown(plain.revision), Event::Act(card.on.clone(), None), Event::Closed(Closed::Acted),
    ]);
    let next = question("No action", "details").with_on(Action::default());
    let asked = show(&mut rig, cx, &next);
    assert!(!inspect(&rig, cx, &asked, &card.on.0));
    open(&rig, cx);
    rig.see(cx, "the owner's page", |frame, world| frame.contains("Deny") && world.heard(PLUGIN, r#""visible":true"#) > 0);
    let active = rig.island.update(cx, |island, _, _| island.active_page().cloned()).unwrap();
    assert_eq!(active.as_deref(), Some("@a/decision#main"));
    assert!(key(&rig, cx, NO));
    expect(&mut rig, cx, &[
        Event::Shown(plain.revision), Event::Act(card.on, None), Event::Closed(Closed::Acted),
        Event::Shown(asked.revision), Event::Act(Action::of(&"deny"), None), Event::Closed(Closed::Acted),
    ]);
    rig.close(cx);
}

fuyu_api::service! {
    trait Check as CheckV1 = "check/v1" {
        async fn pressed(()) -> ();
    }
}

#[derive(Default)]
struct Presses(Mutex<Vec<Option<bool>>>);

impl Check for Presses {
    fn pressed(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<(), Failure>> {
        fake::lock(&self.0).push(caller.click.map(|click| click.take("this choice")));
        Box::pin(async { Ok(()) })
    }
}

fn checking() -> fake::Act {
    let mut post = posting();
    Box::new(move |message, out| {
        if let Inbound::Act { surface, seq, .. } = message
            && surface.point == Point::Banner
        {
            out.call("check/v1", "pressed", Value::Null, Some(*seq));
        }
        post(message, out)
    })
}

#[gpui::test]
fn only_the_final_allow_button_supplies_its_seal_to_a_service(cx: &mut TestAppContext) {
    let points = [point("island.page/v2", "main", ""), point("island.banner/v2", ID, "")];
    let mut rig = Rig::with(cx, checking, &[(PLUGIN, &points)], |_| {});
    let presses = Arc::new(Presses::default());
    rig.world.kernel.system("check", |_| {}, |ctx| {
        ctx.provide::<CheckV1>(presses.clone());
        Ok(())
    }).unwrap();
    rig.ready(cx);
    let card = question("Review", "allow");
    let banner = show(&mut rig, cx, &card);
    assert!(inspect(&rig, cx, &banner, &card.on.0));
    rig.see(cx, "inspection without a seal", |_, _| !fake::lock(&presses.0).is_empty());
    assert_eq!(*fake::lock(&presses.0), [None]);
    rig.press(cx, "Allow");
    rig.see(cx, "the sealed answer", |_, _| fake::lock(&presses.0).len() >= 2);
    assert_eq!(*fake::lock(&presses.0), [None, Some(true)]);
    rig.close(cx);
}
