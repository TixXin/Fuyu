mod delivery;
mod wake;

use super::*;

const COMMAND: &str = "save:now";

fn bar_manifest(runtime: PluginRuntime) -> Manifest {
    let mut installed = manifest(runtime);
    installed.settings_blocks.clear();
    installed.commands[0].id = COMMAND.into();
    installed.points.push(PointEntry::new(Point::Window, "other".into(), Default::default()));
    installed
}

impl Rig {
    fn bar(runtime: PluginRuntime) -> Self {
        let mut rig = Self::new(runtime);
        rig.replace(bar_manifest(runtime));
        rig
    }

    fn gesture(&self) -> impl Future<Output = Result<Option<OpenTarget>, Failure>> + use<> {
        self.world.kernel.bar_gesture(ID, COMMAND).unwrap()
    }

    fn choose(&self, view: &str) {
        let values = [("destination".into(), json!(view))].into();
        self.unit.tx.send(Msg::Settings(values)).unwrap();
    }

    async fn apply_choice(&mut self) {
        let msg = self.mail.try_recv().unwrap();
        assert!(matches!(msg, Msg::Settings(_)));
        self.unit.hear(msg).await;
    }
}

#[tokio::test]
async fn only_a_unique_command_of_the_enabled_installation_enters_the_mailbox() {
    for runtime in [Rust, Node] {
        for case in 0..13 {
            let mut rig = Rig::bar(runtime);
            let mut installed = bar_manifest(runtime);
            match case {
                0 => installed.commands.clear(),
                1 => installed.commands[0].id = "save".into(),
                2 => installed.commands.push(installed.commands[0].clone()),
                _ => {}
            }
            rig.replace(installed);
            {
                let mut book = lock(&rig.unit.shared.book);
                match case {
                    3 => book.roster.plugins.get_mut(ID).unwrap().off = Some(Why::User),
                    4 => { book.roster.paused.insert(ID.into()); }
                    5 => { book.roster.missing_runtime.insert(ID.into()); }
                    6 => book.roster.plugins.get_mut(ID).unwrap().updating = Some("trial".into()),
                    7 => book.roster.plugins.get_mut(ID).unwrap().version = "2".into(),
                    8 => book.roster.plugins.get_mut(ID).unwrap().folder = "other".into(),
                    9 => *lock(&rig.unit.status) = Status::Updating,
                    10 => *lock(&rig.unit.status) = Status::NotNeeded,
                    11 => Arc::make_mut(book.packages.get_mut(ID).unwrap()).code = None,
                    12 => rig.unit.shared.closing.store(true, Ordering::SeqCst),
                    _ => {}
                }
            }
            assert!(rig.world.kernel.bar_gesture(ID, COMMAND).is_err());
            assert!(rig.mail.is_empty() && !rig.unit.wants_to_run());
            rig.untouched();
        }
    }
}

#[tokio::test]
async fn a_missing_or_ambiguous_point_cannot_become_a_direct_command() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::bar(runtime);
        let mut installed = bar_manifest(runtime);
        installed.commands[0].extra.remove("view_setting");
        installed.commands[0].extra.insert("view".into(), json!("gone"));
        rig.replace(installed);
        assert!(rig.world.kernel.bar_gesture(ID, COMMAND).is_err());
        assert!(rig.mail.is_empty());
        let mut installed = bar_manifest(runtime);
        installed.points.push(PointEntry::new(Point::IslandPage, "dialog".into(), Default::default()));
        rig.replace(installed);
        rig.unit.settings.insert("destination".into(), json!("dialog"));
        let pending = rig.gesture();
        rig.receive(0).await;
        assert!(pending.await.unwrap_err().is(Failure::BAD_PARAMS));
        assert!(!rig.unit.wants_to_run());
        rig.untouched();
    }
}

#[tokio::test]
async fn the_same_command_needs_its_real_block_for_settings_and_only_toggles_for_a_gesture() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime);
        rig.unit.settings.insert("destination".into(), json!("dialog"));
        let button = rig.send();
        rig.receive(1).await;
        let window = rig.world.kernel.bar_gesture(ID, "save").unwrap();
        rig.receive(1).await;
        assert!(window.await.unwrap().unwrap().is_gesture_window());
        rig.running();
        rig.unit.pump();
        assert_eq!(rig.author.commands(), [1]);
        let opened = rig.opened();
        assert_eq!(opened.len(), 1);
        assert_eq!(opened[0].0, Point::Window);
        assert!(!opened[0].1.is_gesture_window());
        rig.done(1).await;
        assert_eq!(button.await.unwrap(), b"1");
        assert!(rig.unit.calm() && rig.mail.is_empty());
    }
}

#[tokio::test]
async fn a_busy_admission_never_retries_by_name() {
    let rig = Rig::bar(Rust);
    let kernel = &rig.world.kernel;
    let busy = || assert!(matches!(kernel.bar_gesture(ID, COMMAND), Err(e) if e.is("busy")));
    let gate = {
        let book = lock(&rig.unit.shared.book);
        busy();
        book.units[ID].gate.clone()
    };
    {
        let _held = gate.serial.try_lock().unwrap();
        busy();
    }
    {
        let _held = lock(&rig.unit.status);
        busy();
    }
    assert!(rig.mail.is_empty() && rig.unit.calm());
    rig.untouched();
}

#[tokio::test]
async fn reinstalling_before_receipt_or_with_a_queued_gesture_cannot_claim_it() {
    for (from, to) in REPLACEMENTS {
        for queued in [false, true] {
            for switch_to_window in [false, true] {
                let mut rig = Rig::bar(from);
                let original = rig.author.clone();
                let pending = rig.gesture();
                assert_eq!(rig.mail.len(), 1);
                if queued { rig.receive(1).await; }
                let mut next = bar_manifest(to);
                if switch_to_window {
                    next.commands[0].extra.insert("view".into(), json!("dialog"));
                }
                rig.replace(next);
                if !queued { rig.receive(0).await; }
                rig.running();
                rig.unit.pump();
                assert!(pending.await.unwrap_err().is(Failure::PEER_GONE));
                assert!(original.commands().is_empty() && rig.mail.is_empty() && rig.unit.calm());
                rig.untouched();
            }
        }
    }
}

#[tokio::test]
async fn a_trial_cannot_take_a_command_or_route_a_popup() {
    for runtime in [Rust, Node] {
        for view in ["dialog", "result"] {
            for trying in [false, true] {
                let mut rig = Rig::bar(runtime);
                rig.running();
                rig.unit.settings.insert("destination".into(), json!(view));
                let pending = rig.gesture();
                rig.unit.held = Some(Default::default());
                rig.unit.trial = trying.then(|| oneshot::channel().0);
                rig.receive(0).await;
                assert!(pending.await.unwrap_err().is(Failure::NOT_READY));
                rig.untouched();
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn the_mailbox_orders_view_changes_and_the_batch_keeps_the_original_page() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::bar(runtime);
        rig.choose("dialog");
        let window = rig.gesture();
        rig.choose("other");
        let other = rig.gesture();
        rig.choose("result");
        let pressed = Instant::now();
        let page = rig.gesture();
        rig.choose("dialog");
        assert_eq!(rig.mail.len(), 7);
        for queued in [0, 0, 1] {
            rig.apply_choice().await;
            rig.receive(queued).await;
        }
        rig.apply_choice().await;
        advance(Duration::from_secs(4)).await;
        for (response, name) in [(window, "dialog"), (other, "other")] {
            let target = response.await.unwrap().unwrap();
            assert_eq!(target.as_str(), name);
            assert!(target.try_enter(&rig.world.kernel, ID, Point::Window).is_some());
            assert!(target.try_enter(&rig.world.kernel, ID, Point::IslandPage).is_none());
        }
        rig.untouched();
        rig.running();
        rig.unit.pump();
        assert_eq!(rig.author.commands(), [1]);
        assert!(matches!(&lock(&rig.author.0)[..], [Inbound::Command { command, .. }] if command == COMMAND));
        assert_eq!(rig.unit.causes.of(Some(1)).by_user, Some(pressed));
        assert_eq!(rig.unit.user_at, Some(pressed));
        let opened = rig.opened();
        assert_eq!(opened.len(), 1);
        let (kind, target) = &opened[0];
        assert_eq!((*kind, target.as_str()), (Point::IslandPage, "result"));
        assert!(target.try_enter(&rig.world.kernel, ID, *kind).is_some());
        rig.done(1).await;
        assert!(page.await.unwrap().is_none());
        rig.unit.pump();
        assert_eq!((rig.author.commands().len(), rig.opened().len()), (1, 1));
        assert!(rig.mail.is_empty() && rig.unit.calm());
    }
}

#[tokio::test(start_paused = true)]
async fn a_delayed_window_or_page_requires_the_same_package_channel_and_user_time() {
    for (from, to) in REPLACEMENTS {
        for view in ["dialog", "result"] {
            for case in 0..5 {
                let mut rig = Rig::bar(from);
                rig.unit.settings.insert("destination".into(), json!(view));
                let pending = rig.gesture();
                advance(Duration::from_secs(6)).await;
                let (kind, target) = if view == "dialog" {
                    rig.receive(0).await;
                    assert!(!rig.unit.wants_to_run());
                    (Point::Window, pending.await.unwrap().unwrap())
                } else {
                    rig.receive(1).await;
                    rig.running();
                    rig.unit.pump();
                    rig.done(1).await;
                    assert!(pending.await.unwrap().is_none());
                    rig.opened().remove(0)
                };
                assert_eq!(target.as_str(), view);
                assert!(target.try_enter(&rig.world.kernel, ID, kind).is_some());
                let (tx, mailbox) = mpsc::unbounded_channel();
                match case {
                    0 => rig.replace(bar_manifest(to)),
                    1 => lock(&rig.unit.shared.book).units.get_mut(ID).unwrap().tx = tx,
                    2 => lock(&rig.unit.shared.book).roster.plugins.get_mut(ID).unwrap().since += 1,
                    3 => { lock(&rig.unit.shared.book).roster.paused.insert(ID.into()); }
                    _ => {
                        advance(Duration::from_secs(5)).await;
                        assert!(target.action_expired());
                    }
                }
                assert!(target.try_enter(&rig.world.kernel, ID, kind).is_none());
                assert!(rig.mail.is_empty() && mailbox.is_empty());
            }
        }
    }
}
