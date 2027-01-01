use std::sync::Arc;

use fuyu_api::{Failure, Inbound, Outbound, SignalKind, Unknown, read_batch, view};
use serde_json::value::RawValue;
use tokio::time::{Duration, Instant};

use super::{Afresh, Msg, Outgoing, Phase, Unit, Waiting, is_fresh};
use crate::{
    board::LineAcceptance,
    hub::Publish,
    news::{EditOrigin, LiveOrigin, News},
    shared::{STATE, Shared},
};

const STATE_LIMIT: usize = 1 << 20;
const UNSAID: Duration = Duration::from_secs(30);
const HELD_MESSAGES: usize = 1024;
const HELD_BYTES: usize = 8 << 20;
const UNDECLARED: [&str; 2] = ["own-settings/v1", "services/v1"];

#[derive(Default)]
pub(super) struct Held {
    items: Vec<(Outbound, usize)>,
    bytes: usize,
}

impl Held {
    fn push(&mut self, message: Outbound) -> bool {
        if let Outbound::Changed { surface, list } = &message {
            if self.items.iter().any(|(old, _)| matches!(old,
                Outbound::Changed { surface: s, list: l } if s == surface && (l.is_none() || l == list)
            )) {
                return true;
            }
            if list.is_none() {
                self.items.retain(|(old, size)| {
                    let covered = matches!(old, Outbound::Changed { surface: s, .. } if s == surface);
                    if covered {
                        self.bytes -= *size;
                    }
                    !covered
                });
            }
        }
        if self.items.len() >= HELD_MESSAGES {
            return false;
        }
        let Ok(encoded) = serde_json::to_vec(&message) else { return false };
        if encoded.len() > HELD_BYTES - self.bytes {
            return false;
        }
        self.bytes += encoded.len();
        self.items.push((message, encoded.len()));
        true
    }

    pub(super) fn messages(self) -> impl Iterator<Item = Outbound> {
        self.items.into_iter().map(|(message, _)| message)
    }

    pub(super) fn posts(&self, at: &fuyu_api::Surface) -> bool {
        self.items.iter().any(|(message, _)| matches!(message, Outbound::Put { surface, .. } if surface == at))
    }
}

fn bytes_of(body: Box<RawValue>) -> Vec<u8> {
    Box::<str>::from(body).into_string().into_bytes()
}

fn first_look(body: &RawValue) -> Result<(), Failure> {
    let invalid = |why: String| Failure::new(Failure::BAD_RESULT, why);
    if body.get().len() > view::BYTE_LIMIT {
        return Err(Failure::new(
            Failure::TOO_LARGE,
            format!("the page exceeds {} bytes", view::BYTE_LIMIT),
        ));
    }
    let tree: view::Node = serde_json::from_str(body.get()).map_err(|e| invalid(e.to_string()))?;
    if matches!(tree, view::Node::Unknown(_)) {
        return Err(invalid("不支持这个页面的根节点 / Unsupported page root node".into()));
    }
    view::check(&tree).map_err(|e| invalid(e.to_string()))
}

impl Unit {
    pub(super) async fn heard(&mut self, bytes: &[u8], last: bool) {
        if last && let Some(turn) = self.turn.take() {
            for watch in self.shared.hub.received(&self.id, &turn.events) {
                self.unwatch(watch);
            }
            self.busy_at = Instant::now();
        }
        let run = self.run;
        for message in read_batch::<Outbound>(bytes) {
            if run != self.run {
                return;
            }
            match message {
                Ok(Outbound::Done { id, body }) => self.answered(id, Ok(body)).await,
                Ok(Outbound::Failed { id, failure }) => self.answered(id, Err(failure)).await,
                Ok(message) => match &mut self.held {
                    Some(held) => {
                        if !held.push(message) {
                            return self.overflowed().await;
                        }
                    }
                    None => self.obey(message),
                },
                Err(Unknown { id: Some(id), .. }) => {
                    let failure =
                        Failure::new(Failure::UNSUPPORTED, "this Fuyu does not know that message");
                    self.say(&Inbound::Failed { id, failure });
                }
                Err(Unknown { id: None, .. }) => self.log("it said something nobody understands"),
            }
        }
    }

    pub(super) fn obey(&mut self, message: Outbound) {
        self.obey_with_lines(message, None);
    }

    pub(super) fn obey_with_lines(&mut self, message: Outbound, lines: Option<&mut LineAcceptance>) {
        match message {
            Outbound::Done { .. } | Outbound::Failed { .. } => unreachable!(),
            Outbound::Part { id, body } => {
                if let Some(Waiting::Call { parts, .. }) = self.waiting.get(&id)
                    && let Err(failure) = parts.try_give(bytes_of(body))
                    && let Some(Waiting::Call { reply, .. }) = self.waiting.remove(&id)
                {
                    let _ = reply.send(Err(failure));
                    self.say(&Inbound::Cancel { id });
                }
            }
            Outbound::Call {
                id,
                service,
                method,
                body,
                budget_ms,
                during,
            } => {
                self.calls(id, &service, &method, body, budget_ms, during);
            }
            Outbound::Cancel { id } => {
                if let Some(call) = self.outgoing.remove(&id) {
                    call.abort();
                }
            }
            Outbound::Watch { id, kind: SignalKind::Unknown, .. } => {
                let failure = Failure::new(Failure::UNSUPPORTED, "unknown signal kind");
                self.say(&Inbound::Failed { id, failure });
            }
            Outbound::Watch {
                id,
                service,
                signal,
                kind,
                body,
            } => self.watches(id, &service, &signal, kind, &body),
            Outbound::Unwatch { id } => self.unwatch(id),
            Outbound::Publish {
                service,
                signal,
                kind,
                param,
                full,
                body,
                during,
            } => {
                if kind == SignalKind::State && !full {
                    return self.log(format!("{service} {signal} requires a full state"));
                }
                let param = param.as_deref().map_or("null", RawValue::get);
                self.publishes(&service, &signal, param, kind, body, during);
            }
            Outbound::LivePut { name, seq, value } => {
                if !self.open() || self.is_closing() { return; }
                let Some(package) = &self.package else { return };
                let Some(origin) = LiveOrigin::capture(&self.shared, package, &self.status, self.run) else { return };
                self.shared.tell(News::Live { plugin: self.id.clone(), origin, name, seq, value });
            }
            Outbound::WidgetUpdate { instance, expected_revision, patch } => {
                let Some(package) = &self.package else { return };
                self.shared.tell(News::WidgetUpdate {
                    plugin: self.id.clone(),
                    instance,
                    expected_revision,
                    patch: crate::WidgetPatch::new(package, patch),
                });
            }
            Outbound::Changed { surface, list } => {
                self.shared.tell(News::Changed {
                    plugin: Arc::clone(&self.id),
                    surface,
                    list,
                });
            }
            Outbound::Put { surface, content } => {
                let by_user = self.user_at.is_some_and(is_fresh);
                let board = &self.shared.board;
                let placed = if matches!(surface.point, fuyu_api::Point::Banner | fuyu_api::Point::Collapsed) {
                    let owner = self.package.as_ref().map(Arc::downgrade).unwrap_or_default();
                    board.put_from(&self.id, &surface, content.into(), self.run, by_user, owner)
                } else if surface.point == fuyu_api::Point::Line {
                    let publisher = self.line_publisher();
                    match lines {
                        Some(lines) => lines.put(board, &surface, content.into(), by_user, publisher),
                        None => board.put_line(&self.id, &surface, content.into(), self.run, by_user, publisher),
                    }
                } else {
                    board.put(&self.id, &surface, content.into(), self.run, by_user)
                };
                match placed {
                    Ok(before) => {
                        self.trail_changed(&surface);
                        if let Some(revision) = before {
                            self.banner_unavailable(&surface, revision);
                        }
                        self.shared.tell(News::Placed { plugin: Arc::clone(&self.id), surface });
                    }
                    Err((revision, why)) => {
                        self.log(why);
                        self.banner_unavailable(&surface, revision);
                    }
                }
            }
            Outbound::Remove { surface } => {
                let removed = self.shared.board.remove(&self.id, &surface)
                    .or_else(|| lines?.withdraw(&surface).map(|revision| (revision, false)));
                if let Some((revision, delivered)) = removed {
                    self.trail_changed(&surface);
                    if surface.point == fuyu_api::Point::Banner {
                        if !delivered {
                            self.banner_unavailable(&surface, revision);
                        }
                        self.say(&Inbound::Closed { surface: surface.clone(), why: fuyu_api::Closed::Withdrawn });
                    }
                    self.shared.tell(News::Placed {
                        plugin: Arc::clone(&self.id),
                        surface,
                    });
                }
            }
            Outbound::Edit { surface, key, edit } => {
                if !self.open() || self.is_closing() { return; }
                let Some(package) = &self.package else { return };
                let Some(origin) = EditOrigin::capture(&self.shared, package, &self.status, self.run) else { return };
                self.shared.tell(News::Edit {
                    plugin: Arc::clone(&self.id),
                    origin,
                    surface,
                    key,
                    edit,
                });
            }
            Outbound::State { body } => self.keep_state(body),
            Outbound::Memory { body } => self.keep_memory(body),
            Outbound::Afresh { wanted } => {
                self.afresh = match (self.afresh, wanted) {
                    (Afresh::Done, _) => Afresh::Done,
                    (_, true) => Afresh::Wanted,
                    (_, false) => Afresh::Unasked,
                };
            }
        }
    }

    fn banner_unavailable(&mut self, surface: &fuyu_api::Surface, revision: u64) {
        if surface.point == fuyu_api::Point::Banner {
            self.say(&Inbound::Delivery {
                surface: surface.clone(), revision, state: fuyu_api::DeliveryState::Unavailable,
            });
        }
    }

    pub(super) fn keep_state(&mut self, state: Box<RawValue>) {
        let size = state.get().len();
        if size > STATE_LIMIT {
            let detail = format!(
                "its state is {size} bytes and was not saved, the limit is {STATE_LIMIT}; the one before is kept"
            );
            self.shared.trouble(Some(&self.id), detail);
            self.unsaved.too_large = true;
            return self.tell_saved();
        }
        let path = self.shared.kept(&self.id, STATE);
        self.shared.store.put(path, state.get().as_bytes().to_vec());
        self.state = Some(state);
        self.unsaved.too_large = false;
        self.tell_saved();
    }

    fn keep_memory(&mut self, memory: Box<RawValue>) {
        let is_empty = memory.get() == "null";
        let size = if is_empty { 0 } else { memory.get().len() };
        if size > STATE_LIMIT || !self.shared.hub.room_for_memory(&self.id, size) {
            let detail = format!(
                "what it keeps in memory is {size} bytes and was not taken: the limit is {STATE_LIMIT}, and {} together with its published states; the one before is kept",
                self.shared.limits.state_bytes
            );
            return self.shared.trouble(Some(&self.id), detail);
        }
        self.remember((!is_empty).then_some(memory));
    }

    pub(super) fn remember(&mut self, memory: Option<Box<RawValue>>) {
        let size = memory.as_ref().map_or(0, |memory| memory.get().len());
        self.shared.hub.holds_memory(&self.id, size);
        self.memory = memory;
    }

    pub(super) fn tell_saved(&mut self) {
        let saved = !(self.unsaved.too_large || self.unsaved.on_disk);
        if self.unsaved.told == saved && matches!(self.phase, Phase::Running) && self.held.is_none()
        {
            self.unsaved.told = !saved;
            self.say(&Inbound::Saved { saved });
        }
    }

    async fn answered(&mut self, id: u64, result: Result<Box<RawValue>, Failure>) {
        match self.waiting.remove(&id) {
            Some(Waiting::Start) => self.started(result).await,
            Some(Waiting::Stop) => {
                if matches!(self.phase, Phase::Stopping { .. }) {
                    self.stopped_with(result).await;
                }
            }
            Some(Waiting::FirstLook) => match result.and_then(|body| first_look(&body)) {
                Ok(()) if self.still_looking() => {}
                Ok(()) => self.trial_passed(),
                Err(failure) => self.fault(format!("its page could not be drawn: {failure}")).await,
            },
            Some(Waiting::Call { reply, .. } | Waiting::Ask { reply, .. }) => {
                drop(reply.send(result.map(bytes_of)))
            }
            None => {}
        }
    }

    fn calls(
        &mut self,
        id: u64,
        service: &str,
        method: &str,
        body: Box<RawValue>,
        budget_ms: u32,
        during: Option<u64>,
    ) {
        if let Some(old) = self.outgoing.remove(&id) {
            old.abort();
        }
        if let Some(failure) = self.undeclared(service) {
            return self.say(&Inbound::Failed { id, failure });
        }
        if self.shared.is_system(service) {
            self.asked_at.insert(service.to_owned(), Instant::now());
        }
        let limits = &self.shared.limits;
        let cause = self.causes.of(during).by(&self.id);
        let refusal = if cause.path.len() > limits.depth {
            let circle = cause.circle();
            self.shared.trouble(
                Some(&self.id),
                format!("these keep setting each other off, so the chain was cut: {circle}"),
            );
            Some(Failure::new(
                "too-deep",
                format!(
                    "the chain of calls is longer than {}: {circle}",
                    limits.depth
                ),
            ))
        } else if self.outgoing.len() >= limits.in_flight {
            Some(Failure::new(
                "busy",
                format!("{} calls are already waiting", limits.in_flight),
            ))
        } else {
            None
        };
        if let Some(failure) = refusal {
            return self.say(&Inbound::Failed { id, failure });
        }
        let budget = if budget_ms == 0 {
            UNSAID
        } else {
            Duration::from_millis(budget_ms.into())
        };
        let cause = cause.until(Instant::now() + budget);
        let tx = self.tx.clone();
        let (live, alive) = tokio::sync::watch::channel(());
        let parts = self.parts.parts(tx.clone(), id, alive.clone());
        let work = self.shared.call(cause, service, method, bytes_of(body), parts);
        let task = tokio::spawn(async move {
            let result = work.await;
            let _ = tx.send(Msg::Reply { alive, id, result });
        });
        self.outgoing.insert(id, Outgoing { task, _alive: live });
    }

    fn undeclared(&self, service: &str) -> Option<Failure> {
        let manifest = &self.package.as_ref()?.manifest;
        let named = |list: &[String]| list.iter().any(|name| name == service);
        if UNDECLARED.contains(&service) || named(&manifest.uses) || named(&manifest.provides) {
            return None;
        }
        let why = format!(
            "{service} is not declared: add \"{service}\" to uses in [package.metadata.fuyu] (Rust) or fuyu.uses in package.json (Node)"
        );
        self.log(why.clone());
        Some(Failure::new("undeclared", why))
    }

    fn unwatch(&mut self, id: u64) {
        if let Some(key) = self.watches.remove(&id) {
            self.shared.hub.unwatch(&self.id, id, &key);
        }
    }

    fn watches(
        &mut self,
        id: u64,
        service: &str,
        signal: &str,
        kind: SignalKind,
        param: &RawValue,
    ) {
        if self.watches.len() >= self.shared.limits.watches && !self.watches.contains_key(&id) {
            let failure = Failure::new("busy", "too many subscriptions");
            return self.say(&Inbound::WatchFailed { watch: id, failure, retrying: false });
        }
        self.unwatch(id);
        if let Some(failure) = self.undeclared(service) {
            return self.say(&Inbound::WatchFailed { watch: id, failure, retrying: false });
        }
        match self
            .shared
            .key(Some(&self.id), service, signal, param.get())
        {
            Ok((key, sourced)) => {
                let kind = Shared::signal_kind(sourced.as_ref(), kind);
                let first = self.shared.hub.watch(&self.id, self.run, id, &key, kind);
                self.watches.insert(id, key.clone());
                self.news = true;
                if let Some(sourced) = sourced.filter(|_| first) {
                    self.shared.begin(&key, &sourced);
                }
            }
            Err(failure) => self.say(&Inbound::WatchFailed { watch: id, failure, retrying: false }),
        }
    }

    fn publishes(
        &mut self,
        service: &str,
        signal: &str,
        param: &str,
        kind: SignalKind,
        body: Box<RawValue>,
        during: Option<u64>,
    ) {
        let provides = self
            .package
            .as_ref()
            .is_some_and(|package| package.manifest.provides.iter().any(|name| name == service));
        if !provides || self.shared.is_system(service) {
            return self.log(format!(
                "it told news of {service}, which it does not provide"
            ));
        }
        let cause = self.causes.of(during).by(&self.id);
        if cause.path.len() > self.shared.limits.depth {
            let circle = cause.circle();
            return self.shared.trouble(
                Some(&self.id),
                format!("these keep setting each other off, so the chain was cut: {circle}"),
            );
        }
        let active = self
            .shared
            .publisher(service)
            .is_some_and(|now| now == self.id);
        if let Ok((key, _)) = self.shared.key(None, service, signal, param) {
            self.shared.publish(
                &key,
                Publish {
                    provider: &self.id,
                    source: None,
                    confirm: None,
                    active,
                    kind,
                    path: cause.path,
                    body: body.into(),
                    by_user: false,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{Phase, pump::tests::setup};
    use crate::{AnswerOutcome::*, AnswerTicket, Kernel, Running, lock};
    use fuyu_api::{Closed, Point, PluginRuntime::{Node, Rust}, Surface, raw};

    fn post(unit: &mut Unit) -> u64 {
        let card = view::Banner::new().with_title("纸船".into())
            .with_buttons(vec![
                view::button("蓝").on("blue").seals("paper"),
                view::button("灰").on("grey").disabled(true),
                view::button("绿").on("green").busy(true),
            ]);
        unit.obey(Outbound::Put {
            surface: Surface::new(Point::Banner, "paper"), content: raw(&card).unwrap(),
        });
        unit.shared.board.at(Point::Banner)[0].revision
    }

    fn press(k: &Kernel, unit: &Unit, revision: u64) -> AnswerTicket {
        k.press_banner(&unit.id, "paper", revision, view::Action::of(&"blue"), "paper".into())
    }

    #[tokio::test]
    async fn only_the_paired_acted_close_can_precede_admission_without_cancelling_a_press() {
        for why in [Closed::Acted, Closed::Withdrawn, Closed::HandedBack, Closed::Dismissed] {
            let (k, mut u, mut rx) = setup(Rust);
            let rev = post(&mut u);
            for color in ["grey", "green", "blue"] {
                let invalid = k.press_banner(&u.id, "paper", rev, view::Action::of(&color), String::new());
                assert_eq!(invalid.outcome(), Stale);
            }
            let ticket = press(&k, &u, rev);
            let other = k.answer_ticket(&u.id, "paper", rev, 0);
            other.submit();
            assert_eq!(other.outcome(), NotQueued);
            k.finish_banner(&u.id, "paper", rev, why);
            assert_eq!(press(&k, &u, rev).outcome(), Stale);
            let next = post(&mut u);
            u.hear(rx.try_recv().unwrap()).await;
            let accepted = why == Closed::Acted;
            assert_eq!(ticket.outcome(), if accepted { Queued } else { Stale });
            assert_eq!((u.queue.len(), u.user_at.is_some()), (usize::from(accepted), accepted));
            assert!(k.take_banner_action(&u.id, "paper", next));
        }
    }

    #[tokio::test]
    async fn replacing_before_or_after_the_press_never_spends_the_new_answer() {
        for before in [false, true] {
            let (k, mut u, mut rx) = setup(Node);
            let old = post(&mut u);
            let a = u.package.clone().unwrap();
            let replace = |u: &mut Unit| {
                let b = Arc::new((*a).clone());
                lock(&k.0.book).packages.insert(u.id.clone(), b.clone());
                u.package = Some(b);
            };
            if before { replace(&mut u); }
            let stale = press(&k, &u, old);
            k.finish_banner(&u.id, "paper", old, Closed::Acted);
            if !before { replace(&mut u); }
            let next = post(&mut u);
            u.hear(rx.try_recv().unwrap()).await;
            assert_eq!((stale.outcome(), u.user_at, u.unopened, u.queue.len()), (Stale, None, true, 0));
            assert_eq!(press(&k, &u, old).outcome(), Stale);
            assert_eq!(press(&k, &u, next).outcome(), Unknown);
        }
    }

    #[derive(Default)]
    struct Recorder(std::sync::Mutex<Vec<Inbound>>);

    impl Running for Recorder {
        fn stop(&self) {}
        fn turn(&self, _: u32, batch: Vec<u8>) {
            lock(&self.0).extend(serde_json::from_slice::<Vec<Inbound>>(&batch).unwrap());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_full_batch_keeps_the_press_only_for_the_original_package() {
        for replaced in [true, false] {
            let (k, mut u, mut rx) = setup(Rust);
            let rev = post(&mut u);
            let pressed = Instant::now();
            let ticket = press(&k, &u, rev);
            u.hear(rx.try_recv().unwrap()).await;
            assert_eq!(ticket.outcome(), Queued);
            k.finish_banner(&u.id, "paper", rev, Closed::Acted);
            let first = Arc::new(Recorder::default());
            u.phase = Phase::Running;
            u.copy = Some(first.clone());
            for id in 0..256 {
                u.say_first(&Inbound::Cancel { id });
            }
            u.pump();
            assert_eq!((lock(&first.0).len(), u.queue.len()), (256, 1));
            u.end_run(false).await;
            let original = u.package.take().unwrap();
            let new = Arc::new((*original).clone());
            u.package = Some(new.clone());
            let next = Arc::new(Recorder::default());
            u.copy = Some(next.clone());
            if replaced {
                lock(&k.0.book).packages.insert(u.id.clone(), new);
                u.held = Some(Held::default());
                u.accept();
                assert_eq!(u.user_at, None);
            } else {
                u.package = Some(original);
            }
            u.pump();
            assert!(u.queue.is_empty());
            if replaced {
                assert!(lock(&next.0).is_empty());
            } else {
                assert!(matches!(&lock(&next.0)[..], [Inbound::Act { act, .. }] if act.action == view::Action::of(&"blue")));
                let cause = u.causes.of(Some(u.next));
                assert_eq!(cause.by_user, Some(pressed));
                let click = cause.by(&u.id).caller().click.unwrap();
                assert!(click.take("paper") && !click.take("paper"));
            }
        }
    }

    #[test]
    fn held_redraws_coalesce_and_data_cannot_outgrow_the_startup_budget() {
        let mut held = Held::default();
        let change = |list| Outbound::Changed { surface: fuyu_api::Surface::page("p"), list };
        for _ in 0..=HELD_MESSAGES {
            assert!(held.push(change(Some("rows".into()))));
        }
        assert!(held.push(change(None)));
        assert!(held.push(change(Some("other".into()))));
        assert_eq!(held.messages().count(), 1);

        let mut held = Held::default();
        let data = || Outbound::State {
            body: serde_json::value::to_raw_value(&"字".repeat(334_000)).unwrap(),
        };
        for _ in 0..8 {
            assert!(held.push(data()));
        }
        assert!(!held.push(data()));
    }
}
