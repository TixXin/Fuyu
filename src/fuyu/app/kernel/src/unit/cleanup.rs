use std::sync::atomic::Ordering;

use fuyu_api::Failure;
use tokio::time::{Duration, Instant};

use super::{Afresh, After, Phase, Queued, Status, Told, Unit, Waiting, not_ready, pace::Pace};
use crate::{ledger::Undo, lock, roster::Why};

impl Unit {
    pub(super) async fn end_run(&mut self, by_itself: bool) {
        if let Some(package) = &self.package {
            let mut launched = lock(&self.shared.launched);
            if launched.get(&self.id).is_some_and(|run| run.matches(&self.status, self.run, package))
                && let Some(run) = launched.remove(&self.id)
            {
                drop(launched);
                self.shared.board.end_line_run(&run);
            }
        }
        self.run += 1;
        self.next = 0;
        if let Some(beginning) = self.beginning.take() {
            let _ = beginning.cancel.send(());
            self.copy = beginning.task.await.ok().and_then(Result::ok);
        }
        let copy = self.copy.take();
        if let Some(copy) = &copy {
            copy.stop();
        }
        let calls = std::mem::take(&mut self.outgoing);
        for call in calls.values() {
            call.abort();
        }
        if let Some(turn) = self.turn.take()
            && by_itself
        {
            self.shared.hub.crashed_on(&self.id, &turn.events);
        }
        self.shared.hub.park(&self.id);
        self.watches.clear();
        self.causes.clear();
        self.held = None;
        self.look_by = None;
        if self.afresh == Afresh::Wanted {
            self.afresh = Afresh::Unasked;
        }
        for (_, waiting) in self.waiting.drain() {
            if let Waiting::Call { reply, .. } | Waiting::Ask { reply, .. } = waiting {
                let _ = reply.send(Err(Failure::new(
                    Failure::PEER_GONE,
                    format!("{} stopped before it answered", self.id),
                )));
            }
        }
        self.queue
            .retain(|queued| !matches!(queued, Queued::Raw(_) | Queued::CheckedDrive(_) | Queued::LineExpired(_) | Queued::BannerNotice(_)));
        if let Some(copy) = copy {
            copy.stopped().await;
            self.shared.runner.wait_stopped(&self.id).await;
            let cancelled = async {
                for call in calls.into_values() {
                    let _ = call.await;
                }
            };
            if tokio::time::timeout(self.shared.limits.stop, cancelled).await.is_err() {
                self.shared.trouble(Some(&self.id), "cancelling calls timed out");
            }
            self.shared.run_ended(&self.id).await;
        }
        if let Some(done) = self.trial.take() {
            let error = crate::InstallError::Failed("the trial was interrupted".into());
            let _ = done.send(Err(error));
        }
    }

    pub(super) async fn turn_off(&mut self, why: Option<Why>, done: Told<Result<(), String>>) {
        match std::mem::replace(&mut self.phase, Phase::Off) {
            Phase::Running if self.held.is_none() => self.stop(After::Off { why, done }),
            Phase::Stopping { by, then } => {
                match then {
                    After::Rest { done } => self.rest(Some(Duration::ZERO), done),
                    After::Off { done, .. } => {
                        let _ = done.send(Err("another stop was requested".into()));
                    }
                    After::Idle | After::Afresh => {}
                }
                self.phase = Phase::Stopping {
                    by,
                    then: After::Off { why, done },
                };
            }
            _ => {
                self.end_run(false).await;
                let result = self.off(why).await;
                let _ = done.send(result);
            }
        }
    }

    pub(super) async fn off(&mut self, why: Option<Why>) -> Result<(), String> {
        self.phase = Phase::Off;
        lock(&self.shared.book).expire_key_edits(self.package.as_ref(), &self.tx, &self.status);
        self.shared.hub.leave(&self.id);
        self.memory = None;
        self.memory_before = None;
        self.pace = Pace::new(Instant::now());
        self.slowed.store(false, Ordering::Relaxed);
        self.visible.clear();
        for queued in std::mem::take(&mut self.queue) {
            queued.refuse(&not_ready(&self.id, "is off"));
        }
        self.clear_board(u64::MAX, &|_| false);
        self.finish_line_refresh();
        self.shared.record_hunt_stop(&self.id, &self.tx, why.as_ref());
        let result = self.release(why.clone()).await;
        self.shared.put_back_soon(&self.id, Undo::after(why.as_ref()));
        result
    }

    pub(super) async fn release(&mut self, why: Option<Why>) -> Result<(), String> {
        self.retry = None;
        let mut steps = self.releases.take()
            .unwrap_or_else(|| lock(&self.shared.systems).releases());
        let result = self.shared.clean(&self.id, &mut steps).await;
        if !steps.is_empty() {
            self.retry = Some((Instant::now() + Duration::from_secs(1), why.clone()));
        }
        self.releases = Some(steps);
        match &result {
            Ok(()) => {
                let paused = matches!(why, Some(Why::Paused));
                self.show(Status::Off { why });
                if paused {
                    self.shared.hunt_released(&self.id, &self.tx);
                }
            }
            Err(error) => {
                lock(&self.shared.book).roster.suspended.remove(&*self.id);
                self.show(Status::Broken { why: error.clone() });
            }
        }
        lock(&self.shared.book).expire_key_edits(self.package.as_ref(), &self.tx, &self.status);
        result
    }
}
