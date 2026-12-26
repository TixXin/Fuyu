use std::sync::{Arc, atomic::Ordering};

use fuyu_api::{Failure, Frame, Inbound, Outbound, PROTOCOL, Point, Ready, Start, Surface};
use serde_json::value::RawValue;
use tokio::time::{Duration, Instant};

use super::{
    Afresh, After, Ears, Msg, Phase, Queued, Status, Told, Unit, Waiting, not_ready, pace::Pace,
};
use crate::{
    files,
    ledger::Undo,
    lock,
    news::News,
    package::Package,
    paper,
    roster::Why,
    runner::{Ending, Launch, Refusal, Running},
    shared::STATE,
    tapes,
};

const FIRST_LOOK: Frame = Frame {
    width: 360,
    height: 420,
    dark: false,
};
const LAUNCH_AGAIN: [Duration; 4] = [
    Duration::from_millis(200),
    Duration::from_secs(1),
    Duration::from_secs(5),
    Duration::from_secs(30),
];

impl Unit {
    pub(super) fn turn_on(&mut self, package: Arc<Package>, start: bool) {
        if !matches!(self.phase, Phase::Off) {
            return;
        }
        self.settings = package.settings(&self.stored_settings());
        self.package = Some(package);
        self.state = self.stored_state();
        self.faults.clear();
        self.failed_launches = 0;
        self.phase = Phase::Idle;
        self.unopened = true;
        self.show(Status::Idle);
        if start {
            self.launch();
        }
    }

    fn stored_settings(&self) -> std::collections::BTreeMap<String, serde_json::Value> {
        self.shared.settings_of(&self.id).unwrap_or_else(|error| {
            self.shared.trouble(
                Some(&self.id),
                format!("its settings could not be read, so the defaults are used: {error}"),
            );
            std::collections::BTreeMap::new()
        })
    }

    fn stored_state(&self) -> Option<Box<RawValue>> {
        let store = &self.shared.store;
        let path = self.shared.kept(&self.id, STATE);
        let last = paper::last(&path);
        let (broken, error) = match store.read(&path) {
            Ok(None) => return None,
            Ok(Some(bytes)) => match serde_json::from_slice(&bytes) {
                Ok(state) => {
                    store.put(last, bytes);
                    return Some(state);
                }
                Err(error) => (Some(bytes), error.to_string()),
            },
            Err(error) => (None, error.to_string()),
        };
        let before = store.read(&last).ok().flatten();
        let state = before
            .as_deref()
            .and_then(|bytes| serde_json::from_slice::<Box<RawValue>>(bytes).ok());
        let instead = if state.is_some() {
            ", so the one it started with last time is used"
        } else {
            ""
        };
        self.shared.trouble(
            Some(&self.id),
            format!("its saved state could not be read{instead}: {error}"),
        );
        if let Some(bytes) = broken {
            let name = format!("state.broken-{}.json", files::now_ms());
            let aside = files::write(&self.shared.kept(&self.id, &name), &bytes);
            if let (Ok(()), Some(state)) = (aside, &state) {
                store.put(path, state.get().as_bytes().to_vec());
            }
        }
        state
    }

    pub(super) fn launch(&mut self) {
        let Some(package) = self.package.clone() else {
            return;
        };
        let Some(code) = package.code.clone() else {
            return;
        };
        lock(&self.shared.launched).insert(Arc::clone(&self.id), Arc::clone(&package));
        self.run += 1;
        self.unsaved.told = false;
        self.unsaved.too_large = false;
        self.phase = Phase::Launching;
        if self.trial.is_none() {
            self.show(Status::Starting);
        }
        let window = self.shared.limits.fault_window;
        self.faults.retain(|at| at.elapsed() < window);
        let records = self.shared.records.load(Ordering::Relaxed) || !self.faults.is_empty();
        let tapes = self.shared.tapes(&self.id);
        self.tape = records.then(|| tapes::new_run(&tapes));
        let launch = Launch {
            runtime: package.manifest.runtime,
            tape: self.tape.clone(),
            plugin: Arc::clone(&self.id),
            code,
            data: self.shared.data(&self.id),
            memory_mb: package.manifest.memory_mb,
            official: lock(&self.shared.book)
                .roster
                .plugins
                .get(&*self.id)
                .is_some_and(|entry| entry.official),
        };
        let (tx, run) = (self.tx.clone(), self.run);
        let ears = Arc::new(Ears {
            plugin: Arc::clone(&self.id),
            trail: self.shared.trail.clone(),
            tx: tx.clone(),
            run,
        });
        let runner = Arc::clone(&self.shared.runner);
        let task = tokio::spawn(async move {
            let folder = launch.data.clone();
            let own = launch.tape.clone();
            let made = tokio::task::spawn_blocking(move || {
                tapes::tidy(&tapes, own.as_deref());
                std::fs::create_dir_all(folder)
            })
            .await;
            let result = match made {
                Ok(Ok(())) if !runner.available(launch.runtime) => Err(Refusal::MissingRuntime),
                Ok(Ok(())) => runner.launch(launch, ears).await,
                Ok(Err(error)) => Err(Refusal::Failed(format!(
                    "its folder could not be made: {error}"
                ))),
                Err(error) => Err(Refusal::Failed(error.to_string())),
            };
            if let Err(tokio::sync::mpsc::error::SendError(Msg::Launched {
                result: Ok(copy),
                ..
            })) = tx.send(Msg::Launched { run, result })
            {
                copy.stop();
            }
        });
        self.launching = Some(task.abort_handle());
    }

    pub(super) fn launched(&mut self, run: u64, result: Result<Arc<dyn Running>, Refusal>) {
        if run != self.run || !matches!(self.phase, Phase::Launching) {
            if let Ok(copy) = result {
                copy.stop();
            }
            return;
        }
        self.launching = None;
        match result {
            Ok(copy) => {
                self.copy = Some(copy);
                self.phase = Phase::Starting {
                    by: Instant::now() + self.shared.limits.start,
                };
                let id = self.number();
                self.waiting.insert(id, Waiting::Start);
                self.language.clone_from(&lock(&self.shared.locale));
                self.reword = None;
                let start = Start {
                    id,
                    protocol: PROTOCOL,
                    system: std::env::consts::OS.into(),
                    settings: self.settings.clone(),
                    state: self.state.clone(),
                    memory: self.memory.clone(),
                    locale: self.language.clone(),
                    utc_offset_min: (self.shared.utc_offset_min)(),
                    data_dir: self
                        .shared
                        .data(&self.id)
                        .to_string_lossy()
                        .replace('\\', "/"),
                };
                self.say_first(&Inbound::Start(Box::new(start)));
            }
            Err(Refusal::Later { why, room }) => {
                let why = format!("an old copy has not gone away yet ({why:?})");
                if self.give_up_trial(&why) {
                    return;
                }
                self.phase = Phase::Pausing { until: None };
                self.show(Status::Waiting { why });
                let (tx, run) = (self.tx.clone(), self.run);
                tokio::spawn(async move {
                    room.await;
                    let _ = tx.send(Msg::Room { run });
                });
            }
            Err(Refusal::MissingRuntime) => self.unavailable(Status::NODE_UNAVAILABLE),
            Err(Refusal::Suspended(why)) => self.unavailable(&why),
            Err(Refusal::Failed(why)) => {
                if self.give_up_trial(&why) {
                    return;
                }
                self.launch_later(why);
            }
        }
    }

    fn launch_later(&mut self, why: String) {
        let wait = LAUNCH_AGAIN[self.failed_launches.min(LAUNCH_AGAIN.len() - 1)];
        self.failed_launches = self.failed_launches.saturating_add(1);
        if self.failed_launches == LAUNCH_AGAIN.len() {
            self.shared.hub.let_go(&self.id);
        }
        self.phase = Phase::Pausing {
            until: Some(Instant::now() + wait),
        };
        self.shared
            .trouble(Some(&self.id), format!("it could not be started: {why}"));
        self.show(Status::Waiting { why });
    }

    pub(super) fn room(&mut self, run: u64) {
        if run == self.run && matches!(self.phase, Phase::Pausing { until: None }) {
            self.launch();
        }
    }

    pub(super) fn started(&mut self, result: Result<Box<RawValue>, Failure>) {
        if !matches!(self.phase, Phase::Starting { .. }) {
            return;
        }
        let ready = result.and_then(|body| fuyu_api::decode::<Ready>(body.get().as_bytes()));
        let missing = |ready: &Ready| {
            let provides = self
                .package
                .iter()
                .flat_map(|package| &package.manifest.provides);
            provides
                .filter(|name| !ready.serves.contains(name))
                .cloned()
                .collect::<Vec<_>>()
        };
        let trouble = match &ready {
            Err(failure) => Some(format!("it did not start: {failure}")),
            Ok(ready) => {
                let missing = missing(ready);
                (!missing.is_empty())
                    .then(|| format!("it says it provides {} but does not", missing.join(", ")))
            }
        };
        if let Some(trouble) = trouble {
            return self.fault(trouble);
        }
        self.failed_launches = 0;
        self.phase = Phase::Running;
        self.busy_at = Instant::now();
        self.news = true;
        for surface in self.visible.clone() {
            self.say(&Inbound::Visible {
                surface: surface.clone(),
                visible: true,
            });
            if self.trial.is_none() {
                self.shared.tell(News::Changed {
                    plugin: Arc::clone(&self.id),
                    surface,
                    list: None,
                });
            }
        }
        if self.trial.is_none() {
            return self.settled();
        }
        for surface in self.pages() {
            let id = self.number();
            self.waiting.insert(id, Waiting::FirstLook);
            self.say(&Inbound::Render {
                id,
                surface,
                frame: FIRST_LOOK,
            });
        }
        if self.still_looking() {
            self.look_by = Some(Instant::now() + self.shared.limits.ask);
        } else {
            self.trial_passed();
        }
    }

    fn pages(&self) -> Vec<Surface> {
        let points = self.package.iter().flat_map(|now| &now.manifest.points);
        let pages = points.filter(|entry| entry.kind == Point::IslandPage);
        pages.map(|entry| Surface::page(&entry.id)).collect()
    }

    pub(super) fn still_looking(&self) -> bool {
        let mut waiting = self.waiting.values();
        waiting.any(|waiting| matches!(waiting, Waiting::FirstLook))
    }

    fn settled(&mut self) {
        self.shared.hub.drop_parked(&self.id);
        if std::mem::take(&mut self.crashed) {
            self.clear_board(self.run, &|_| false);
        }
        self.show(Status::Running);
        self.tell_saved();
    }

    fn clear_board(&self, run: u64, keep: &dyn Fn(&Surface) -> bool) {
        for surface in self.shared.board.drop_older(&self.id, run, keep) {
            self.shared.tell(News::Placed {
                plugin: Arc::clone(&self.id),
                surface,
            });
        }
    }

    fn shows_it_already(&self, message: &Outbound) -> bool {
        matches!(message, Outbound::Put { surface, content }
            if self.shared.board.still(&self.id, surface, content, self.run))
    }

    fn declared_banners(&self) -> Vec<String> {
        let points = self.package.iter().flat_map(|now| &now.manifest.points);
        let banners = points.filter(|entry| entry.kind == Point::Banner);
        banners.map(|entry| entry.id.clone()).collect()
    }

    pub(super) fn trial_passed(&mut self) {
        self.look_by = None;
        if let Some(done) = self.trial.take() {
            let _ = done.send(Ok(()));
        }
    }

    pub(super) fn give_up_trial(&mut self, why: &str) -> bool {
        let trying = self.trial.is_some() || self.held.is_some();
        if trying {
            self.end_run(false);
            self.phase = Phase::Resting;
            if let Some(done) = self.trial.take() {
                let _ = done.send(Err(why.to_owned()));
            }
        }
        trying
    }

    pub(super) fn fell(&mut self, ending: Ending) {
        match ending {
            Ending::Fault { fault, detail } => self.fault(format!("{fault:?}: {detail}")),
            Ending::ProcessLost {
                running: true,
                alone: true,
            } => self.fault("it brought its process down".into()),
            Ending::ProcessLost { running, .. } => {
                if self.give_up_trial("its process went away") {
                    return;
                }
                self.crashed = true;
                if matches!(self.phase, Phase::Launching | Phase::Starting { .. }) {
                    self.end_run(true);
                    return self.launch_later("its process went away before it was up".into());
                }
                self.log("its process went away; starting it again");
                self.again(None, running);
            }
        }
    }

    pub(super) fn fault(&mut self, detail: String) {
        self.log(format!("stopped: {detail}"));
        if let Some(tape) = self.tape.take() {
            tapes::keep(&tape);
        }
        if self.give_up_trial(&detail) {
            return;
        }
        let limits = &self.shared.limits;
        let (window, most) = (limits.fault_window, limits.faults);
        self.faults.retain(|at| at.elapsed() < window);
        self.faults.push_back(Instant::now());
        self.crashed = true;
        if self.faults.len() < most {
            let wait = (self.faults.len() > 1).then(|| Duration::from_secs(1));
            return self.again(wait, true);
        }
        let why = Why::Faults { detail };
        let saved = lock(&self.shared.book).roster.change(|roster| {
            roster.turn_off(&self.id, why.clone());
        });
        if let Err(error) = saved {
            self.shared.trouble(
                Some(&self.id),
                format!("it is off, but that could not be written down: {error}"),
            );
        }
        self.end_run(true);
        let then = std::mem::replace(&mut self.phase, Phase::Off);
        self.off(Some(why));
        self.shared.holder_changed();
        if let Phase::Stopping { then, .. } = then {
            self.after_off(then);
        }
    }

    fn after_off(&mut self, then: After) {
        match then {
            After::Idle | After::Afresh => {}
            After::Off { done, .. } => drop(done.send(())),
            After::Rest { done } => drop(done.send(self.state.clone())),
        }
    }

    fn again(&mut self, wait: Option<Duration>, by_itself: bool) {
        self.end_run(by_itself);
        if let Phase::Stopping { .. } = self.phase {
            return self.stopped();
        }
        match wait {
            None => self.launch(),
            Some(wait) => {
                self.phase = Phase::Pausing {
                    until: Some(Instant::now() + wait),
                };
                self.show(Status::Starting);
            }
        }
    }

    pub(super) fn end_run(&mut self, by_itself: bool) {
        self.run += 1;
        if let Some(task) = self.launching.take() {
            task.abort();
        }
        self.next = 0;
        if let Some(copy) = self.copy.take() {
            copy.stop();
        }
        for (_, call) in self.outgoing.drain() {
            call.abort();
        }
        if let Some(turn) = self.turn.take()
            && by_itself
        {
            self.shared.hub.crashed_on(&self.id, &turn.events);
        }
        let failed = lock(&self.shared.systems).run_ended(&self.id);
        for trouble in failed {
            self.shared.trouble(Some(&self.id), trouble);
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
            if let Waiting::Call { reply, .. } | Waiting::Ask(reply) = waiting {
                let _ = reply.send(Err(Failure::new(
                    Failure::PEER_GONE,
                    format!("{} stopped before it answered", self.id),
                )));
            }
        }
        self.queue
            .retain(|queued| !matches!(queued, Queued::Raw(_)));
    }

    pub(super) fn turn_off(&mut self, why: Option<Why>, done: Told<()>) {
        if let Some((_, rest)) = self.rest.take() {
            let _ = rest.send(self.state.clone());
        }
        match std::mem::replace(&mut self.phase, Phase::Off) {
            Phase::Running if self.held.is_none() => self.stop(After::Off { why, done }),
            Phase::Stopping { by, then } => {
                self.after_off(then);
                self.phase = Phase::Stopping {
                    by,
                    then: After::Off { why, done },
                };
            }
            _ => {
                self.end_run(false);
                self.off(why);
                let _ = done.send(());
            }
        }
    }

    pub(super) fn off(&mut self, why: Option<Why>) {
        self.phase = Phase::Off;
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
        let failed = lock(&self.shared.systems).release(&self.id);
        for trouble in failed {
            self.shared.trouble(Some(&self.id), trouble);
        }
        let undo = Undo::after(why.as_ref());
        self.shared.put_back_soon(&self.id, undo);
        self.show(Status::Off { why });
    }

    pub(super) fn stop(&mut self, then: After) {
        self.phase = Phase::Stopping {
            by: Instant::now() + self.shared.limits.stop,
            then,
        };
        let id = self.number();
        self.waiting.insert(id, Waiting::Stop);
        self.say(&Inbound::Stop { id });
    }

    pub(super) fn stopped_with(&mut self, result: Result<Box<RawValue>, Failure>) {
        match result {
            Ok(state) if state.get() != "null" => self.keep_state(state),
            Ok(_) => {}
            Err(failure) => self.log(format!("it could not hand over its state: {failure}")),
        }
        self.end_run(false);
        self.stopped();
    }

    fn stopped(&mut self) {
        let Phase::Stopping { then, .. } = std::mem::replace(&mut self.phase, Phase::Idle) else {
            return;
        };
        match then {
            After::Idle => {
                self.unopened = false;
                self.show(Status::Idle);
                let rewords = self.reword.is_some() && self.shared.board.holds(&self.id);
                if self.has_news() || self.wants_to_run() || rewords {
                    self.launch();
                }
            }
            After::Afresh => self.launch(),
            After::Off { why, done } => {
                self.off(why);
                let _ = done.send(());
            }
            After::Rest { done } => {
                self.phase = Phase::Resting;
                let _ = done.send(self.state.clone());
            }
        }
    }

    pub(super) fn reword(&mut self) {
        if self.language == *lock(&self.shared.locale) {
            self.reword = None;
            return;
        }
        match self.phase {
            Phase::Idle if self.shared.board.holds(&self.id) => self.launch(),
            Phase::Running | Phase::Starting { .. } | Phase::Stopping { .. } => {
                self.reword = Some(Instant::now() + self.shared.limits.update_wait);
            }
            _ => {}
        }
    }

    pub(super) fn wants_to_run(&self) -> bool {
        !self.visible.is_empty()
            || self
                .queue
                .iter()
                .any(|queued| !matches!(queued, Queued::Raw(_)))
    }

    pub(super) fn rest(&mut self, patience: Option<Duration>, done: Told<Option<Box<RawValue>>>) {
        self.rest = Some((patience.map(|patience| Instant::now() + patience), done));
    }

    fn try_to_rest(&mut self) {
        let Some((by, _)) = &self.rest else { return };
        let late = by.is_some_and(|by| by <= Instant::now());
        let still = matches!(
            self.phase,
            Phase::Idle | Phase::Pausing { .. } | Phase::Off | Phase::Resting
        );
        let running = matches!(self.phase, Phase::Running) && (late || self.calm());
        let cut = late && matches!(self.phase, Phase::Starting { .. } | Phase::Launching);
        if !(still || running || cut) {
            return;
        }
        let Some((_, done)) = self.rest.take() else {
            return;
        };
        if matches!(self.phase, Phase::Off) {
            let _ = done.send(self.state.clone());
            return;
        }
        if !self.closing {
            self.show(Status::Updating);
        }
        if still || cut {
            self.end_run(false);
            self.phase = Phase::Resting;
            let _ = done.send(self.state.clone());
        } else {
            self.stop(After::Rest { done });
        }
    }

    pub(super) fn try_out(
        &mut self,
        package: Arc<Package>,
        state: Option<Box<RawValue>>,
        forgets: bool,
        done: Told<Result<(), String>>,
    ) {
        if !matches!(self.phase, Phase::Resting) {
            let _ = done.send(Err("it is not at rest".into()));
            return;
        }
        self.settings = package.settings(&self.stored_settings());
        let runs = package.code.is_some();
        self.package = Some(package);
        self.state = state;
        self.memory_before = Some(self.memory.clone());
        if forgets {
            self.remember(None);
        }
        if !runs {
            self.held = Some(Vec::new());
            let _ = done.send(Ok(()));
            return;
        }
        self.trial = Some(done);
        self.held = Some(Vec::new());
        self.launch();
    }

    pub(super) fn accept(&mut self, done: Told<bool>) {
        let Some(held) = self.held.take() else {
            let _ = done.send(false);
            return;
        };
        self.memory_before = None;
        self.faults.clear();
        if self.copy.is_none() {
            self.phase = Phase::Idle;
            self.show(Status::Idle);
        } else {
            if let Some(state) = self.state.clone() {
                self.keep_state(state);
            }
            for message in held {
                if !self.shows_it_already(&message) {
                    self.obey(message);
                }
            }
            let declared = self.declared_banners();
            self.clear_board(self.run, &|surface| {
                surface.point == Point::Banner && declared.contains(&surface.id)
            });
            self.settled();
            for surface in self.visible.clone() {
                self.shared.tell(News::Changed {
                    plugin: Arc::clone(&self.id),
                    surface,
                    list: None,
                });
            }
            self.tell_saved();
        }
        let _ = done.send(true);
    }

    pub(super) fn go_back(
        &mut self,
        package: Arc<Package>,
        state: Option<Box<RawValue>>,
        done: Told<()>,
    ) {
        self.trial = None;
        self.end_run(false);
        self.settings = package.settings(&self.stored_settings());
        self.package = Some(package);
        self.state = state;
        if let Some(memory) = self.memory_before.take() {
            self.remember(memory);
        }
        self.phase = Phase::Idle;
        if self.package.as_ref().is_some_and(|now| now.code.is_none()) {
            self.show(Status::Idle);
        }
        self.launch();
        let _ = done.send(());
    }

    pub(super) fn quit(&mut self) {
        self.end_run(false);
    }

    pub(super) fn tick(&mut self) {
        let now = Instant::now();
        self.refuse_late(now);
        self.speed_up(now);
        self.try_to_rest();
        if self.look_by.is_some_and(|by| by <= now) {
            return self.fault("its pages were not drawn in time".into());
        }
        match &self.phase {
            Phase::Pausing { until: Some(until) } if *until <= now => self.launch(),
            Phase::Starting { by } if *by <= now => {
                self.fault("it did not finish starting in time".into())
            }
            Phase::Stopping { by, .. } if *by <= now => {
                self.log("it did not stop in time");
                self.end_run(false);
                self.stopped();
            }
            Phase::Running
                if self.open() && self.reword.is_some_and(|by| by <= now || self.calm()) =>
            {
                self.reword = None;
                self.log("it is started afresh in another language");
                self.stop(After::Afresh);
            }
            Phase::Running
                if self.afresh == Afresh::Wanted
                    && self.open()
                    && self.calm()
                    && self.visible.is_empty() =>
            {
                self.afresh = Afresh::Done;
                self.log("it asked to be started afresh");
                self.stop(After::Afresh);
            }
            Phase::Running
                if self.open()
                    && self.calm()
                    && self.visible.is_empty()
                    && self.rests_at() <= now =>
            {
                self.stop(After::Idle);
            }
            Phase::Idle if self.wants_to_run() => self.launch(),
            _ => {}
        }
    }

    fn refuse_late(&mut self, now: Instant) {
        if self.open() {
            return;
        }
        let wait = self.shared.limits.wait_for_start;
        for queued in std::mem::take(&mut self.queue) {
            if queued.since().is_some_and(|since| since + wait <= now) {
                queued.refuse(&not_ready(&self.id, "is not up yet"));
            } else {
                self.queue.push_back(queued);
            }
        }
    }
}

impl Queued {
    fn refuse(self, failure: &Failure) {
        match self {
            Self::Call(incoming) => drop(incoming.reply.send(Err(failure.clone()))),
            Self::Ask(ask) => drop(ask.reply.send(Err(failure.clone()))),
            Self::User(..) | Self::Raw(_) => {}
        }
    }
}
