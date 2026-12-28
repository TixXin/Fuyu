use std::{rc::Rc, sync::{Arc, atomic::Ordering}, time::Duration};

use app_kernel::{Limits, Patience};
use app_shell_core::arbiter::banner::{Banner, Closed};
use app_shell_native::Toast;
use app_shell_ui::{
    AnswerCard, AnswerDisplay, AnswerOutcome::{self, NotQueued, Queued, Stale, Unknown},
    AnswerReceipt, AnswerReply, AnswerRequest, AnswerState, AnswerWait, Deed, Host, Island, Room,
};
use futures::{FutureExt, channel::mpsc::unbounded};
use fuyu_api::{Inbound, Outbound, Point, Surface, raw};
use fuyu_view::{Action, Banner as Card, Level, button, text};
use gpui::{TestAppContext, WindowHandle};
use serde_json::{Value, json};
use tokio::runtime::{Builder, Runtime};

use super::{At, Bridge};
use crate::{
    card_keys::CardKeys, offer::fake, ring::{Desktop, FUYU}, tastes::Tastes,
    toasts::{Post, Slips}, words::Lang,
};

const PLUGIN: &str = "@one/review";
const ID: &str = "ask";
const PICK: usize = 3;
const ACTION: &str = " \n true\t";
const MANIFEST: &str = r#"
    points = [{ kind = "island.banner/v2", id = "ask", title = { zh = "审批", en = "Review" } }]
    commands = [{ id = "post", title = { zh = "发送", en = "Post" } }]"#;

struct Silent;

impl Post for Silent {
    fn show(&self, _: Toast) { panic!("审批不发系统通知") }
    fn close(&self, _: &str) {}
    fn sweep(&self) {}
    fn finish(&self, _: Duration) {}
}

fn desktop(world: &fake::World, bridge: Rc<Bridge>) -> Rc<Desktop> {
    let home = world.home.path();
    let tastes = Tastes::open(home.join("settings.json"), unbounded().0);
    let slips = Slips::with(Box::new(Silent), Box::new(|_, _| None), Box::new(|| None), Lang::En, home.join("tray.png"));
    Rc::new(Desktop {
        notices: Arc::new(app_shell_settings::Desk::new(tastes.kept())),
        plugins: bridge,
        engine: Default::default(),
        events: unbounded().0,
        card_keys: Arc::new(CardKeys::new(unbounded().0)),
        last_page: tastes.last_page(),
        position: tastes.position(),
        sizes: unbounded().0,
        slips: Arc::new(slips),
        queued: Default::default(),
    })
}

async fn install(world: &fake::World, script: &str, node: bool) {
    world.fakes.script(script, || fake::plain(&[], |message, out| {
        if let Inbound::Command { id, input, .. } = message {
            if let Some(card) = input {
                out.said.push(Outbound::Put {
                    surface: Surface::new(Point::Banner, ID), content: raw(card).unwrap(),
                });
            }
            out.done(*id, Value::Null);
        }
        Ok(())
    }));
    if node {
        world.fakes.node.store(true, Ordering::SeqCst);
        let folder = world.package(PLUGIN, "1.0.0", script, &format!("runtime = \"node\"\n{MANIFEST}"));
        std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        world.kernel.install(folder, false, Patience::User).await.unwrap();
    } else {
        world.install(PLUGIN, script, MANIFEST).await;
    }
    world.up(PLUGIN).await;
}

fn approval() -> Card {
    let mut choice = button("答").seals("样例:甲\r\n乙\n🚀");
    choice.on = Action::new(ACTION.into());
    Card::new().with_title("Review".into()).with_level(Level::Urgent)
        .with_content(Some(Box::new(text("Review").into())))
        .with_buttons(vec![
            choice.clone().disabled(true), choice.clone().busy(true),
            button("答").on(false), choice.clone(), choice.after_reading(),
        ])
}

struct Rig {
    runtime: Runtime,
    world: fake::World,
    bridge: Rc<Bridge>,
    host: Rc<Desktop>,
    island: WindowHandle<Island>,
    at: At,
}

impl Rig {
    fn new(cx: &mut TestAppContext, node: bool) -> Self {
        let runtime = Builder::new_current_thread().enable_all().build().unwrap();
        let world = runtime.block_on(async {
            let world = fake::World::with(Limits { queued: 4, ..fake::quick() });
            install(&world, "first", node).await;
            world
        });
        let (bridge, _) = Bridge::new(true);
        bridge.kernel.replace(Some(world.kernel.clone()));
        let host = desktop(&world, bridge.clone());
        let route = host.clone();
        cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
        let island = cx.add_window(move |_, _| {
            Island::new(route, Default::default(), Default::default(), Room { width: 1000.0, height: 700.0 })
        });
        Self { runtime, world, bridge, host, island, at: At::new(PLUGIN, Point::Banner, ID) }
    }

    fn command(&self, input: Option<Value>) {
        self.runtime.block_on(self.world.kernel.command(PLUGIN, "post", input)).unwrap();
    }

    fn post(&self, cx: &mut TestAppContext, card: Card) -> Banner {
        self.command(Some(json!(card)));
        self.island.update(cx, |island, window, cx| {
            self.bridge.placed(&self.at, island, window, cx);
        }).unwrap();
        cx.run_until_parked();
        self.island.update(cx, |island, _, _| island.desk().banners().shown().cloned().unwrap()).unwrap()
    }

    fn begin(&self, shown: &Banner, index: usize) -> AnswerRequest {
        let card = AnswerCard::new(self.host.as_ref(), shown).unwrap();
        AnswerState::new(card).begin(shown, 7, &AnswerDisplay::new(), index, &shown.buttons[index].action).unwrap()
    }

    fn submit(&self, cx: &mut TestAppContext, request: &AnswerRequest) -> AnswerReply {
        cx.update(|cx| self.host.submit_answer(request, cx))
    }

    fn pending(&self, cx: &mut TestAppContext, request: &AnswerRequest) -> AnswerWait {
        let AnswerReply::Pending(wait) = self.submit(cx, request) else { panic!("应等原票") };
        assert!(wait.request() == request);
        wait
    }

    fn ready(&self, cx: &mut TestAppContext, request: &AnswerRequest, expected: AnswerOutcome) {
        let AnswerReply::Ready(receipt) = self.submit(cx, request) else { panic!("不应另开等待") };
        check(&receipt, request, expected);
    }

    fn status(&self, cx: &mut TestAppContext, request: &AnswerRequest, expected: AnswerOutcome) {
        let receipt = cx.update(|cx| self.host.answer_status(request, cx));
        check(&receipt, request, expected);
    }

    fn close(&self, cx: &mut TestAppContext, request: &AnswerRequest, why: Closed) {
        cx.update(|cx| self.host.request_closed(request.card(), why, cx));
    }

    fn legacy(&self, cx: &mut TestAppContext, shown: &Banner, index: usize) {
        cx.update(|cx| {
            self.host.told(Deed::BannerPressed {
                plugin: PLUGIN.into(), id: ID.into(), action: shown.buttons[index].action.clone(),
            }, cx);
            self.host.told(Deed::BannerClosed { plugin: PLUGIN.into(), id: ID.into(), why: Closed::Acted }, cx);
        });
    }

    fn heard(&self, expected: &[&str], closed: &[fuyu_api::Closed]) {
        self.command(None);
        let mut answers = 0;
        let mut closes = Vec::new();
        for (_, message) in fake::lock(&self.world.fakes.heard).iter() {
            match serde_json::from_str::<Inbound>(message).unwrap() {
                Inbound::Act { surface, act, .. } => {
                    assert!(surface == self.at.surface && expected.get(answers).copied() == Some(act.action.0.as_str()));
                    answers += 1;
                }
                Inbound::Closed { surface, why } if surface == self.at.surface => closes.push(why),
                _ => {}
            }
        }
        assert_eq!(answers, expected.len());
        assert_eq!(closes, closed);
    }
}

fn check(receipt: &AnswerReceipt, request: &AnswerRequest, expected: AnswerOutcome) {
    assert!(receipt.request() == request);
    assert_eq!(receipt.outcome(), expected);
}

#[gpui::test]
fn only_the_drawn_slot_and_exact_packed_action_can_take_a_ticket(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, true);
    let shown = rig.post(cx, approval());
    let mut other = shown.clone();
    other.plugin = FUYU.into();
    assert!(AnswerCard::new(rig.host.as_ref(), &other).is_none());
    other.plugin = "@two/review".into();
    rig.ready(cx, &rig.begin(&other, PICK), Stale);
    other = shown.clone();
    other.id.push_str("#second");
    rig.ready(cx, &rig.begin(&other, PICK), Stale);
    other = shown.clone();
    other.revision += 1;
    rig.ready(cx, &rig.begin(&other, PICK), Stale);
    other = shown.clone();
    other.buttons[0].disabled = false;
    other.buttons[1].busy = false;
    other.buttons[2].action = shown.buttons[PICK].action.clone();
    other.buttons[PICK].action = shown.buttons[PICK].action.replace("\r\n", "\n");
    other.buttons.push(shown.buttons[PICK].clone());
    cx.update(|cx| rig.host.banner_read(PLUGIN, ID, false, cx));
    for index in 0..other.buttons.len() {
        rig.ready(cx, &rig.begin(&other, index), Stale);
    }
    assert!(rig.bridge.accepts_legacy_close(&rig.at, Closed::Dismissed));
    cx.update(|cx| rig.host.banner_seen(None, cx));
    rig.ready(cx, &rig.begin(&shown, PICK), Stale);
    cx.update(|cx| rig.host.banner_seen(Some((PLUGIN, ID)), cx));

    let request = rig.begin(&shown, PICK);
    let second = rig.begin(&shown, PICK);
    assert!(request != second && request.same_operation(&second));
    rig.status(cx, &request, Unknown);
    let wait = rig.pending(cx, &request);
    drop(wait);
    cx.run_until_parked();
    rig.status(cx, &request.clone(), Unknown);
    rig.ready(cx, &request.clone(), Unknown);
    rig.ready(cx, &second, Stale);
    rig.close(cx, &request, Closed::Acted);
    rig.legacy(cx, &shown, PICK);
    assert_eq!(rig.bridge.banner_revision(PLUGIN, ID), Some(shown.revision));
    rig.heard(&[ACTION], &[]);
    rig.status(cx, &request, Queued);
    rig.ready(cx, &request, Queued);
    rig.status(cx, &second, Unknown);
    rig.close(cx, &request, Closed::Acted);
    rig.close(cx, &request, Closed::Dismissed);
    rig.status(cx, &request, Stale);
    assert!(rig.bridge.element(&rig.at).is_none());
    rig.heard(&[ACTION], &[fuyu_api::Closed::Acted]);
    rig.runtime.block_on(rig.world.kernel.close());
}

#[gpui::test]
fn a_full_queue_allows_a_new_press_but_never_resubmits_a_rejected_request(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, false);
    let shown = rig.post(cx, approval());
    let mut state = AnswerState::new(AnswerCard::new(rig.host.as_ref(), &shown).unwrap());
    let display = AnswerDisplay::new();
    let press = |state: &mut AnswerState| state.begin(&shown, 1, &display, PICK, &shown.buttons[PICK].action).unwrap();
    for n in 0..5 {
        rig.world.kernel.drive(PLUGIN, "sample".into(), f64::from(n), n == 4);
    }
    let first = press(&mut state);
    let wait = rig.pending(cx, &first);
    rig.runtime.block_on(rig.world.until(|world| {
        fake::lock(&world.fakes.heard).iter().any(|(_, data)| {
            matches!(serde_json::from_str::<Inbound>(data), Ok(Inbound::Drive { final_value: true, .. }))
        })
    }));
    cx.run_until_parked();
    let refused = wait.wait().now_or_never().unwrap();
    check(&refused, &first, NotQueued);
    assert_eq!(state.record(&refused), Some(NotQueued));
    rig.close(cx, &first, Closed::Acted);
    rig.legacy(cx, &shown, PICK);
    rig.ready(cx, &first, NotQueued);
    rig.heard(&[], &[]);
    assert_eq!(rig.bridge.banner_revision(PLUGIN, ID), Some(shown.revision));

    let retry = press(&mut state);
    assert!(first != retry && first.same_operation(&retry));
    let wait = rig.pending(cx, &retry);
    rig.status(cx, &first, NotQueued);
    rig.status(cx, &retry, Unknown);
    assert_eq!(state.record(&refused), None);
    rig.heard(&[ACTION], &[]);
    cx.run_until_parked();
    let receipt = wait.wait().now_or_never().unwrap();
    check(&receipt, &retry, Queued);
    assert_eq!(state.record(&receipt), Some(Queued));
    assert!(!state.can_submit());
    rig.ready(cx, &first, NotQueued);
    rig.ready(cx, &retry, Queued);
    rig.close(cx, &retry, Closed::Acted);
    rig.heard(&[ACTION], &[fuyu_api::Closed::Acted]);
    rig.runtime.block_on(rig.world.kernel.close());
}

#[gpui::test]
fn closing_the_old_revision_leaves_the_new_decode_input_reading_and_ticket_alone(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, false);
    let card = approval().with_content(Some(Box::new(fuyu_view::input("note", "Note").into())));
    let old = rig.post(cx, card.clone());
    let request = rig.begin(&old, PICK);
    let wait = rig.pending(cx, &request);
    rig.world.kernel.retire_banner(PLUGIN, ID, old.revision);
    rig.command(Some(json!(card)));
    let next = rig.world.kernel.banner_revision(PLUGIN, ID).unwrap();
    assert_ne!(old.revision, next);
    rig.island.update(cx, |island, window, cx| {
        rig.bridge.placed(&rig.at, island, window, cx);
        rig.host.request_closed(request.card(), Closed::Withdrawn, cx);
        assert_eq!(rig.bridge.pending_banners.borrow().get(&rig.at), Some(&next));
    }).unwrap();
    cx.run_until_parked();
    let fresh = rig.island.update(cx, |island, _, _| island.desk().banners().shown().cloned().unwrap()).unwrap();
    assert_eq!(fresh.revision, next);
    let note = |cx: &mut TestAppContext| cx.update(|cx| {
        rig.bridge.element(&rig.at).unwrap().read(cx).input("note").unwrap().entity_id()
    });
    let field = note(cx);
    cx.update(|cx| rig.host.banner_read(PLUGIN, ID, true, cx));
    let current = rig.begin(&fresh, 4);
    let waiting = rig.pending(cx, &current);
    let late = wait.wait().now_or_never().unwrap();
    check(&late, &request, Stale);
    rig.ready(cx, &request, Stale);
    rig.status(cx, &request, Stale);
    rig.close(cx, &request, Closed::Acted);
    rig.close(cx, &request, Closed::Dismissed);
    assert_eq!(note(cx), field);
    assert!(rig.bridge.read.borrow().contains(&rig.at));
    assert!(rig.bridge.active(&rig.at));
    assert_eq!(rig.bridge.banner_revision(PLUGIN, ID), Some(next));
    rig.status(cx, &current, Unknown);
    rig.heard(&[ACTION], &[]);
    cx.run_until_parked();
    check(&waiting.wait().now_or_never().unwrap(), &current, Queued);
    rig.close(cx, &current, Closed::Acted);
    assert!(!rig.bridge.read.borrow().contains(&rig.at));
    assert!(!rig.bridge.active(&rig.at));
    assert!(rig.bridge.element(&rig.at).is_none());
    rig.heard(&[ACTION], &[fuyu_api::Closed::Acted]);
    rig.runtime.block_on(rig.world.kernel.close());
}

#[gpui::test]
fn a_same_version_reinstall_cannot_answer_or_receive_a_close_for_an_inherited_card(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, false);
    let shown = rig.post(cx, approval());
    let old = rig.begin(&shown, PICK);
    rig.runtime.block_on(install(&rig.world, "replacement", true));
    let reply = rig.submit(cx, &old);
    rig.heard(&[], &[]);
    cx.run_until_parked();
    let receipt = match reply {
        AnswerReply::Pending(wait) => wait.wait().now_or_never().unwrap(),
        AnswerReply::Ready(receipt) => receipt,
        AnswerReply::Unsupported => panic!("旧包不能回退重发"),
    };
    check(&receipt, &old, Stale);
    rig.close(cx, &old, Closed::HandedBack);
    rig.heard(&[], &[]);

    let fresh = rig.post(cx, approval());
    assert_ne!(shown.revision, fresh.revision);
    let current = rig.begin(&fresh, PICK);
    rig.close(cx, &old, Closed::Dismissed);
    let wait = rig.pending(cx, &current);
    rig.close(cx, &current, Closed::Dismissed);
    rig.heard(&[], &[fuyu_api::Closed::Dismissed]);
    cx.run_until_parked();
    check(&wait.wait().now_or_never().unwrap(), &current, Stale);
    rig.ready(cx, &current, Stale);
    rig.runtime.block_on(rig.world.kernel.close());
}

#[gpui::test]
fn a_closed_unit_never_turns_a_retry_or_a_query_into_a_second_delivery(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, true);
    let shown = rig.post(cx, approval());
    let request = rig.begin(&shown, PICK);
    let retries: Vec<_> = (1..super::MAX_ATTEMPTS).map(|_| rig.begin(&shown, PICK)).collect();
    let extra = rig.begin(&shown, PICK);
    let wait = rig.pending(cx, &request);
    drop(rig.runtime);
    cx.run_until_parked();
    check(&wait.wait().now_or_never().unwrap(), &request, NotQueued);
    for ask in std::iter::once(&request).chain(&retries).chain([&request]) {
        let AnswerReply::Ready(receipt) = cx.update(|cx| rig.host.submit_answer(ask, cx)) else {
            panic!("队列已关闭")
        };
        check(&receipt, ask, NotQueued);
        check(&cx.update(|cx| rig.host.answer_status(ask, cx)), ask, NotQueued);
    }
    let AnswerReply::Ready(receipt) = cx.update(|cx| rig.host.submit_answer(&extra, cx)) else {
        panic!("不能淘汰旧请求再发")
    };
    check(&receipt, &extra, Stale);
    assert!(rig.world.kernel.take_banner_action(PLUGIN, ID, shown.revision));
}

#[gpui::test]
fn ordinary_notices_and_legacy_presses_remain_on_their_original_route(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, false);
    let mut plain = rig.post(cx, Card::new().with_title("Notice".into()).with_level(Level::Urgent)
        .with_buttons(vec![button("答").on(false)]));
    assert!(AnswerCard::new(rig.host.as_ref(), &plain).is_none());
    plain.sealed = true;
    let forged = rig.begin(&plain, 0);
    rig.ready(cx, &forged, Stale);
    rig.close(cx, &forged, Closed::Dismissed);
    rig.legacy(cx, &plain, 0);
    rig.heard(&["false"], &[fuyu_api::Closed::Acted]);

    let shown = rig.post(cx, approval());
    let request = rig.begin(&shown, PICK);
    cx.update(|cx| rig.host.told(Deed::BannerPressed {
        plugin: PLUGIN.into(), id: ID.into(), action: shown.buttons[PICK].action.clone(),
    }, cx));
    rig.ready(cx, &request, Stale);
    cx.update(|cx| rig.host.told(Deed::BannerClosed {
        plugin: PLUGIN.into(), id: ID.into(), why: Closed::Acted,
    }, cx));
    rig.heard(&["false", ACTION], &[fuyu_api::Closed::Acted, fuyu_api::Closed::Acted]);
    rig.runtime.block_on(rig.world.kernel.close());
}

#[gpui::test]
fn a_late_queued_receipt_cannot_close_a_repost_before_or_after_its_own_press(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, true);
    let old = rig.post(cx, approval());
    let first = rig.begin(&old, PICK);
    let late = rig.pending(cx, &first);
    rig.heard(&[ACTION], &[]);
    let fresh = rig.post(cx, approval().with_title("New".into()));
    assert_ne!(fresh.revision, old.revision);
    check(&late.wait().now_or_never().unwrap(), &first, Queued);
    rig.status(cx, &first, Stale);
    rig.close(cx, &first, Closed::Acted);
    cx.update(|cx| rig.host.told(Deed::BannerClosed {
        plugin: PLUGIN.into(), id: ID.into(), why: Closed::Acted,
    }, cx));
    assert_eq!(rig.bridge.banner_revision(PLUGIN, ID), Some(fresh.revision));

    let next = rig.begin(&fresh, 2);
    let wait = rig.pending(cx, &next);
    rig.heard(&[ACTION, "false"], &[]);
    rig.close(cx, &first, Closed::Acted);
    rig.status(cx, &next, Queued);
    cx.run_until_parked();
    check(&wait.wait().now_or_never().unwrap(), &next, Queued);
    rig.close(cx, &next, Closed::Acted);
    rig.heard(&[ACTION, "false"], &[fuyu_api::Closed::Acted]);
    rig.runtime.block_on(rig.world.kernel.close());
}

#[gpui::test]
fn a_queued_answer_does_not_authorize_a_close_on_the_replacement_installation(cx: &mut TestAppContext) {
    let rig = Rig::new(cx, false);
    let old = rig.post(cx, approval());
    let first = rig.begin(&old, PICK);
    let wait = rig.pending(cx, &first);
    rig.heard(&[ACTION], &[]);
    rig.runtime.block_on(install(&rig.world, "second", false));
    assert_eq!(rig.world.kernel.banner_revision(PLUGIN, ID), Some(old.revision));
    cx.run_until_parked();
    check(&wait.wait().now_or_never().unwrap(), &first, Queued);
    rig.status(cx, &first, Queued);
    rig.close(cx, &first, Closed::Acted);
    assert_eq!(rig.world.kernel.banner_revision(PLUGIN, ID), None);
    rig.heard(&[ACTION], &[]);
    rig.runtime.block_on(rig.world.kernel.close());
}
