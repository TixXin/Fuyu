use std::sync::{Arc, atomic::Ordering};

use fuyu_api::{Failure, Frame, Inbound, Outbound, Point, Ready, Start, Surface};
use serde_json::value::RawValue;
use tokio::time::{Duration, Instant};

use super::{
    Afresh, After, Beginning, Ears, Msg, Phase, Queued, Status, Told, Unit, Waiting, not_ready,
};
use crate::{
    InstallError, files,
    lock,
    news::News,
    package::Package,
    paper,
    roster::Why,
    runner::{Ending, Launch, Refusal},
    shared::STATE,
    tapes,
};

const FIRST_LOOK: Frame = Frame::new(360, 420, false);
const LAUNCH_AGAIN: [Duration; 4] = [
    Duration::from_millis(200),
    Duration::from_secs(1),
    Duration::from_secs(5),
    Duration::from_secs(30),
];

impl Unit {
    pub(super) fn turn_on(&mut self, package: Arc<Package>, start: bool) {
        if !matches!(self.phase, Phase::Off) || self.retry.is_some() {
            return;
        }
        self.settings = package.settings(&self.stored_settings());
        self.package = Some(package);
        self.state = self.stored_state();
        self.faults.clear();
        self.releases = None;
        self.retry = None;
        self.failed_launches = 0;
        self.phase = Phase::Idle;
        self.unopened = true;
        if start && self.package.as_ref().is_some_and(|p| p.code.is_some()) {
            self.launch();
        } else {
            self.show(Status::Idle);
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
        if self.is_closing() {
            return;
        }
        if lock(&self.shared.systems).pending(&self.id) {
            self.phase = Phase::Pausing { until: Some(Instant::now()) };
            return;
        }
        self.launch_from(None);
    }

    fn launch_from(&mut self, source: Option<crate::Source>) {
        let Some(package) = self.package.clone() else {
            return;
        };
        let Some(code) = package.code.clone() else {
            return;
        };
        let active = Arc::new(crate::copy::Run::new(Arc::clone(&package)));
        lock(&self.shared.launched).insert(Arc::clone(&self.id), Arc::clone(&active));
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
            official: match source {
                Some(source) => source == crate::Source::Official,
                None => lock(&self.shared.book)
                    .roster
                    .plugins
                    .get(&*self.id)
                    .is_some_and(|entry| entry.official),
            },
        };
        let (tx, run) = (self.tx.clone(), self.run);
        let ears = Arc::new(Ears {
            plugin: Arc::clone(&self.id),
            trail: self.shared.trail.clone(),
            tx: tx.clone(),
            run,
        });
        let runner = Arc::clone(&self.shared.runner);
        let (cancel, cancelled) = tokio::sync::oneshot::channel();
        let verify = self.shared.verify_market.get().filter(|_| launch.official).cloned();
        let task = tokio::spawn(async move {
            let folder = launch.data.clone();
            let own = launch.tape.clone();
            let made = tokio::task::spawn_blocking(move || {
                tapes::tidy(&tapes, own.as_deref());
                std::fs::create_dir_all(folder)?;
                Ok::<_, std::io::Error>(verify.and_then(|verify| verify(&package)))
            })
            .await;
            let result = match made {
                Ok(Ok(_)) if !runner.available(launch.runtime) => Err(Refusal::MissingRuntime),
                Ok(Ok(digest)) => tokio::select! {
                    biased;
                    _ = cancelled => return Err(Refusal::Failed("launch cancelled".into())),
                    result = runner.launch(launch, ears) => {
                        if result.is_ok() && let Some(digest) = digest {
                            let _ = active.digest.set(digest);
                        }
                        result
                    },
                },
                Ok(Err(error)) => Err(Refusal::Failed(format!(
                    "its folder could not be made: {error}"
                ))),
                Err(error) => Err(Refusal::Failed(error.to_string())),
            };
            let _ = tx.send(Msg::Launched { run });
            result
        });
        self.beginning = Some(Beginning { cancel, task });
    }

    pub(super) async fn launched(&mut self, run: u64) {
        if run != self.run || !matches!(self.phase, Phase::Launching) {
            return;
        }
        let Some(beginning) = self.beginning.take() else { return };
        let result = beginning.task.await
            .unwrap_or_else(|error| Err(Refusal::Failed(error.to_string())));
        match result {
            Ok(copy) => {
                self.copy = Some(copy);
                self.held = Some(Default::default());
                self.phase = Phase::Starting {
                    by: Instant::now() + self.shared.limits.start,
                };
                let id = self.number();
                self.waiting.insert(id, Waiting::Start);
                self.language.clone_from(&lock(&self.shared.locale));
                self.reword = None;
                let start = Start::new(id)
                    .with_system(std::env::consts::OS.into())
                    .with_settings(self.settings.clone())
                    .with_state(self.state.clone())
                    .with_memory(self.memory.clone())
                    .with_locale(self.language.clone())
                    .with_utc_offset_min((self.shared.utc_offset_min)())
                    .with_data_dir(self
                        .shared
                        .data(&self.id)
                        .to_string_lossy()
                        .replace('\\', "/"));
                self.say_first(&Inbound::Start(Box::new(start)));
            }
            Err(Refusal::Later { why, room }) => {
                let why = format!("an old copy has not gone away yet ({why:?})");
                if self.give_up_trial(InstallError::Failed(why.clone())).await {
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
            Err(Refusal::MissingRuntime) => self.unavailable(Status::NODE_UNAVAILABLE.into()).await,
            Err(Refusal::Suspended(why)) => self.unavailable(why).await,
            Err(Refusal::Failed(why)) => {
                if self.give_up_trial(InstallError::Failed(why.clone())).await {
                    return;
                }
                self.launch_later(why);
            }
        }
    }

    async fn unavailable(&mut self, why: String) {
        if self.give_up_trial(InstallError::Failed(why.clone())).await {
            return;
        }
        lock(&self.shared.book).roster.missing_runtime.insert(self.id.to_string());
        self.end_run(false).await;
        let _ = self.off(None).await;
        self.show(Status::Broken { why });
        self.shared.holder_changed();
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

    pub(super) async fn started(&mut self, result: Result<Box<RawValue>, Failure>) {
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
            return self.fault(trouble).await;
        }
        self.failed_launches = 0;
        self.phase = Phase::Running;
        self.busy_at = Instant::now();
        self.news = true;
        if self.trial.is_none() {
            for message in self.held.take().unwrap_or_default().messages() {
                self.obey(message);
            }
        }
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

    pub(super) fn clear_board(&self, run: u64, keep: &dyn Fn(&Surface) -> bool) {
        for surface in self.shared.board.drop_older(&self.id, run, keep) {
            self.shared.tell(News::Placed {
                plugin: Arc::clone(&self.id),
                surface,
            });
        }
    }

    fn shows_it_already(&self, message: &Outbound) -> bool {
        matches!(message, Outbound::Put { surface, content }
            if self.shared.board.still(&self.id, surface, content, self.run, self.package.as_ref()))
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

    async fn give_up_trial(&mut self, error: InstallError) -> bool {
        let trying = self.trial.is_some()
            || (self.held.is_some() && !matches!(self.phase, Phase::Starting { .. }));
        if trying {
            let trial = self.trial.take();
            self.end_run(false).await;
            self.phase = Phase::Resting;
            if let Some(done) = trial {
                let _ = done.send(Err(error));
            }
        }
        trying
    }

    pub(super) async fn overflowed(&mut self) {
        let why = "启动时暂存的消息太多 / Too many pending messages during startup".to_owned();
        if !self.give_up_trial(InstallError::Refused(why.clone())).await {
            self.end_run(false).await;
            self.launch_later(why);
        }
    }

    pub(super) async fn fell(&mut self, ending: Ending) {
        match ending {
            Ending::Fault { fault, detail } => self.fault(format!("{fault:?}: {detail}")).await,
            Ending::ProcessLost {
                running: true,
                alone: true,
            } => self.fault("it brought its process down".into()).await,
            Ending::ProcessLost { running, .. } => {
                if self.give_up_trial(InstallError::Failed("its process went away".into())).await {
                    return;
                }
                self.crashed = true;
                if matches!(self.phase, Phase::Launching | Phase::Starting { .. }) {
                    self.end_run(true).await;
                    return self.launch_later("its process went away before it was up".into());
                }
                self.log("its process went away; starting it again");
                self.again(None, running).await;
            }
        }
    }

    pub(super) async fn fault(&mut self, detail: String) {
        self.log(format!("stopped: {detail}"));
        if let Some(tape) = self.tape.take() {
            tapes::keep(&tape);
        }
        if self.give_up_trial(InstallError::Refused(detail.clone())).await {
            return;
        }
        let limits = &self.shared.limits;
        let (window, most) = (limits.fault_window, limits.faults);
        self.faults.retain(|at| at.elapsed() < window);
        self.faults.push_back(Instant::now());
        self.crashed = true;
        if self.faults.len() < most {
            let wait = (self.faults.len() > 1).then(|| Duration::from_secs(1));
            return self.again(wait, true).await;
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
        self.end_run(true).await;
        let then = std::mem::replace(&mut self.phase, Phase::Off);
        let result = self.off(Some(why)).await;
        self.shared.holder_changed();
        if let Phase::Stopping { then, .. } = then {
            self.after_off(then, result);
        }
    }

    fn after_off(&mut self, then: After, result: Result<(), String>) {
        match then {
            After::Idle | After::Afresh => {}
            After::Off { done, .. } => drop(done.send(result)),
            After::Rest { done } => drop(done.send(self.state.clone())),
        }
    }

    async fn again(&mut self, wait: Option<Duration>, by_itself: bool) {
        self.end_run(by_itself).await;
        if let Phase::Stopping { .. } = self.phase {
            return self.stopped().await;
        }
        if self.is_closing() {
            return self.phase = Phase::Resting;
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

    pub(super) fn stop(&mut self, then: After) {
        self.phase = Phase::Stopping {
            by: Instant::now() + self.shared.limits.stop,
            then,
        };
        let id = self.number();
        self.waiting.insert(id, Waiting::Stop);
        self.say(&Inbound::Stop { id });
    }

    pub(super) async fn stopped_with(&mut self, result: Result<Box<RawValue>, Failure>) {
        match result {
            Ok(state) if state.get() != "null" => self.keep_state(state),
            Ok(_) => {}
            Err(failure) => self.log(format!("it could not hand over its state: {failure}")),
        }
        self.end_run(false).await;
        self.stopped().await;
    }

    async fn stopped(&mut self) {
        let Phase::Stopping { then, .. } = std::mem::replace(&mut self.phase, Phase::Idle) else {
            return;
        };
        match then {
            After::Idle if self.is_closing() => self.phase = Phase::Resting,
            After::Idle => {
                self.unopened = false;
                self.show(Status::Idle);
                let rewords = self.reword.is_some() && self.shared.board.holds(&self.id);
                if self.has_news() || self.wants_to_run() || rewords {
                    self.launch();
                }
            }
            After::Afresh if self.is_closing() => self.phase = Phase::Resting,
            After::Afresh => self.launch(),
            After::Off { why, done } => {
                let result = self.off(why).await;
                let _ = done.send(result);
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

    async fn try_to_rest(&mut self) {
        let Some((by, _)) = &self.rest else { return };
        let late = by.is_some_and(|by| by <= Instant::now());
        let still = matches!(
            self.phase,
            Phase::Idle | Phase::Pausing { .. } | Phase::Off | Phase::Resting
        );
        let running = matches!(self.phase, Phase::Running) && (late || self.calm());
        let cut = late
            && (self.trial.is_some() || matches!(self.phase, Phase::Starting { .. } | Phase::Launching));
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
        if !self.is_closing() {
            self.show(Status::Updating);
        }
        if still || cut {
            self.end_run(false).await;
            self.phase = Phase::Resting;
            let _ = done.send(self.state.clone());
        } else {
            self.stop(After::Rest { done });
        }
    }

    pub(super) fn try_out(
        &mut self,
        package: Arc<Package>,
        source: Option<crate::Source>,
        state: Option<Box<RawValue>>,
        forgets: bool,
        done: Told<Result<(), InstallError>>,
    ) {
        if self.is_closing() || self.retry.is_some() || !matches!(self.phase, Phase::Resting | Phase::Off) {
            let _ = done.send(Err(InstallError::Failed("it is not at rest".into())));
            return;
        }
        if matches!(self.phase, Phase::Off) {
            self.phase = Phase::Resting;
            self.show(Status::Updating);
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
            self.held = Some(Default::default());
            let _ = done.send(Ok(()));
            return;
        }
        self.trial = Some(done);
        self.held = Some(Default::default());
        self.launch_from(source);
    }

    pub(super) fn accept(&mut self) {
        let Some(held) = self.held.take() else { return };
        self.discard_replaced_answers();
        self.discard_replaced_trails();
        self.memory_before = None;
        self.faults.clear();
        self.releases = None;
        self.failed_launches = 0;
        if self.copy.is_none() {
            self.phase = Phase::Idle;
            self.show(Status::Idle);
        } else {
            if let Some(state) = self.state.clone() {
                self.keep_state(state);
            }
            let mut seen_lines = std::collections::BTreeSet::new();
            for message in held.messages() {
                let first_line_put = matches!(&message, Outbound::Put { surface, .. }
                    if surface.point == Point::Line && seen_lines.insert(surface.clone()));
                if first_line_put || !self.shows_it_already(&message) {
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
    }

    pub(super) async fn go_back(
        &mut self,
        package: Option<Arc<Package>>,
        state: Option<Box<RawValue>>,
        restore: Option<Status>,
        done: Told<()>,
    ) {
        self.end_run(false).await;
        if let Some(memory) = self.memory_before.take() {
            self.remember(memory);
        }
        if let Some(status) = restore {
            self.settings = package
                .as_ref()
                .map(|pkg| pkg.settings(&self.stored_settings()))
                .unwrap_or_default();
            self.package = package;
            self.state = state;
            self.phase = Phase::Off;
            if !self.is_closing() {
                self.show(status);
            }
            let _ = done.send(());
            return;
        }
        if self.is_closing() || matches!(self.phase, Phase::Off) {
            let _ = done.send(());
            return;
        }
        let Some(package) = package else {
            let _ = done.send(());
            return;
        };
        self.settings = package.settings(&self.stored_settings());
        self.package = Some(package);
        self.state = state;
        self.phase = Phase::Idle;
        if self.package.as_ref().is_some_and(|now| now.code.is_none()) {
            self.show(Status::Idle);
        }
        self.launch();
        let _ = done.send(());
    }

    pub(super) async fn tick(&mut self) {
        let now = Instant::now();
        self.refuse_late(now);
        self.speed_up(now);
        self.try_to_rest().await;
        if self.retry.as_ref().is_some_and(|(by, _)| *by <= now)
            && let Some((_, why)) = self.retry.take()
        {
            let _ = self.release(why).await;
        }
        if self.look_by.is_some_and(|by| by <= now) {
            return self.fault("its pages were not drawn in time".into()).await;
        }
        match &self.phase {
            Phase::Pausing { until: Some(until) } if *until <= now => {
                match self.shared.finish_cleanup(&self.id).await {
                    Ok(_) => self.launch(),
                    Err(error) => self.launch_later(error),
                }
            }
            Phase::Starting { by } if *by <= now => {
                self.fault("it did not finish starting in time".into()).await
            }
            Phase::Stopping { by, .. } if *by <= now => {
                self.log("it did not stop in time");
                self.end_run(false).await;
                self.stopped().await;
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
    pub(super) fn refuse(self, failure: &Failure) {
        match self {
            Self::Call(incoming) => drop(incoming.reply.send(Err(failure.clone()))),
            Self::Ask(ask) => drop(ask.reply.send(Err(failure.clone()))),
            Self::User(..) | Self::Raw(_) => {}
        }
    }
}
