use std::sync::{Arc, atomic::Ordering};

use tokio::sync::mpsc::UnboundedSender;

use super::{Ears, Launch, Msg, Package, Phase, Refusal, Status, Unit};
use crate::{
    InstallError, Runner, Running, Why,
    copy::Run,
    lock,
    shared::{Book, Shared},
};

enum Blocked {
    Replaced,
    Off(Why),
    Updating,
    MissingRuntime,
    Closing,
}

fn check(
    shared: &Shared,
    book: &Book,
    id: &str,
    tx: &UnboundedSender<Msg>,
    package: &Arc<Package>,
    run: u64,
) -> Result<(), Blocked> {
    let entry = book.roster.plugins.get(id).ok_or(Blocked::Replaced)?;
    let unit = book.units.get(id).ok_or(Blocked::Replaced)?;
    if tx.is_closed()
        || !unit.tx.same_channel(tx)
        || !book.packages.get(id).is_some_and(|now| Arc::ptr_eq(now, package))
        || package.manifest.runtime != entry.runtime
        || package.manifest.version != entry.version
        || package.folder != shared.packages().join(&entry.folder)
        || lock(&shared.launched).get(id).is_some_and(|active| !active.matches(&unit.status, run, package))
    {
        return Err(Blocked::Replaced);
    }
    if shared.closing.load(Ordering::SeqCst) {
        return Err(Blocked::Closing);
    }
    if let Some(why) = &entry.off {
        return Err(Blocked::Off(why.clone()));
    }
    if book.roster.paused.contains(id)
        || book.hunting.now().is_some_and(|hunt| hunt.paused.iter().any(|paused| paused == id))
    {
        return Err(Blocked::Off(Why::Paused));
    }
    if entry.updating.is_some() {
        return Err(Blocked::Updating);
    }
    if book.roster.missing_runtime.contains(id) {
        return Err(Blocked::MissingRuntime);
    }
    Ok(())
}

impl Unit {
    pub(super) async fn process_lost(&mut self, running: bool) {
        if self.give_up_trial(InstallError::Failed("its process went away".into())).await {
            return;
        }
        self.crashed = true;
        self.recovering_loss = true;
        if matches!(self.phase, Phase::Launching | Phase::Starting { .. }) {
            self.end_run(true).await;
            if self.finish_pending_rest() || !self.may_resume() {
                return;
            }
            return self.launch_later("its process went away before it was up".into());
        }
        self.log("its process went away; starting it again");
        self.again(None, running).await;
    }

    pub(super) fn finish_pending_rest(&mut self) -> bool {
        let closing = self.is_closing();
        if !closing && self.rest.is_none() {
            return false;
        }
        self.phase = Phase::Resting;
        if let Some((_, done)) = self.rest.take() {
            if !closing {
                self.show(Status::Updating);
            }
            let _ = done.send(self.state.clone());
        }
        true
    }

    pub(super) fn recovery(&self) -> Option<Arc<Shared>> {
        let retrying = self.recovering_loss || matches!(self.phase, Phase::Pausing { .. } | Phase::Launching);
        (self.crashed && self.trial.is_none() && (retrying || !self.faults.is_empty()))
            .then(|| Arc::clone(&self.shared))
    }

    fn block_recovery(&mut self, blocked: Blocked) {
        if let Some(package) = &self.package {
            let mut launched = lock(&self.shared.launched);
            if launched.get(&self.id).is_some_and(|run| run.matches(&self.status, self.run, package)) {
                launched.remove(&self.id);
            }
        }
        self.phase = match blocked {
            Blocked::Updating | Blocked::Closing => Phase::Resting,
            _ => Phase::Off,
        };
        match blocked {
            Blocked::Replaced | Blocked::Closing => {}
            Blocked::Off(why) => self.show(Status::Off { why: Some(why) }),
            Blocked::Updating => self.show(Status::Updating),
            Blocked::MissingRuntime => self.show(Status::Broken { why: Status::NODE_UNAVAILABLE.into() }),
        }
    }

    pub(super) fn may_resume(&mut self) -> bool {
        let Some(shared) = self.recovery() else { return true };
        let result = self.package.as_ref().ok_or(Blocked::Replaced).and_then(|package| {
            check(&shared, &lock(&shared.book), &self.id, &self.tx, package, self.run)
        });
        if let Err(blocked) = result {
            self.block_recovery(blocked);
            return false;
        }
        true
    }

    pub(super) fn register_run(
        &mut self,
        package: &Arc<Package>,
        recovery: Option<&Shared>,
    ) -> Option<Arc<Run>> {
        let book = recovery.map(|shared| lock(&shared.book));
        if let Some(current) = &book
            && let Err(blocked) = check(&self.shared, current, &self.id, &self.tx, package, self.run)
        {
            drop(book);
            self.block_recovery(blocked);
            return None;
        }
        self.run += 1;
        let active = Arc::new(Run::new(Arc::clone(package), &self.status, self.run));
        lock(&self.shared.launched).insert(Arc::clone(&self.id), Arc::clone(&active));
        Some(active)
    }

    pub(super) async fn resume_after_cleanup(&mut self) {
        if !self.may_resume() {
            return;
        }
        let result = self.shared.finish_cleanup(&self.id).await;
        if !self.may_resume() {
            return;
        }
        match result {
            Ok(_) => self.launch(),
            Err(error) => self.launch_later(error),
        }
    }
}

pub(super) async fn dispatch(
    recovery: Option<&Shared>,
    runner: &dyn Runner,
    launch: Launch,
    ears: Arc<Ears>,
    active: &Arc<Run>,
) -> Result<Arc<dyn Running>, Refusal> {
    let request = {
        let book = recovery.map(|shared| lock(&shared.book));
        if let (Some(shared), Some(book)) = (recovery, &book)
            && (check(shared, book, &launch.plugin, &ears.tx, &active.package, ears.run).is_err()
                || !lock(&shared.launched).get(&launch.plugin).is_some_and(|now| Arc::ptr_eq(now, active)))
        {
            return Err(Refusal::Failed("launch cancelled".into()));
        }
        runner.launch(launch, ears)
    };
    request.await
}

#[cfg(test)]
mod tests;
