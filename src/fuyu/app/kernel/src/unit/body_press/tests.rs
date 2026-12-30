use std::{sync::Mutex, task::{Context, Waker}};

use fuyu_api::{
    Caller, Closed, Command, DeliveryState, Inbound, Outbound, PluginRuntime::{self, Node, Rust}, PointEntry,
    raw, view::{Action, Banner, Level, button},
};
use serde_json::{Value, json};
use tokio::{sync::{mpsc, oneshot}, time::{Duration, advance}};

use super::*;
use crate::{AnswerOutcome, BATCH_LIMIT, Running, unit::pump::tests::setup_with_capacity};

const SEAL: &str = "复核:一\r\n二";

fn surface() -> Surface {
    Surface::new(Point::Banner, "review")
}

fn card(title: &str) -> Banner {
    Banner::new().with_title(title.into()).with_level(Level::Urgent)
        .with_content(Some(Box::new(button("确认").on("inside").seals(SEAL).into())))
}

fn input(value: Option<Value>) -> UserAct {
    UserAct::new(Action::of(&"inside")).with_list(Some("files".into()))
        .with_row(Some("a#2".into())).with_value(value)
}

#[derive(Default)]
struct Batches(Mutex<Vec<Vec<Inbound>>>);

impl Running for Batches {
    fn stop(&self) {}

    fn turn(&self, count: u32, batch: Vec<u8>) {
        assert!(batch.len() <= BATCH_LIMIT);
        let messages: Vec<Inbound> = serde_json::from_slice(&batch).unwrap();
        assert_eq!(messages.len(), count as usize);
        assert!(!messages.is_empty());
        lock(&self.0).push(messages);
    }
}

impl Batches {
    fn one(&self) -> Vec<Inbound> {
        let mut batches = lock(&self.0);
        assert_eq!(batches.len(), 1);
        batches.pop().unwrap()
    }

    fn empty(&self) -> bool {
        lock(&self.0).is_empty()
    }
}

struct Rig {
    kernel: Kernel,
    unit: Unit,
    mail: mpsc::UnboundedReceiver<Msg>,
    batches: Arc<Batches>,
}

impl Rig {
    fn new(runtime: PluginRuntime) -> Self {
        let (kernel, mut unit, mail) = setup_with_capacity(runtime, 3);
        let mut package = unit.package.as_deref().unwrap().clone();
        let manifest = Arc::make_mut(&mut package.manifest);
        manifest.points.push(PointEntry::new(Point::Banner, surface().id, Default::default()));
        let mut command = Command::new("receive".into(), Default::default());
        command.accepts.push("text".into());
        manifest.commands.push(command);
        let package = Arc::new(package);
        lock(&kernel.0.book).packages.insert(unit.id.clone(), package.clone());
        unit.package = Some(package);
        let batches = Arc::<Batches>::default();
        unit.copy = Some(batches.clone());
        unit.phase = Phase::Running;
        unit.show(Status::Running);
        Self { kernel, unit, mail, batches }
    }

    fn publish(&mut self, banner: &Banner) -> Placed {
        self.unit.obey(Outbound::Put { surface: surface(), content: raw(banner).unwrap() });
        self.kernel.placed(Point::Banner).pop().unwrap()
    }

    fn revision(&self) -> Option<u64> {
        self.kernel.banner_revision(&self.unit.id, &surface().id)
    }

    async fn receive(&mut self, queued: usize) {
        let message = self.mail.try_recv().unwrap();
        assert!(matches!(message, Msg::BodyPress(..)));
        self.unit.hear(message).await;
        assert_eq!(self.unit.queue.len(), queued);
    }

    fn untouched(&self) {
        assert!(self.unit.unopened && self.unit.user_at.is_none());
        for seq in 1..=self.unit.next + 1 {
            let cause = self.unit.causes.of(Some(seq));
            assert!(cause.by_user.is_none() && cause.click.is_none());
        }
    }

    fn replace(&mut self) -> Arc<Batches> {
        let new = Arc::new(self.unit.package.as_deref().unwrap().clone());
        lock(&self.kernel.0.book).packages.insert(self.unit.id.clone(), new.clone());
        self.unit.package = Some(new);
        let old = std::mem::take(&mut self.batches);
        self.unit.copy = Some(self.batches.clone());
        old
    }

    fn expect_act(&self, message: &Inbound, pressed: Instant, value: Option<Value>, seal: &str) {
        let Inbound::Act { seq, surface: at, act } = message else { panic!("应收到正文动作") };
        assert_eq!(at, &surface());
        assert_eq!(act.action, Action::of(&"inside"));
        assert_eq!(act.list.as_deref(), Some("files"));
        assert_eq!(act.row.as_deref(), Some("a#2"));
        assert_eq!(act.value, value);
        let cause = self.unit.causes.of(Some(*seq));
        assert_eq!(cause.by_user, Some(pressed));
        let caller = cause.by(&self.unit.id).caller();
        assert_eq!(caller.by_user, pressed.elapsed() <= Duration::from_secs(10));
        if !caller.by_user || seal.is_empty() {
            assert!(caller.click.is_none());
        } else {
            let click = caller.click.unwrap();
            assert!(click.take(seal) && !click.take(seal));
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_coalesced_body_keeps_each_value_and_click_without_answering_the_card() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        let banner = card("原卡").with_buttons(vec![button("同意").on(true).seals("footer")]);
        let placed = rig.publish(&banner);
        let send = rig.kernel.bind_banner_body(&placed).unwrap();
        let first = Instant::now();
        let value = json!(["a#2", "b"]);
        assert!(send(input(Some(value.clone())), String::new(), first));
        assert_eq!(rig.mail.len(), 1);
        assert_eq!(rig.publish(&banner).revision, placed.revision);
        advance(Duration::from_millis(400)).await;
        rig.receive(1).await;
        let second = Instant::now();
        assert!(send(input(None), SEAL.into(), second));
        rig.receive(2).await;
        rig.untouched();
        assert!(rig.batches.empty() && rig.mail.is_empty());
        advance(Duration::from_secs(2)).await;
        rig.unit.pump();
        let batch = rig.batches.one();
        assert_eq!(batch.len(), 2);
        rig.expect_act(&batch[0], first, Some(value), "");
        rig.expect_act(&batch[1], second, None, SEAL);
        assert_eq!(rig.unit.user_at, Some(second));
        assert_eq!(rig.revision(), Some(placed.revision));
        rig.unit.heard(b"[]", true).await;
        let ticket = rig.kernel.answer_ticket(&rig.unit.id, "review", placed.revision, 0);
        ticket.submit();
        assert!(!send(input(None), SEAL.into(), Instant::now()));
        rig.unit.hear(rig.mail.try_recv().unwrap()).await;
        assert_eq!(ticket.outcome(), AnswerOutcome::Queued);
        assert!(!send(input(None), SEAL.into(), Instant::now()));
        rig.kernel.finish_banner(&rig.unit.id, "review", placed.revision, Closed::Acted);
        assert_eq!(rig.revision(), None);
        while let Ok(message) = rig.mail.try_recv() { rig.unit.hear(message).await; }
        rig.unit.pump();
        let batch = rig.batches.one();
        assert!(matches!(batch.first(), Some(Inbound::Act { act, .. }) if act.action == Action::of(&true)));
        assert_eq!(batch.iter().filter(|m| matches!(m, Inbound::Act { .. })).count(), 1);
        assert!(matches!(batch.last(), Some(Inbound::Closed { why: Closed::Acted, .. })));
    }
}

#[tokio::test]
async fn no_body_or_no_original_publication_cannot_be_bound() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        let no_body = rig.publish(&Banner::new().with_buttons(vec![button("同意").on(true)]));
        assert!(rig.kernel.bind_banner_body(&no_body).is_none());
        let placed = rig.publish(&card("正文"));
        let mut forged = placed.clone();
        forged.content = raw(&card("正文")).unwrap().into();
        assert!(rig.kernel.bind_banner_body(&forged).is_none());
        let send = rig.kernel.bind_banner_body(&placed).unwrap();
        assert!(!send(UserAct::default(), SEAL.into(), Instant::now()));
        {
            let _book = lock(&rig.kernel.0.book);
            assert!(!send(input(None), SEAL.into(), Instant::now()));
        }
        {
            let _status = lock(&rig.unit.status);
            assert!(!send(input(None), SEAL.into(), Instant::now()));
        }
        {
            let _board = rig.kernel.0.board.bodies();
            assert!(!send(input(None), SEAL.into(), Instant::now()));
        }
        assert!(rig.mail.is_empty());
        let old = rig.unit.package.clone().unwrap();
        rig.replace();
        assert!(Arc::ptr_eq(&old.manifest, &rig.unit.package.as_ref().unwrap().manifest));
        assert_eq!(rig.revision(), Some(placed.revision));
        assert!(!send(input(None), SEAL.into(), Instant::now()));
        assert!(rig.kernel.bind_banner_body(&placed).is_none());
        assert!(!rig.kernel.0.board.still(&rig.unit.id, &surface(), &placed.content, 2, rig.unit.package.as_ref()));
        assert!(rig.mail.is_empty());
        rig.untouched();
    }
}

#[tokio::test]
async fn an_unsealed_body_press_made_while_the_kernel_is_busy_arrives_afterwards() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        let placed = rig.publish(&card("正文"));
        let send = rig.kernel.bind_banner_body(&placed).unwrap();
        {
            let _book = lock(&rig.kernel.0.book);
            assert!(send(input(None), String::new(), Instant::now()));
            assert!(rig.mail.is_empty());
        }
        let message = rig.mail.recv().await.unwrap();
        assert!(matches!(message, Msg::BodyPress(..)));
        rig.unit.hear(message).await;
        assert_eq!(rig.unit.queue.len(), 1);
    }
}

#[tokio::test(start_paused = true)]
async fn accepting_a_trial_needs_its_own_publication_even_for_identical_body_bytes() {
    for runtime in [Rust, Node] {
        for repost in [false, true] {
            let mut rig = Rig::new(runtime);
            let banner = card("仅正文");
            let placed = rig.publish(&banner);
            rig.kernel.banner_delivery(&rig.unit.id, "review", placed.revision, DeliveryState::Shown);
            rig.unit.hear(rig.mail.try_recv().unwrap()).await;
            rig.unit.pump();
            assert!(matches!(&rig.batches.one()[..], [Inbound::Delivery { state: DeliveryState::Shown, .. }]));
            rig.unit.heard(b"[]", true).await;
            let original = rig.kernel.bind_banner_body(&placed).unwrap();
            assert!(original(input(None), SEAL.into(), Instant::now()));
            rig.receive(1).await;
            assert!(original(input(None), SEAL.into(), Instant::now()));
            let previous = rig.replace();
            rig.unit.run += 1;
            rig.unit.held = Some(Default::default());
            rig.unit.show(Status::Updating);
            rig.receive(1).await;
            if repost {
                let put = Outbound::Put { surface: surface(), content: raw(&banner).unwrap() };
                rig.unit.heard(&serde_json::to_vec(&[put]).unwrap(), true).await;
            }
            rig.unit.pump();
            assert_eq!(rig.revision(), Some(placed.revision));
            assert!(rig.batches.empty() && previous.empty());
            rig.unit.accept();
            rig.unit.pump();
            assert!(rig.unit.calm() && rig.batches.empty() && previous.empty());
            assert!(!original(input(None), SEAL.into(), Instant::now()));
            assert!(rig.mail.is_empty());
            rig.untouched();
            let current = rig.kernel.placed(Point::Banner).pop().unwrap();
            assert_eq!(current.content.get(), placed.content.get());
            assert_eq!(current.revision != placed.revision, repost);
            let new = rig.kernel.bind_banner_body(&current);
            assert_eq!(new.is_some(), repost);
            if let Some(send) = new {
                let now = Instant::now();
                assert!(send(input(None), SEAL.into(), now));
                rig.receive(1).await;
                rig.unit.pump();
                let batch = rig.batches.one();
                assert_eq!(batch.len(), 1);
                rig.expect_act(&batch[0], now, None, SEAL);
                assert!(previous.empty());
            }
            assert_eq!(rig.revision(), Some(current.revision));
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Change {
    Repost, Withdraw, Edit, Installed, Active, Both, Since, Updating, Trial, Channel, Claimed,
}

#[tokio::test]
async fn mail_and_queued_input_are_both_checked_without_touching_another_install() {
    for runtime in [Rust, Node] {
        for queued in [false, true] {
            for change in [
                Change::Repost, Change::Withdraw, Change::Edit, Change::Installed, Change::Active,
                Change::Both, Change::Since, Change::Updating, Change::Trial, Change::Channel, Change::Claimed,
            ] {
                let mut rig = Rig::new(runtime);
                let placed = rig.publish(&card("原卡"));
                let send = rig.kernel.bind_banner_body(&placed).unwrap();
                assert!(send(input(None), SEAL.into(), Instant::now()));
                if queued { rig.receive(1).await; }
                let original = rig.unit.package.as_ref().unwrap().clone();
                let previous = rig.batches.clone();
                let shared = rig.unit.shared.clone();
                let id = rig.unit.id.clone();
                let (tx, other) = mpsc::unbounded_channel();
                let mut revision = Some(placed.revision);
                match change {
                    Change::Repost | Change::Withdraw | Change::Edit => {
                        if !matches!(change, Change::Edit) {
                            shared.board.remove(&id, &surface()).unwrap();
                        }
                        if !matches!(change, Change::Withdraw) {
                            let content = if matches!(change, Change::Edit) {
                                raw(&card("新卡")).unwrap().into()
                            } else {
                                placed.content.clone()
                            };
                            shared.board.put_from(&id, &surface(), content, 1, false, Arc::downgrade(&original)).unwrap();
                        }
                        revision = rig.revision();
                        assert_ne!(revision, Some(placed.revision));
                    }
                    Change::Installed => {
                        lock(&shared.book).packages.insert(id, Arc::new((*original).clone()));
                    }
                    Change::Active => rig.unit.package = Some(Arc::new((*original).clone())),
                    Change::Both => { rig.replace(); }
                    Change::Since => lock(&shared.book).roster.plugins.get_mut(&*id).unwrap().since += 1,
                    Change::Updating => lock(&shared.book).roster.plugins.get_mut(&*id).unwrap().updating = Some("b".into()),
                    Change::Trial => rig.unit.trial = Some(oneshot::channel().0),
                    Change::Channel => lock(&shared.book).units.get_mut(&id).unwrap().tx = tx,
                    Change::Claimed => assert!(rig.kernel.take_banner_action(&id, "review", placed.revision)),
                }
                if !queued { rig.receive(0).await; }
                assert!(rig.batches.empty() && previous.empty());
                rig.unit.say(&Inbound::Cancel { id: 7 });
                rig.unit.pump();
                assert!(matches!(&rig.batches.one()[..], [Inbound::Cancel { id: 7 }]), "{change:?}");
                assert!(previous.empty() && rig.unit.queue.is_empty() && rig.mail.is_empty() && other.is_empty());
                assert_eq!(rig.revision(), revision);
                rig.untouched();
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn full_queues_oversize_input_and_delayed_wakes_do_not_grant_a_new_click() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        let placed = rig.publish(&card("确认"));
        let send = rig.kernel.bind_banner_body(&placed).unwrap();
        for id in 0..3 { rig.unit.say(&Inbound::Cancel { id }); }
        assert!(send(input(None), SEAL.into(), Instant::now()));
        rig.receive(3).await;
        rig.unit.pump();
        assert_eq!(rig.batches.one().len(), 3);
        rig.unit.heard(b"[]", true).await;
        rig.untouched();
        let huge = json!("x".repeat(BATCH_LIMIT));
        assert!(send(input(Some(huge)), SEAL.into(), Instant::now()));
        rig.receive(1).await;
        rig.unit.pump();
        assert!(rig.batches.empty() && rig.unit.calm());
        rig.untouched();
        rig.unit.phase = Phase::Idle;
        rig.unit.show(Status::Idle);
        rig.unit.copy = None;
        let pressed = Instant::now();
        assert!(send(input(Some(json!(false))), SEAL.into(), pressed));
        advance(Duration::from_secs(6)).await;
        rig.receive(1).await;
        assert!(rig.unit.wants_to_run());
        advance(Duration::from_secs(6)).await;
        rig.unit.phase = Phase::Running;
        rig.unit.show(Status::Running);
        rig.unit.copy = Some(rig.batches.clone());
        rig.unit.pump();
        let batch = rig.batches.one();
        assert_eq!(batch.len(), 1);
        rig.expect_act(&batch[0], pressed, Some(json!(false)), SEAL);
        assert!(rig.unit.unopened && rig.unit.user_at.is_none());
        assert_eq!(rig.revision(), Some(placed.revision));
    }
}

#[tokio::test(start_paused = true)]
async fn deferral_by_count_or_bytes_keeps_the_original_target_and_press() {
    for runtime in [Rust, Node] {
        for by_bytes in [false, true] {
            for replace in [false, true] {
                let mut rig = Rig::new(runtime);
                let placed = rig.publish(&card("确认"));
                let send = rig.kernel.bind_banner_body(&placed).unwrap();
                let value = by_bytes.then(|| json!("x".repeat(fuyu_api::Parts::BODY_LIMIT)));
                let pressed = Instant::now();
                assert!(send(input(value.clone()), SEAL.into(), pressed));
                rig.receive(1).await;
                if by_bytes {
                    rig.unit.say_first(&Inbound::Drive { name: "y".repeat(8192), value: 0.0, final_value: true });
                } else {
                    for id in 0..256 { rig.unit.say_first(&Inbound::Cancel { id }); }
                }
                rig.unit.pump();
                let first = rig.batches.one();
                assert_eq!(first.len(), if by_bytes { 1 } else { 256 });
                assert!(first.iter().all(|m| matches!(m, Inbound::Cancel { .. } | Inbound::Drive { .. })));
                assert_eq!(rig.unit.queue.len(), 1);
                rig.untouched();
                rig.unit.heard(b"[]", true).await;
                advance(Duration::from_secs(2)).await;
                let original = rig.batches.clone();
                if replace { rig.replace(); }
                rig.unit.pump();
                assert!(rig.unit.queue.is_empty() && rig.mail.is_empty());
                if replace {
                    assert!(rig.batches.empty() && original.empty() && rig.unit.turn.is_none());
                    rig.untouched();
                } else {
                    let next = rig.batches.one();
                    assert_eq!(next.len(), 1);
                    rig.expect_act(&next[0], pressed, value, SEAL);
                }
                assert_eq!(rig.revision(), Some(placed.revision));
            }
        }
    }
}

#[tokio::test]
async fn a_transfer_after_encoding_can_still_revoke_the_body_without_losing_the_command() {
    for runtime in [Rust, Node] {
        for replace in [false, true] {
            let mut rig = Rig::new(runtime);
            let placed = rig.publish(&card("确认"));
            let send = rig.kernel.bind_banner_body(&placed).unwrap();
            assert!(send(input(None), SEAL.into(), Instant::now()));
            rig.receive(1).await;
            let package = rig.unit.package.clone().unwrap();
            let shared = rig.unit.shared.clone();
            let id = rig.unit.id.clone();
            let mut transfer = Box::pin(rig.kernel.dispatch(
                (&id, Arc::downgrade(&package)), "receive", "text", json!({"text": "sample"}),
                (Caller::new(), None), move || {
                    if replace {
                        lock(&shared.book).packages.insert(package.id.clone(), Arc::new((*package).clone()));
                    } else {
                        shared.board.remove(&package.id, &surface()).unwrap();
                    }
                    Ok(())
                },
            ));
            assert!(transfer.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
            rig.unit.hear(rig.mail.try_recv().unwrap()).await;
            assert_eq!(rig.unit.queue.len(), 2);
            rig.unit.pump();
            let batch = rig.batches.one();
            let [Inbound::Command { id, command, .. }] = &batch[..] else { panic!("应只交出命令") };
            assert_eq!(command, "receive");
            rig.untouched();
            let answer = json!([{"done": {"id": id, "body": null}}]);
            rig.unit.heard(&serde_json::to_vec(&answer).unwrap(), true).await;
            transfer.await.unwrap();
            assert!(rig.unit.calm() && rig.mail.is_empty());
            assert_eq!(rig.revision(), replace.then_some(placed.revision));
        }
    }
}
