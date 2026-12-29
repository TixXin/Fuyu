use std::sync::Arc;

use super::{After, Phase, Unit};
use crate::{lock, roster::Why};

impl Unit {
    fn fault_stop_reason(&self, detail: String) -> Option<Why> {
        let mut book = lock(&self.shared.book);
        let id = &*self.id;
        if !book.units.get(id)?.tx.same_channel(&self.tx)
            || !Arc::ptr_eq(book.packages.get(id)?, self.package.as_ref()?)
        {
            return None;
        }
        if let Some(why) = &book.roster.plugins.get(id)?.off {
            return Some(why.clone());
        }
        let hunted = book.hunting.now().is_some_and(|hunt| hunt.paused.iter().any(|paused| paused == id));
        if book.roster.paused.contains(id) || hunted {
            return Some(Why::Paused);
        }
        let why = Why::Faults { detail };
        let saved = book.roster.change(|roster| roster.turn_off(id, why.clone()));
        drop(book);
        if let Err(error) = saved {
            self.shared.trouble(
                Some(&self.id),
                format!("it is off, but that could not be written down: {error}"),
            );
        }
        Some(why)
    }

    pub(super) async fn stop_after_faults(&mut self, detail: String) {
        let Some(why) = self.fault_stop_reason(detail) else { return };
        self.end_run(true).await;
        let phase = std::mem::replace(&mut self.phase, Phase::Off);
        let result = self.off(Some(why)).await;
        self.shared.holder_changed();
        let Phase::Stopping { then, .. } = phase else { return };
        match then {
            After::Idle | After::Afresh => {}
            After::Off { done, .. } => drop(done.send(result)),
            After::Rest { done } => drop(done.send(self.state.clone())),
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::{fs, sync::Arc};

    use tokio::{
        sync::mpsc,
        time::{Instant, timeout},
    };

    use crate::{
        Status, SwitchAction, SwitchOutcome, SwitchReason, SwitchSnapshot, Why,
        fake::{World, crash, quiet},
        lock,
        shared::UnitHandle,
        unit::{Msg, Phase, Unit, UnitSeed},
    };

    const ID: &str = "@sample/clock";

    pub(in crate::unit::phase) fn controlled(world: &World, id: &str) -> (Unit, mpsc::UnboundedReceiver<Msg>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let seed = UnitSeed {
            id: id.into(),
            shared: world.kernel.0.clone(),
            status: Arc::new(std::sync::Mutex::new(Status::Off { why: None })),
            slowed: Arc::default(),
            tx,
        };
        let unit = Unit::new(&seed);
        let handle = UnitHandle {
            tx: seed.tx,
            status: seed.status,
            slowed: seed.slowed,
            gate: Arc::default(),
            task: Arc::default(),
        };
        lock(&seed.shared.book).units.insert(seed.id, handle);
        (unit, rx)
    }

    async fn running() -> (World, Unit, mpsc::UnboundedReceiver<Msg>) {
        let world = World::new();
        let (mut unit, mut rx) = controlled(&world, ID);
        world.fakes.script("quiet", quiet);
        world.install(ID, "quiet", "").await;
        let Msg::On { package, .. } = rx.try_recv().unwrap() else { panic!() };
        unit.package = Some(package);
        unit.run = 5;
        unit.phase = Phase::Running;
        unit.show(Status::Running);
        unit.faults.extend([Instant::now(); 2]);
        (world, unit, rx)
    }

    fn snapshot(world: &World) -> SwitchSnapshot {
        world.kernel.plugins_with_switches().pop().unwrap().1
    }

    #[tokio::test(start_paused = true)]
    async fn a_committed_disable_survives_a_fault_before_off_during_stop_or_after_the_run() {
        enum Arrival {
            BeforeOff,
            Stopping,
            AfterRun,
        }
        for arrival in [Arrival::BeforeOff, Arrival::Stopping, Arrival::AfterRun] {
            let (world, mut unit, mut rx) = running().await;
            let before = snapshot(&world);
            assert!(before.saved_on() && !before.can_retry());
            let disable = world.kernel.apply_plugin_switch(&before, SwitchAction::Disable);
            let stopped = Status::Off { why: Some(Why::User) };
            let deliver = async {
                let off = timeout(unit.shared.limits.ask, rx.recv()).await.unwrap().unwrap();
                assert!(matches!(off, Msg::Off { why: Some(Why::User), .. }));
                assert_eq!(world.kernel.status(ID), Some(Status::Running));
                assert_eq!(snapshot(&world).off(), Some(SwitchReason::User));
                let path = world.inside("roster.json");
                let mut saved = fs::read(&path).unwrap();
                saved.push(b'\n');
                fs::write(&path, &saved).unwrap();
                let ended = Msg::Ended { run: unit.run, ending: crash().unwrap_err() };
                match arrival {
                    Arrival::BeforeOff => {
                        unit.hear(ended).await;
                        assert_eq!(world.kernel.status(ID), Some(stopped.clone()));
                        unit.hear(off).await;
                    }
                    Arrival::Stopping | Arrival::AfterRun => {
                        unit.hear(off).await;
                        assert!(matches!(unit.phase, Phase::Stopping { .. }));
                        if matches!(arrival, Arrival::AfterRun) {
                            unit.stopped_with(Ok(fuyu_api::raw(&()).unwrap())).await;
                        }
                        unit.hear(ended).await;
                    }
                }
                assert_eq!(fs::read(path).unwrap(), saved);
                assert_eq!(world.trouble("boom"), !matches!(arrival, Arrival::AfterRun));
            };
            let (receipt, ()) = tokio::join!(disable, deliver);
            assert_eq!(receipt, Ok(SwitchOutcome::Disabled));
            assert_eq!(world.kernel.status(ID), Some(stopped.clone()));
            assert!(!snapshot(&world).can_retry());
            drop(rx);
            drop(unit);
            let world = world.again().await;
            assert_eq!(world.kernel.status(ID), Some(stopped));
            assert_eq!(snapshot(&world).off(), Some(SwitchReason::User));
            assert!(!snapshot(&world).can_retry());
            assert_eq!(world.heard(ID, "\"start\""), 0);
            world.kernel.close().await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_replaced_package_or_unit_does_not_inherit_the_old_fault() {
        for replace_package in [true, false] {
            let (world, mut unit, rx) = running().await;
            let before = snapshot(&world);
            let path = world.inside("roster.json");
            let saved = fs::read(&path).unwrap();
            let (tx, replacement) = mpsc::unbounded_channel();
            {
                let mut book = lock(&unit.shared.book);
                if replace_package {
                    let same_version = Arc::new((*book.packages[ID]).clone());
                    book.packages.insert(unit.id.clone(), same_version);
                } else {
                    book.units.get_mut(ID).unwrap().tx = tx;
                }
            }
            assert!(!snapshot(&world).same_installation(&before));
            unit.hear(Msg::Ended { run: unit.run, ending: crash().unwrap_err() }).await;
            assert_eq!(world.kernel.status(ID), Some(Status::Running));
            assert_eq!(fs::read(path).unwrap(), saved);
            assert!(snapshot(&world).saved_on() && !snapshot(&world).can_retry());
            drop((rx, replacement, unit));
            let world = world.again().await;
            world.up(ID).await;
            assert!(snapshot(&world).saved_on() && !snapshot(&world).can_retry());
            world.kernel.close().await;
        }
    }
}
