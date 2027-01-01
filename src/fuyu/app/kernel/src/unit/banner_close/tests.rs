use std::sync::Mutex;

use fuyu_api::{
    Outbound, PluginRuntime::{self, Node, Rust}, Point, Start, raw,
    view::{Action, Banner, button},
};
use tokio::{sync::{mpsc, oneshot}, time::Instant};

use super::*;
use crate::{AnswerOutcome, BATCH_LIMIT, Kernel, Running, unit::pump::tests::setup_with_capacity};

mod batches;
mod lifecycle;

const SWAPS: [(PluginRuntime, PluginRuntime); 4] = [(Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust)];
const CARD: &str = "paper";

fn at(id: &str) -> Surface {
    Surface::new(Point::Banner, id)
}

fn request() -> Banner {
    Banner::new().with_buttons(vec![button("蓝").on("blue").seals("paper")])
}

fn body() -> Banner {
    Banner::new().with_content(Some(Box::new(button("查看").on("look").into())))
}

fn post(unit: &mut Unit, id: &str, card: &Banner) -> u64 {
    unit.obey(Outbound::Put { surface: at(id), content: raw(card).unwrap() });
    Kernel(unit.shared.clone()).banner_revision(&unit.id, id).unwrap()
}

#[derive(Default)]
struct RunnerLog(Mutex<Vec<Inbound>>);

impl Running for RunnerLog {
    fn stop(&self) {}

    fn turn(&self, count: u32, batch: Vec<u8>) {
        assert!(batch.len() <= BATCH_LIMIT);
        let messages: Vec<Inbound> = serde_json::from_slice(&batch).unwrap();
        assert_eq!(messages.len(), count as usize);
        assert!(count > 0);
        lock(&self.0).extend(messages);
    }
}

impl RunnerLog {
    fn take(&self) -> Vec<Inbound> {
        std::mem::take(&mut *lock(&self.0))
    }
}

struct Rig {
    k: Kernel,
    u: Unit,
    mail: mpsc::UnboundedReceiver<Msg>,
    log: Arc<RunnerLog>,
}

impl Rig {
    fn new(runtime: PluginRuntime) -> Self {
        let (k, mut u, mail) = setup_with_capacity(runtime, 4);
        let log = Arc::new(RunnerLog::default());
        u.phase = Phase::Running;
        u.show(Status::Running);
        u.copy = Some(log.clone());
        Self { k, u, mail, log }
    }

    fn finish(&self, revision: u64, why: Closed) {
        self.k.finish_banner(&self.u.id, CARD, revision, why);
    }

    async fn receive(&mut self) {
        while let Ok(msg) = self.mail.try_recv() {
            self.u.hear(msg).await;
        }
    }

    async fn flush(&mut self) -> Vec<Inbound> {
        self.receive().await;
        self.u.pump();
        let batch = self.log.take();
        if !batch.is_empty() {
            self.u.heard(b"[]", true).await;
        }
        batch
    }

    fn replace(&mut self, runtime: PluginRuntime) -> Arc<RunnerLog> {
        let mut next = self.u.package.as_deref().unwrap().clone();
        Arc::make_mut(&mut next.manifest).runtime = runtime;
        self.u.package = Some(Arc::new(next));
        let mut book = lock(&self.k.0.book);
        book.packages.insert(self.u.id.clone(), self.u.package.clone().unwrap());
        book.roster.plugins.get_mut(&*self.u.id).unwrap().runtime = runtime;
        let old = std::mem::take(&mut self.log);
        self.u.copy = Some(self.log.clone());
        old
    }
}

#[tokio::test]
async fn the_removed_revision_fires_once_and_only_acted_keeps_the_claimed_press() {
    for runtime in [Rust, Node] {
        for why in [Closed::Acted, Closed::Dismissed, Closed::Expired, Closed::HandedBack, Closed::Withdrawn] {
            let mut rig = Rig::new(runtime);
            let revision = post(&mut rig.u, CARD, &request());
            assert_eq!(post(&mut rig.u, CARD, &request()), revision);
            let press = || rig.k.press_banner(&rig.u.id, CARD, revision, Action::of(&"blue"), "paper".into());
            let ticket = press();
            rig.finish(revision, why);
            assert_eq!(ticket.outcome(), AnswerOutcome::Unknown);
            assert_eq!(press().outcome(), AnswerOutcome::Stale);
            assert_eq!(rig.k.banner_revision(&rig.u.id, CARD), None);
            let fresh = post(&mut rig.u, CARD, &request());
            assert_ne!(fresh, revision);
            rig.finish(revision, Closed::Dismissed);
            rig.receive().await;
            let acted = why == Closed::Acted;
            assert_eq!(ticket.outcome(), if acted { AnswerOutcome::Queued } else { AnswerOutcome::Stale });
            assert_eq!(rig.u.queue.len(), 2 + usize::from(acted));
            assert!(rig.log.take().is_empty());
            let batch = rig.flush().await;
            if acted {
                assert!(matches!(batch.first(), Some(Inbound::Act { surface, act, seq: 1 })
                    if *surface == at(CARD) && act.action == Action::of(&"blue")));
                let click = rig.u.causes.of(Some(1)).by(&rig.u.id).caller().click.unwrap();
                assert!(click.take("paper") && !click.take("paper"));
            }
            assert_eq!(rig.u.next, u64::from(acted));
            assert_eq!(rig.u.user_at.is_some(), acted);
            assert!(matches!(&batch[usize::from(acted)..], [
                Inbound::Delivery { surface, revision: old, state: DeliveryState::Unavailable },
                Inbound::Closed { surface: closed, why: got }
            ] if *surface == at(CARD) && closed == surface && *old == revision && *got == why));
            assert!(rig.k.take_banner_action(&rig.u.id, CARD, fresh));
            assert!(rig.flush().await.is_empty());
        }
    }
}

#[tokio::test]
async fn hiding_after_admission_does_not_revoke_or_repeat_the_answer() {
    for runtime in [Rust, Node] {
        for why in [Closed::Dismissed, Closed::HandedBack, Closed::Acted] {
            let mut rig = Rig::new(runtime);
            let revision = post(&mut rig.u, CARD, &request());
            rig.k.banner_delivery(&rig.u.id, CARD, revision, DeliveryState::Shown);
            assert!(matches!(&rig.flush().await[..], [Inbound::Delivery { .. }]));
            let ticket = rig.k.answer_ticket(&rig.u.id, CARD, revision, 0);
            ticket.submit();
            rig.receive().await;
            assert_eq!(ticket.outcome(), AnswerOutcome::Queued);
            assert!(rig.log.take().is_empty());
            rig.finish(revision, why);
            ticket.submit();
            assert!(matches!(&rig.flush().await[..], [
                Inbound::Act { act, .. }, Inbound::Closed { why: got, .. }
            ] if act.action == Action::of(&"blue") && *got == why));
            assert_eq!(ticket.outcome(), AnswerOutcome::Queued);
            assert_eq!(rig.u.next, 1);
            assert!(rig.u.calm());
        }
    }
}

#[tokio::test]
async fn a_shown_card_keeps_its_close_after_reposting_but_a_retired_card_has_no_close() {
    for runtime in [Rust, Node] {
        for card in [body(), Banner::new().with_title("消息".into())] {
            let mut rig = Rig::new(runtime);
            let revision = post(&mut rig.u, CARD, &card);
            rig.k.banner_delivery(&rig.u.id, CARD, revision, DeliveryState::Shown);
            assert!(matches!(&rig.flush().await[..], [Inbound::Delivery { state: DeliveryState::Shown, .. }]));
            rig.finish(revision, Closed::Dismissed);
            rig.receive().await;
            let fresh = post(&mut rig.u, CARD, &card);
            rig.finish(revision, Closed::Acted);
            assert!(matches!(&rig.flush().await[..], [Inbound::Closed { surface, why: Closed::Dismissed }]
                if *surface == at(CARD)));
            assert_eq!(rig.k.banner_revision(&rig.u.id, CARD), Some(fresh));
            rig.k.retire_banner(&rig.u.id, CARD, fresh);
            rig.finish(fresh, Closed::Withdrawn);
            assert!(rig.mail.is_empty() && rig.u.calm());
        }
    }
}

#[tokio::test]
async fn an_installation_cannot_inherit_a_close_or_its_missing_receipt_at_any_stage() {
    #[derive(Clone, Copy, PartialEq)]
    enum Stage { BeforeClose, InMailbox, Queued }
    use Stage::*;

    for (from, to) in SWAPS {
        for stage in [BeforeClose, InMailbox, Queued] {
            let mut rig = Rig::new(from);
            let revision = post(&mut rig.u, CARD, &body());
            let owner = Arc::downgrade(rig.u.package.as_ref().unwrap());
            if stage != BeforeClose {
                rig.finish(revision, Closed::Dismissed);
                assert_eq!(rig.mail.len(), 2);
                if stage == Queued {
                    rig.receive().await;
                    assert_eq!(rig.u.queue.len(), 2);
                }
            }
            let previous = rig.replace(to);
            assert!(owner.upgrade().is_none());
            if stage == BeforeClose {
                rig.finish(revision, Closed::Dismissed);
                assert!(rig.mail.is_empty());
            }
            assert_eq!(rig.k.banner_revision(&rig.u.id, CARD), None);
            let fresh = post(&mut rig.u, CARD, &body());
            rig.receive().await;
            if stage == InMailbox { assert!(rig.u.queue.is_empty()); }
            rig.u.say(&Inbound::Cancel { id: 7 });
            assert!(matches!(&rig.flush().await[..], [Inbound::Cancel { id: 7 }]));
            assert!(previous.take().is_empty() && rig.u.calm() && rig.u.user_at.is_none() && rig.u.unopened);
            assert_eq!(rig.k.banner_revision(&rig.u.id, CARD), Some(fresh));
            rig.finish(fresh, Closed::Expired);
            assert!(matches!(&rig.flush().await[..], [
                Inbound::Delivery { revision, state: DeliveryState::Unavailable, .. },
                Inbound::Closed { why: Closed::Expired, .. }
            ] if *revision == fresh));
        }
    }
}

#[tokio::test]
async fn the_original_channel_and_the_installed_and_active_packages_must_all_match() {
    for runtime in [Rust, Node] {
        for queued in [false, true] {
            for change in ["book", "active", "channel", "since", "status", "updating", "trial", "off", "closing"] {
                let mut rig = Rig::new(runtime);
                let rev = post(&mut rig.u, CARD, &request());
                rig.finish(rev, Closed::HandedBack);
                if queued { rig.receive().await; }
                let id = rig.u.id.clone();
                let next = Arc::new(rig.u.package.as_deref().unwrap().clone());
                let (tx, other) = mpsc::unbounded_channel();
                {
                    let mut book = lock(&rig.k.0.book);
                    match change {
                        "book" => { book.packages.insert(id, next); }
                        "active" => rig.u.package = Some(next),
                        "channel" => book.units.get_mut(&id).unwrap().tx = tx,
                        "since" => book.roster.plugins.get_mut(&*id).unwrap().since += 1,
                        "status" => book.units.get_mut(&id).unwrap().status = Arc::new(Mutex::new(Status::Running)),
                        "updating" => book.roster.plugins.get_mut(&*id).unwrap().updating = Some("b".into()),
                        "trial" => rig.u.trial = Some(oneshot::channel().0),
                        "off" => rig.u.phase = Phase::Off,
                        "closing" => rig.k.0.closing.store(true, Ordering::SeqCst),
                        _ => unreachable!(),
                    }
                }
                rig.receive().await;
                if !queued { assert!(rig.u.queue.is_empty(), "{change}"); }
                assert!(rig.flush().await.is_empty(), "{change}");
                assert!(rig.u.calm() && other.is_empty() && rig.u.user_at.is_none());
            }
        }
    }
}

#[tokio::test]
async fn the_publishing_mailbox_cannot_be_substituted_even_before_removal() {
    let mut rig = Rig::new(Node);
    let revision = post(&mut rig.u, CARD, &body());
    let (tx, other) = mpsc::unbounded_channel();
    lock(&rig.k.0.book).units.get_mut(&rig.u.id).unwrap().tx = tx;
    rig.finish(revision, Closed::Dismissed);
    assert!(other.is_empty() && rig.mail.is_empty());
    assert!(rig.k.placed(Point::Banner).is_empty());
}

#[tokio::test]
async fn a_withdrawal_keeps_its_own_close_and_a_late_finish_cannot_duplicate_it() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        let revision = post(&mut rig.u, CARD, &request());
        rig.u.obey(Outbound::Remove { surface: at(CARD) });
        let fresh = post(&mut rig.u, CARD, &request());
        rig.finish(revision, Closed::Dismissed);
        assert!(rig.mail.is_empty());
        assert!(matches!(&rig.flush().await[..], [
            Inbound::Delivery { revision: old, state: DeliveryState::Unavailable, .. },
            Inbound::Closed { why: Closed::Withdrawn, .. }
        ] if *old == revision));
        assert_eq!(rig.k.banner_revision(&rig.u.id, CARD), Some(fresh));
    }
}

#[tokio::test]
async fn a_stale_dismissal_or_missing_receipt_never_wakes_a_replacement() {
    for (from, to) in SWAPS {
        for shown in [false, true] {
            let mut rig = Rig::new(from);
            let revision = post(&mut rig.u, CARD, &body());
            if shown {
                rig.k.banner_delivery(&rig.u.id, CARD, revision, DeliveryState::Shown);
                assert!(matches!(&rig.flush().await[..], [Inbound::Delivery { .. }]));
            }
            rig.u.end_run(false).await;
            rig.u.phase = Phase::Idle;
            rig.u.show(Status::Idle);
            rig.finish(revision, Closed::Dismissed);
            assert_eq!(rig.mail.len(), if shown { 1 } else { 2 });
            rig.replace(to);
            rig.u.copy = None;
            rig.receive().await;
            rig.u.tick().await;
            assert!(matches!(rig.u.phase, Phase::Idle));
            assert!(rig.u.calm() && !rig.u.wants_to_run() && rig.u.beginning.is_none());
        }
    }
}
