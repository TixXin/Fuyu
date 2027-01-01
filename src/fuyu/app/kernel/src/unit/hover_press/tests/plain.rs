use std::path::PathBuf;

use fuyu_api::{Outbound, PluginRuntime};
use tokio::time::timeout;

use super::*;
use crate::{Patience, fake::{World, plain}, unit::{After, UnitSeed}};

fn surface() -> Surface {
    Surface::new(Point::Hover, "draft").with_instance(Some("a#b".into()))
}

fn view() -> Hover {
    Hover::new().with_on(Action::of(&false)).with_buttons(vec![
        button("保存").on("first"), button("保存").on(false),
    ])
}

fn publish(unit: &Unit, surface: &Surface, card: &Hover) -> Placed {
    let board = &unit.shared.board;
    board.put(&unit.id, surface, raw(card).unwrap().into(), unit.run, false).unwrap();
    board.at(Point::Hover).remove(0)
}

fn untouched(unit: &Unit) {
    assert!(unit.user_at.is_none() && unit.unopened);
    assert!(unit.causes.of(Some(unit.next)).by_user.is_none());
}

#[tokio::test]
async fn a_plain_press_cannot_use_a_seal_an_empty_action_or_a_neighbour() {
    let same = button("保存").on(false);
    for invalid in [
        same.clone().seals(SEAL), same.clone().busy(true), same.clone().disabled(true), button("保存"),
    ] {
        let (kernel, mut unit, mut mail) = setup(Rust);
        let package = owner(&kernel, &unit);
        let hover = Hover::new().with_buttons(vec![invalid, same.clone()]);
        let placed = publish(&unit, &surface(), &hover);
        for receipt in [
            kernel.press_hover_body(&placed, &package),
            kernel.press_hover_plain(&placed, &package, 0),
            kernel.press_hover_plain(&placed, &package, 2),
            kernel.press_hover_plain(&placed, &package, usize::MAX),
            kernel.press_hover(&placed, &package, 1),
        ] {
            unit.hear(mail.try_recv().unwrap()).await;
            assert_eq!(receipt.await, Ok(Stale));
            assert!(!unit.wants_to_run());
            untouched(&unit);
        }
        let valid = kernel.press_hover_plain(&placed, &package, 1);
        unit.hear(mail.try_recv().unwrap()).await;
        assert_eq!(valid.await, Ok(AnswerOutcome::Queued));
        let author = running(&mut unit);
        unit.pump();
        assert_eq!(*lock(&author.0), [(surface(), Action::of(&false))]);
        assert!(unit.causes.of(Some(unit.next)).click.is_none());
    }
}

#[tokio::test]
async fn body_and_plain_presses_made_while_the_book_is_busy_are_delivered_afterwards() {
    for runtime in [Rust, Node] {
        for body in [true, false] {
            let (kernel, mut unit, mut mail) = setup(runtime);
            let _author = running(&mut unit);
            let placed = publish(&unit, &surface(), &view());
            let package = owner(&kernel, &unit);
            let receipt = {
                let _book = lock(&kernel.0.book);
                if body {
                    kernel.press_hover_body(&placed, &package)
                } else {
                    kernel.press_hover_plain(&placed, &package, 1)
                }
            };
            unit.hear(mail.recv().await.unwrap()).await;
            assert_eq!(receipt.await, Ok(AnswerOutcome::Queued));
        }
    }
}

#[tokio::test(start_paused = true)]
async fn full_queue_does_not_wake_or_retry_and_two_new_presses_keep_their_own_times() {
    for runtime in [Rust, Node] {
        let (kernel, mut unit, mut mail) = setup(runtime);
        let placed = publish(&unit, &surface(), &view());
        let package = owner(&kernel, &unit);
        unit.say(&Inbound::Cancel { id: 1 });
        for receipt in [
            kernel.press_hover_body(&placed, &package),
            kernel.press_hover_plain(&placed, &package, 1),
        ] {
            unit.hear(mail.try_recv().unwrap()).await;
            assert_eq!(receipt.await, Ok(NotQueued));
            assert!(!unit.wants_to_run());
            untouched(&unit);
        }
        let author = running(&mut unit);
        unit.pump();
        unit.heard(b"[]", true).await;
        unit.pump();
        assert!(mail.is_empty() && unit.calm() && lock(&author.0).is_empty());
        untouched(&unit);
        for count in 1..=2 {
            let at = Instant::now();
            let receipt = kernel.press_hover_plain(&placed, &package, 1);
            advance(Duration::from_secs(1)).await;
            unit.hear(mail.try_recv().unwrap()).await;
            assert_eq!(receipt.await, Ok(AnswerOutcome::Queued));
            assert_ne!(unit.user_at, Some(at));
            advance(Duration::from_secs(1)).await;
            unit.pump();
            let cause = unit.causes.of(Some(unit.next));
            assert_eq!((unit.user_at, cause.by_user, unit.unopened), (Some(at), Some(at), false));
            assert!(cause.click.is_none() && cause.window.is_none());
            assert_eq!(*lock(&author.0), vec![(surface(), Action::of(&false)); count]);
            unit.heard(b"[]", true).await;
        }
        unit.end_run(true).await;
        let restarted = running(&mut unit);
        unit.pump();
        assert!(mail.is_empty() && unit.calm() && lock(&restarted.0).is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn withdrawal_or_repost_only_invalidates_clicks_still_in_the_mailbox() {
    for repost in [false, true] {
        for admitted in [false, true] {
            let (kernel, mut unit, mut mail) = setup(Node);
            let placed = publish(&unit, &surface(), &view());
            let package = owner(&kernel, &unit);
            let at = Instant::now();
            let receipt = kernel.press_hover_body(&placed, &package);
            if admitted {
                unit.hear(mail.try_recv().unwrap()).await;
                assert!(unit.wants_to_run());
            }
            kernel.0.board.remove(&unit.id, &placed.surface).unwrap();
            if repost {
                let new = publish(&unit, &surface(), &view());
                assert_ne!(placed.revision, new.revision);
            }
            if !admitted {
                unit.hear(mail.try_recv().unwrap()).await;
                assert!(!unit.wants_to_run());
            }
            assert_eq!(receipt.await, Ok(if admitted { AnswerOutcome::Queued } else { Stale }));
            assert_eq!(kernel.press_hover_body(&placed, &package).try_recv(), Ok(Stale));
            untouched(&unit);
            advance(Duration::from_secs(12)).await;
            let author = running(&mut unit);
            unit.pump();
            if admitted {
                assert_eq!(*lock(&author.0), [(surface(), Action::of(&false))]);
                let cause = unit.causes.of(Some(unit.next));
                assert_eq!((unit.user_at, cause.by_user), (Some(at), Some(at)));
                assert!(!cause.is_by_user() && cause.click.is_none());
            } else {
                assert!(unit.calm() && lock(&author.0).is_empty());
                untouched(&unit);
            }
            assert!(mail.is_empty());
        }
    }
}

#[tokio::test]
async fn a_swapped_button_with_identical_text_and_action_cannot_accept_old_mail() {
    let (kernel, mut unit, mut mail) = setup(Rust);
    let package = owner(&kernel, &unit);
    let plain = button("保存").on(false);
    let sealed = plain.clone().seals(SEAL);
    let first = publish(&unit, &surface(), &Hover::new().with_buttons(vec![plain.clone(), sealed.clone()]));
    let pending = kernel.press_hover_plain(&first, &package, 0);
    let next = publish(&unit, &surface(), &Hover::new().with_buttons(vec![sealed, plain]));
    unit.hear(mail.try_recv().unwrap()).await;
    assert_eq!(pending.await, Ok(Stale));
    let wrong = kernel.press_hover_plain(&next, &package, 0);
    unit.hear(mail.try_recv().unwrap()).await;
    assert_eq!(wrong.await, Ok(Stale));
    assert!(unit.calm() && !unit.wants_to_run());
    untouched(&unit);
    let right = kernel.press_hover_plain(&next, &package, 1);
    unit.hear(mail.try_recv().unwrap()).await;
    assert_eq!(right.await, Ok(AnswerOutcome::Queued));
    let author = running(&mut unit);
    unit.pump();
    assert_eq!(*lock(&author.0), [(surface(), Action::of(&false))]);
    assert!(unit.causes.of(Some(unit.next)).click.is_none());
}

#[tokio::test]
async fn a_new_package_or_mailbox_cannot_take_a_press_before_admission_or_handoff() {
    for admitted in [false, true] {
        for replace_package in [false, true] {
            let (kernel, mut unit, mut mail) = setup(Node);
            let package = owner(&kernel, &unit);
            let placed = publish(&unit, &surface(), &view());
            let pending = kernel.press_hover_body(&placed, &package);
            if admitted {
                unit.hear(mail.try_recv().unwrap()).await;
                assert!(unit.wants_to_run());
            }
            let (tx, other) = mpsc::unbounded_channel();
            {
                let mut book = lock(&kernel.0.book);
                if replace_package {
                    let replacement = Arc::new(unit.package.as_deref().unwrap().clone());
                    book.packages.insert(unit.id.clone(), replacement);
                } else {
                    book.units.get_mut(&unit.id).unwrap().tx = tx;
                }
            }
            if !admitted {
                unit.hear(mail.try_recv().unwrap()).await;
                assert!(!unit.wants_to_run());
            }
            let refused = if replace_package { Stale } else { NotQueued };
            assert_eq!(pending.await, Ok(if admitted { AnswerOutcome::Queued } else { refused }));
            let author = running(&mut unit);
            unit.pump();
            assert!(unit.calm() && lock(&author.0).is_empty());
            assert!(mail.is_empty() && other.is_empty());
            untouched(&unit);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_full_batch_keeps_the_install_and_time_until_the_next_batch() {
    for (by_size, replaced) in [(false, false), (false, true), (true, false), (true, true)] {
        let (kernel, mut unit, mut mail) = setup(Rust);
        let author = running(&mut unit);
        let mut target = surface();
        if by_size {
            target.instance = Some("x".repeat(crate::BATCH_LIMIT - 8192));
        }
        let placed = publish(&unit, &target, &view());
        let at = Instant::now();
        let receipt = kernel.press_hover_plain(&placed, &owner(&kernel, &unit), 0);
        unit.hear(mail.try_recv().unwrap()).await;
        assert_eq!(receipt.await, Ok(AnswerOutcome::Queued));
        if by_size {
            unit.say_first(&Inbound::Drive { name: "y".repeat(8192), value: 0.0, final_value: true });
        } else {
            for id in 0..256 {
                unit.say_first(&Inbound::Cancel { id });
            }
        }
        unit.pump();
        assert!(unit.turn.is_some() && unit.wants_to_run() && lock(&author.0).is_empty());
        untouched(&unit);
        unit.heard(b"[]", true).await;
        advance(Duration::from_secs(3)).await;
        if replaced {
            let next = Arc::new(unit.package.as_deref().unwrap().clone());
            lock(&kernel.0.book).packages.insert(unit.id.clone(), next.clone());
            unit.package = Some(next);
        }
        unit.pump();
        assert!(unit.queue.is_empty() && mail.is_empty());
        if replaced {
            assert!(unit.calm() && lock(&author.0).is_empty());
            untouched(&unit);
        } else {
            assert_eq!(*lock(&author.0), [(target, Action::of(&"first"))]);
            assert_eq!(unit.user_at, Some(at));
            assert_eq!(unit.causes.of(Some(unit.next)).by_user, Some(at));
        }
    }
}

const ID: &str = "@sample/hover";

struct Rig {
    world: World,
    unit: Unit,
    mail: mpsc::UnboundedReceiver<Msg>,
    received: Arc<Mutex<Vec<(&'static str, Action)>>>,
}

impl Rig {
    async fn new(runtime: PluginRuntime) -> Self {
        let world = World::new();
        world.fakes.node.store(true, Ordering::SeqCst);
        let (tx, mail) = mpsc::unbounded_channel();
        let seed = UnitSeed {
            id: ID.into(), shared: world.kernel.0.clone(), tx,
            status: Arc::new(Mutex::new(Status::Off { why: None })), slowed: Arc::default(),
        };
        let unit = Unit::new(&seed);
        lock(&seed.shared.book).units.insert(seed.id, UnitHandle {
            tx: seed.tx, status: seed.status, slowed: seed.slowed, gate: Arc::default(), task: Arc::default(),
        });
        let mut rig = Self { world, unit, mail, received: Arc::default() };
        let folder = rig.package(runtime, "original", false);
        rig.world.kernel.install(folder, false, Patience::User).await.unwrap();
        rig.next(|m| matches!(m, Msg::On { .. })).await;
        rig.launch().await;
        rig
    }

    fn package(&self, runtime: PluginRuntime, name: &'static str, reject: bool) -> PathBuf {
        let received = self.received.clone();
        self.world.fakes.script(name, move || {
            let received = received.clone();
            plain(&[], move |message, out| {
                match message {
                    Inbound::Start(_) => out.said.push(Outbound::Put {
                        surface: surface(), content: raw(&view()).unwrap(),
                    }),
                    Inbound::Act { surface: at, act, .. } => {
                        assert_eq!(at, &surface());
                        lock(&received).push((name, act.action.clone()));
                    }
                    Inbound::Render { id, .. } if reject => {
                        out.said.pop();
                        out.done(*id, serde_json::Value::Null);
                    }
                    _ => {}
                }
                Ok(())
            })
        });
        let points = r#"points = [
            { kind = "island.hover/v2", id = "draft", title = { zh = "卡", en = "Card" } },
            { kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } }
        ]"#;
        let more = format!("runtime = \"{}\"\n{points}", runtime.as_str());
        let folder = self.world.package(ID, "1.0.0", name, &more);
        if runtime == Node {
            std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        }
        folder
    }

    async fn receive(&mut self) -> Msg {
        timeout(Duration::from_secs(10), self.mail.recv()).await.unwrap().unwrap()
    }

    async fn next(&mut self, expected: impl FnOnce(&Msg) -> bool) {
        let msg = self.receive().await;
        assert!(expected(&msg));
        self.unit.hear(msg).await;
    }

    async fn batch(&mut self) {
        self.unit.pump();
        self.next(|m| matches!(m, Msg::Answer { .. })).await;
    }

    async fn launch(&mut self) {
        self.next(|m| matches!(m, Msg::Launched { .. })).await;
        self.batch().await;
        assert!(matches!(self.unit.phase, Phase::Running));
    }

    async fn admit(&mut self, receipt: oneshot::Receiver<AnswerOutcome>) {
        self.next(|m| matches!(m, Msg::HoverPress(..))).await;
        assert_eq!(receipt.await, Ok(AnswerOutcome::Queued));
    }

    async fn close(mut self) {
        self.unit.end_run(false).await;
        drop((self.unit, self.mail));
        self.world.kernel.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn two_idle_clicks_wake_the_same_install_once_and_survive_its_redraw() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime).await;
        let kernel = rig.world.kernel.clone();
        let old = kernel.placed(Point::Hover).remove(0);
        let package = owner(&kernel, &rig.unit);
        rig.unit.stop(After::Idle);
        rig.batch().await;
        assert_eq!(kernel.status(ID), Some(Status::Idle));
        let first = Instant::now();
        let a = kernel.press_hover_body(&old, &package);
        advance(Duration::from_millis(100)).await;
        let second = Instant::now();
        let b = kernel.press_hover_body(&old, &package);
        rig.admit(a).await;
        rig.unit.tick().await;
        assert!(matches!(rig.unit.phase, Phase::Launching));
        rig.admit(b).await;
        advance(Duration::from_secs(12)).await;
        rig.launch().await;
        assert_eq!(rig.world.fakes.launches.load(Ordering::SeqCst), 2);
        assert_ne!(kernel.placed(Point::Hover)[0].revision, old.revision);
        assert!(package.ptr_eq(&owner(&kernel, &rig.unit)));
        assert!(rig.unit.user_at.is_none() && lock(&rig.received).is_empty());
        rig.batch().await;
        assert_eq!(*lock(&rig.received), vec![("original", Action::of(&false)); 2]);
        for (seq, at) in [(rig.unit.next - 1, first), (rig.unit.next, second)] {
            let cause = rig.unit.causes.of(Some(seq));
            assert_eq!(cause.by_user, Some(at));
            assert!(!cause.is_by_user() && cause.click.is_none());
        }
        assert_eq!(rig.unit.user_at, Some(second));
        assert!(rig.unit.calm() && rig.mail.is_empty());
        rig.close().await;
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Update {
    Drained,
    TimedOut,
    RolledBack,
}

#[tokio::test(start_paused = true)]
async fn manual_reinstall_drains_discards_or_returns_the_clicks_to_the_original() {
    for (from, to) in [(Rust, Rust), (Node, Node), (Rust, Node), (Node, Rust)] {
        for outcome in [Update::Drained, Update::TimedOut, Update::RolledBack] {
            let mut rig = Rig::new(from).await;
            let kernel = rig.world.kernel.clone();
            let old = kernel.placed(Point::Hover).remove(0);
            let original = owner(&kernel, &rig.unit);
            rig.unit.say(&Inbound::Cancel { id: 1 });
            rig.unit.pump();
            let previous = rig.receive().await;
            assert!(matches!(previous, Msg::Answer { .. }));
            let body_time = Instant::now();
            rig.admit(kernel.press_hover_body(&old, &original)).await;
            advance(Duration::from_millis(100)).await;
            let button_time = Instant::now();
            rig.admit(kernel.press_hover_plain(&old, &original, 0)).await;
            rig.unit.pump();
            assert_eq!(rig.unit.queue.len(), 2);
            untouched(&rig.unit);
            let rollback = outcome == Update::RolledBack;
            let folder = rig.package(to, "candidate", rollback);
            let installer = kernel.clone();
            let update = tokio::spawn(async move { installer.install(folder, false, Patience::User).await });
            rig.next(|m| matches!(m, Msg::Released(_))).await;
            rig.next(|m| matches!(m, Msg::Rest { patience: Some(_), .. })).await;
            rig.unit.tick().await;
            assert!(rig.unit.open() && rig.unit.rest.is_some());
            let late = kernel.press_hover_plain(&old, &original, 1);
            rig.next(|m| matches!(m, Msg::HoverPress(..))).await;
            assert_eq!(late.await, Ok(NotQueued));
            assert_eq!(rig.unit.queue.len(), 2);
            untouched(&rig.unit);
            let expected = [("original", Action::of(&false)), ("original", Action::of(&"first"))];
            if outcome == Update::Drained {
                rig.unit.hear(previous).await;
                rig.batch().await;
                assert_eq!(*lock(&rig.received), expected);
                assert_eq!(rig.unit.causes.of(Some(rig.unit.next - 1)).by_user, Some(body_time));
                assert_eq!(rig.unit.user_at, Some(button_time));
                rig.unit.tick().await;
            } else {
                advance(rig.unit.shared.limits.update_wait).await;
                rig.unit.tick().await;
                rig.unit.hear(previous).await;
                assert!(lock(&rig.received).is_empty());
                untouched(&rig.unit);
            }
            assert!(matches!(rig.unit.phase, Phase::Stopping { then: After::Rest { .. }, .. }));
            rig.batch().await;
            assert!(matches!(rig.unit.phase, Phase::Resting));
            rig.next(|m| matches!(m, Msg::Try { .. })).await;
            rig.launch().await;
            assert!(rig.unit.held.is_some() && rig.unit.trial.is_some());
            assert_eq!(rig.unit.wants_to_run(), outcome != Update::Drained);
            rig.batch().await;
            if rollback {
                rig.next(|m| matches!(m, Msg::Back { .. })).await;
                rig.launch().await;
                assert!(lock(&rig.received).is_empty());
                untouched(&rig.unit);
                rig.batch().await;
                assert_eq!(rig.unit.causes.of(Some(rig.unit.next - 1)).by_user, Some(body_time));
                assert_eq!(rig.unit.user_at, Some(button_time));
            } else {
                rig.next(|m| matches!(m, Msg::Accept { .. })).await;
                assert!(!rig.unit.wants_to_run());
                rig.unit.pump();
                assert_eq!(kernel.press_hover_body(&old, &original).try_recv(), Ok(Stale));
                assert_eq!(kernel.press_hover_plain(&old, &original, 0).try_recv(), Ok(Stale));
            }
            assert_eq!(update.await.unwrap().is_err(), rollback);
            assert!(rig.unit.calm() && rig.mail.is_empty());
            let current = owner(&kernel, &rig.unit);
            assert_eq!(original.ptr_eq(&current), rollback);
            let fresh = kernel.placed(Point::Hover).remove(0);
            if !rollback {
                assert_eq!(old.revision, fresh.revision);
                assert!(Arc::ptr_eq(&old.content, &fresh.content));
            }
            if outcome == Update::TimedOut {
                untouched(&rig.unit);
                assert!(lock(&rig.received).is_empty());
            } else {
                assert_eq!(*lock(&rig.received), expected);
                assert_eq!(rig.unit.user_at, Some(button_time));
            }
            let fresh_time = Instant::now();
            rig.admit(kernel.press_hover_plain(&fresh, &current, 1)).await;
            rig.batch().await;
            let recipient = if rollback { "original" } else { "candidate" };
            assert_eq!(lock(&rig.received).last(), Some(&(recipient, Action::of(&false))));
            assert_eq!(rig.unit.user_at, Some(fresh_time));
            rig.close().await;
        }
    }
}
