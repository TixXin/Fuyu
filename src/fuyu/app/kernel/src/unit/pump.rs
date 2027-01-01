use std::sync::{Arc, atomic::Ordering};

use fuyu_api::{Failure, Inbound, SettingsQuery, UserAct, view};
use serde_json::value::RawValue;
use tokio::time::Instant;

use super::{
    ActOrigin, After, Ask, Incoming, Phase, Question, Queued, Status, Turn, Unit, Waiting,
    body_press::Press, is_fresh, not_ready,
};
use crate::{
    AnswerOutcome, board::{self, AnswerChoice, AnswerClaim}, cause::Cause, hub::Content, lock, news::News,
    runner::BATCH_LIMIT,
};

const MESSAGES: usize = 256;
const BATCH: usize = 1 << 20;
const LARGEST: usize = BATCH_LIMIT - 16;
pub(super) const BODY: usize = fuyu_api::Parts::BODY_LIMIT;

fn too_large(what: &str, size: usize) -> Failure {
    Failure::new(
        "too-large",
        format!("{what} is {size} bytes, and one message can hold {BODY}"),
    )
}

fn json(body: Vec<u8>) -> Result<Box<RawValue>, Failure> {
    let bad = |error: String| Failure::new(Failure::BAD_PARAMS, error);
    let text = String::from_utf8(body).map_err(|error| bad(error.to_string()))?;
    RawValue::from_string(text).map_err(|error| bad(error.to_string()))
}

impl Unit {
    pub(super) fn open(&self) -> bool {
        matches!(self.phase, Phase::Running) && self.held.is_none()
    }

    pub(super) fn calm(&self) -> bool {
        self.turn.is_none()
            && self.waiting.is_empty()
            && self.outgoing.is_empty()
            && self.queue.is_empty()
    }

    pub(super) fn rests_at(&self) -> Instant {
        let limits = &self.shared.limits;
        let quiet = if self.unopened {
            limits.unopened.min(limits.idle)
        } else {
            limits.idle
        };
        self.busy_at + quiet
    }

    pub(super) fn has_news(&self) -> bool {
        self.shared
            .hub
            .waiting(&self.id, &|service| self.shared.publisher(service))
    }

    fn text(&self, message: &Inbound) -> Option<String> {
        serde_json::to_string(message)
            .inspect_err(|error| self.log(format!("a message could not be written: {error}")))
            .ok()
    }

    pub(super) fn say(&mut self, message: &Inbound) {
        if let Some(text) = self.text(message) {
            self.queue.push_back(Queued::Raw((text, None)));
        }
    }

    pub(super) fn say_first(&mut self, message: &Inbound) {
        if let Some(text) = self.text(message) {
            self.queue.push_front(Queued::Raw((text, None)));
        }
    }

    fn answer_action(&self, claim: &AnswerClaim) -> Option<(view::Action, String)> {
        let index = match claim.choice() {
            AnswerChoice::Pressed(press) => return Some(press.clone()),
            AnswerChoice::Button(index) => *index,
        };
        let content = claim.content(&self.shared.board)?;
        if content.get().len() > view::BYTE_LIMIT {
            return None;
        }
        let banner: view::Banner = serde_json::from_str(content.get()).ok()?;
        if !board::is_request(&banner) {
            return None;
        }
        banner.buttons.into_iter().nth(index).and_then(board::button_action)
    }

    pub(super) fn taking_answers(&self) -> bool {
        !self.closing && self.rest.is_none() && self.trial.is_none()
            && matches!(*lock(&self.status), Status::Idle | Status::Starting | Status::Running)
            && match self.phase {
                Phase::Idle | Phase::Launching | Phase::Starting { .. } => true,
                Phase::Stopping { then: After::Idle | After::Afresh, .. } => true,
                Phase::Running => self.open(),
                _ => false,
            }
    }

    pub(super) fn enqueue_answer(&mut self, claim: AnswerClaim) -> AnswerOutcome {
        use AnswerOutcome::{NotQueued, Queued, Stale};
        if claim.plugin() != self.id.as_ref() {
            return Stale;
        }
        let Some((action, seal)) = self.answer_action(&claim) else { return Stale };
        let shared = Arc::clone(&self.shared);
        let book = lock(&shared.book);
        let Some(admission) = claim.admission(&shared.board) else { return Stale };
        let Some(unit) = book.units.get(&self.id) else { return NotQueued };
        if unit.tx.is_closed() || !unit.tx.same_channel(&self.tx) || !book.roster.on(&self.id)
            || book.roster.plugins.get(self.id.as_ref()).is_none_or(|entry| entry.updating.is_some())
            || !self.taking_answers()
        {
            return NotQueued;
        }
        let Some(package) = self.package.as_ref() else { return NotQueued };
        if !claim.owner.ptr_eq(&Arc::downgrade(package))
            || !book.packages.get(&self.id).is_some_and(|now| Arc::ptr_eq(now, package))
        {
            return Stale;
        }
        let origin = ActOrigin { owner: claim.owner.clone(), pressed: Some(claim.pressed), window: None };
        if package.code.is_none()
            || !self.user(claim.surface().clone(), UserAct::new(action), seal, Some(origin))
        {
            return NotQueued;
        }
        admission.queued();
        self.user_at = self.user_at.max(Some(claim.pressed));
        self.unopened = false;
        Queued
    }

    fn refusal(&self) -> Option<Failure> {
        if matches!(self.phase, Phase::Off) {
            Some(not_ready(&self.id, "is off"))
        } else if self.queue.len() >= self.shared.limits.queued {
            Some(Failure::new(
                "busy",
                format!("{} has too much waiting", self.id),
            ))
        } else {
            None
        }
    }

    pub(super) fn called(&mut self, incoming: Incoming) {
        match self.refusal() {
            Some(failure) => drop(incoming.reply.send(Err(failure))),
            None => self.queue.push_back(Queued::Call(incoming)),
        }
    }

    pub(super) fn call_cancelled(&mut self, ticket: u64) {
        self.queue.retain(|queued| match queued {
            Queued::Call(incoming) => incoming.ticket != ticket,
            Queued::Ask(ask) => ask.ticket != ticket,
            _ => true,
        });
        let sent = self.waiting.iter().find_map(|(id, waiting)| match waiting {
            Waiting::Call { ticket: known, .. } | Waiting::Ask { ticket: known, .. }
                if *known == ticket => Some(*id),
            _ => None,
        });
        if let Some(id) = sent {
            self.waiting.remove(&id);
            self.say(&Inbound::Cancel { id });
        }
    }

    pub(super) fn asked(&mut self, ask: Ask) {
        if let Err(failure) = self.check_render(&ask).and_then(|_| self.check_settings_action(&ask)) {
            let _ = ask.reply.send(Err(failure));
            return;
        }
        if let Question::Command { intent: Some(intent), cause, .. } = &ask.question {
            if ask.reply.is_closed() {
                return;
            }
            if self.is_closing() || matches!(self.phase, Phase::Off) {
                let _ = ask.reply.send(Err(Failure::new(Failure::PEER_GONE, "the target went away")));
                return;
            }
            if let Err(failure) = intent.check(&self.shared, &self.id, cause) {
                let _ = ask.reply.send(Err(failure));
                return;
            }
        }
        if let Question::SettingsOptions { package, query } = &ask.question {
            if ask.reply.is_closed() {
                return;
            }
            if self.closing || !self.package.as_ref().is_some_and(|now| Arc::ptr_eq(now, package)) {
                let _ = ask.reply.send(Err(not_ready(&self.id, "is not available")));
                return;
            }
            if query.values.iter().any(|(k, v)| self.settings.get(k) != Some(v)) {
                let _ = ask.reply.send(Err(Failure::new(Failure::CANCELLED, "settings changed")));
                return;
            }
            self.cancel_options(|old| old.key == query.key);
        }
        match self.refusal() {
            Some(failure) => drop(ask.reply.send(Err(failure))),
            None => self.queue.push_back(Queued::Ask(ask)),
        }
    }

    pub(super) fn cancel_options(&mut self, stale: impl Fn(&SettingsQuery) -> bool) {
        let cancelled = || Failure::new(Failure::CANCELLED, "settings query superseded");
        for queued in std::mem::take(&mut self.queue) {
            if matches!(&queued, Queued::Ask(Ask { question: Question::SettingsOptions { query, .. }, .. }) if stale(query)) {
                queued.refuse(&cancelled());
            } else {
                self.queue.push_back(queued);
            }
        }
        let sent: Vec<_> = self.waiting.iter().filter_map(|(&id, waiting)| match waiting {
            Waiting::Ask { options: Some(query), .. } if stale(query) => Some(id),
            _ => None,
        }).collect();
        for id in sent {
            if let Some(Waiting::Ask { reply, .. }) = self.waiting.remove(&id) {
                let _ = reply.send(Err(cancelled()));
                self.say(&Inbound::Cancel { id });
            }
        }
    }

    pub(super) fn replied(&mut self, id: u64, result: Result<Vec<u8>, Failure>) {
        if self.outgoing.remove(&id).is_none() {
            return;
        }
        let result = result.and_then(|body| {
            if body.len() > BODY {
                Err(too_large("the answer", body.len()))
            } else {
                json(body)
            }
        });
        let message = match result {
            Ok(body) => Inbound::Done { id, body },
            Err(failure) => Inbound::Failed { id, failure },
        };
        self.say(&message);
    }

    pub(super) fn part(&mut self, id: u64, body: Vec<u8>, space: super::parts::Space) {
        let full = self.queue.len() >= self.shared.limits.queued;
        let body = if full {
            Err(Failure::new(
                "busy",
                "the parts come faster than they are read",
            ))
        } else {
            json(body)
        };
        match body {
            Ok(body) if body.get().len() <= BODY => {
                if let Some(text) = self.text(&Inbound::Part { id, body }) {
                    self.queue.push_back(Queued::Raw((text, Some(space))));
                }
            }
            Ok(body) => self.cut(id, too_large("one part", body.get().len())),
            Err(failure) => self.cut(id, failure),
        }
    }

    fn cut(&mut self, id: u64, failure: Failure) {
        if let Some(call) = self.outgoing.remove(&id) {
            call.abort();
        }
        self.say(&Inbound::Failed { id, failure });
    }

    fn for_the_user(&self) -> bool {
        self.queue
            .iter()
            .any(|queued| matches!(queued, Queued::User(..) | Queued::Ask(_)))
    }

    pub(super) fn held_back(&self) -> Option<Instant> {
        let until = self.pace.not_before(self.shared.limits.slow_gap)?;
        let waits = self.open()
            && self.turn.is_none()
            && (self.news || !self.queue.is_empty())
            && !self.for_the_user()
            && !self.called_by_others();
        waits.then_some(until)
    }

    fn called_by_others(&self) -> bool {
        let book = lock(&self.shared.book);
        let slowed = |plugin: &str| {
            let unit = book.units.get(plugin);
            unit.is_some_and(|unit| unit.slowed.load(Ordering::Relaxed))
        };
        self.queue.iter().any(|queued| {
            let Queued::Call(incoming) = queued else {
                return false;
            };
            let caller = incoming.cause.path.last();
            incoming.cause.is_by_user()
                || caller.is_none_or(|caller| *caller != self.id && !slowed(caller))
        })
    }

    pub(super) fn speed_up(&mut self, now: Instant) {
        if self.pace.over(now) {
            self.slowed.store(false, Ordering::Relaxed);
            self.shared.tell(News::Plugins);
        }
    }

    fn count_wake(&mut self) {
        let now = Instant::now();
        self.speed_up(now);
        let begins = self.pace.woken(now, &self.shared.limits);
        if begins {
            self.log(format!(
                "it was woken {} times a second or more for {} s, so it is slowed down",
                self.shared.limits.often,
                self.shared.limits.often_for.as_secs()
            ));
            self.slowed.store(true, Ordering::Relaxed);
            self.shared.tell(News::Plugins);
        }
    }

    pub(super) fn pump(&mut self) {
        let Some(copy) = self.copy.clone() else {
            return;
        };
        if self.turn.is_some() {
            return;
        }
        if self.held_back().is_some_and(|until| until > Instant::now()) {
            return;
        }
        let open = self.open();
        let by_user = self.for_the_user();
        let mut texts: Vec<String> = Vec::new();
        let (mut expiries, mut notices) = (Vec::new(), Vec::new());
        let (mut actions, mut bodies, mut pages) = (Vec::new(), Vec::new(), Vec::new());
        let mut size = 0;
        let mut turn = Turn { events: Vec::new() };
        if open && std::mem::take(&mut self.news) {
            self.take_news(&mut texts, &mut size, &mut turn);
        }
        let mut kept = std::collections::VecDeque::new();
        let isolated = turn.events.first().is_some_and(|receipt| receipt.retry);
        while let Some(queued) = self.queue.pop_front() {
            if matches!(&queued, Queued::BannerNotice(n) if !self.owns_banner_notice(n)) { continue; }
            if isolated || texts.len() >= MESSAGES || size >= BATCH {
                kept.push_back(queued);
                break;
            }
            if !open && matches!(queued, Queued::LineExpired(_)) { continue; }
            if !open && !matches!(queued, Queued::Raw(_) | Queued::BannerNotice(_)) {
                kept.push_back(queued);
                continue;
            }
            let (text, space, request) = match queued {
                Queued::Raw((text, space)) => (text, space, None),
                Queued::User(surface, act, Press::Body(press), _) => {
                    if !self.owns_body(&surface, &press) { continue; }
                    let seq = self.next + 1;
                    let message = Inbound::Act { seq, surface, act };
                    let Some(text) = self.text(&message) else { continue };
                    if text.len() > LARGEST {
                        self.log(too_large("the request", text.len()).to_string());
                        continue;
                    }
                    if size > 0 && size + text.len() > LARGEST {
                        let Inbound::Act { surface, act, .. } = message else { unreachable!() };
                        kept.push_back(Queued::User(surface, act, Press::Body(press), None));
                        break;
                    }
                    self.next = seq;
                    bodies.push((texts.len(), seq, press));
                    (text, None, None)
                }
                Queued::User(surface, act, Press::Other(seal), origin) => {
                    if let Some(origin) = &origin && !self.owns_press(&surface, origin) {
                        continue;
                    }
                    let trail_or_settings = origin.as_ref().is_some_and(|origin| origin.is_trail_or_settings(&surface));
                    let hover = origin.as_ref().is_some_and(|origin| origin.is_hover(&surface));
                    if hover && !self.taking_hover() {
                        continue;
                    }
                    let page = origin.as_ref().is_some_and(ActOrigin::is_page);
                    let seq = if page { self.next + 1 } else { self.number() };
                    let bound = match origin {
                        Some(mut origin) => {
                            origin.pressed.get_or_insert_with(Instant::now);
                            Some((origin, seal))
                        }
                        None => {
                            self.causes.remember(seq, Cause::by_a_press(seal));
                            None
                        }
                    };
                    let message = Inbound::Act { seq, surface, act };
                    let Some(text) = self.text(&message) else {
                        continue;
                    };
                    if text.len() > LARGEST {
                        self.log(too_large("the request", text.len()).to_string());
                        continue;
                    }
                    if let Some((origin, seal)) = bound {
                        if size > 0 && size + text.len() > LARGEST {
                            let Inbound::Act { surface, act, .. } = message else { unreachable!() };
                            kept.push_back(Queued::User(surface, act, Press::Other(seal), Some(origin)));
                            break;
                        }
                        if page {
                            let Inbound::Act { surface, .. } = message else { unreachable!() };
                            self.next = seq;
                            pages.push((texts.len(), seq, surface, origin, seal));
                        } else {
                            if trail_or_settings || hover {
                                self.user_at = self.user_at.max(origin.pressed);
                                self.unopened = false;
                            }
                            self.causes.remember(seq, Cause {
                                by_user: origin.pressed,
                                window: origin.native_window(),
                                ..Cause::by_a_press(seal)
                            });
                        }
                    }
                    (text, None, None)
                }
                request => {
                    let id = self.next + 1;
                    let text = match request.encode(id, self) {
                        Ok(Some(text)) => text,
                        Ok(None) => continue,
                        Err(failure) => {
                            request.refuse(&failure);
                            continue;
                        }
                    };
                    (text, None, Some((id, request)))
                }
            };
            if size > 0 && size + text.len() > LARGEST {
                kept.push_back(match request {
                    Some((_, request)) => request,
                    None => Queued::Raw((text, space)),
                });
                break;
            }
            if let Some((_, Queued::LineExpired(expiry))) = request {
                expiries.push((texts.len(), expiry));
            } else if let Some((_, Queued::BannerNotice(notice))) = request {
                notices.push((texts.len(), notice));
            } else if let Some((id, Queued::Ask(ask @ Ask { question: Question::SettingsAction(_), .. }))) = request {
                self.next = id;
                actions.push((texts.len(), id, ask));
            } else if let Some((id, request)) = request {
                if let Err(failure) = self.prepare_intent(&request) {
                    request.refuse(&failure);
                    continue;
                }
                self.next = id;
                self.sent(id, request);
            }
            size += text.len() + 1;
            texts.push(text);
        }
        kept.append(&mut self.queue);
        self.queue = kept;
        if texts.is_empty() { return; }
        self.busy_at = Instant::now();
        if open && !by_user { self.count_wake(); }
        let (views, removed) = self.commit_settings_actions(&mut texts, actions);
        let bodies_removed = self.commit_bodies(&mut texts, bodies);
        let pages_removed = self.commit_pages(&mut texts, pages);
        let notices_removed = self.recheck_banner_notices(&mut texts, notices);
        self.recheck_lines(&mut texts, expiries);
        if removed || bodies_removed || pages_removed || notices_removed { texts.retain(|text| !text.is_empty()); }
        if texts.is_empty() { return; }
        self.turn = Some(turn);
        let messages = texts.len() as u32;
        let mut batch = String::with_capacity(texts.iter().map(|text| text.len() + 1).sum::<usize>() + 1);
        for text in texts {
            batch.push(if batch.is_empty() { '[' } else { ',' });
            batch.push_str(&text);
        }
        batch.push(']');
        copy.turn(messages, batch.into_bytes());
        self.open_settings_actions(views);
    }

    fn take_news(&mut self, texts: &mut Vec<String>, size: &mut usize, turn: &mut Turn) {
        let shared = Arc::clone(&self.shared);
        let (found, more) = shared.hub.collect(
            &self.id,
            self.run,
            &|service| shared.publisher(service),
            MESSAGES / 2,
            BATCH / 2,
        );
        self.news = more;
        for delivery in found {
            let receipt = delivery.receipt;
            let watch = receipt.watch;
            let message = match &delivery.content {
                Content::Signal(item) => Inbound::Signal {
                    watch,
                    seq: self.number(),
                    body: (*item.body).to_owned(),
                },
                Content::Gap { from } => Inbound::Gap { watch, from: *from, to: receipt.seq },
                Content::Failed { failure, retrying } => Inbound::WatchFailed {
                    watch,
                    failure: failure.clone(),
                    retrying: *retrying,
                },
            };
            let Some(text) = self.text(&message) else {
                break;
            };
            if *size + text.len() > LARGEST {
                self.news = true;
                break;
            }
            if let (Inbound::Signal { seq, .. }, Content::Signal(item)) = (&message, delivery.content) {
                let own = self.asked_at.get(&*receipt.key.service).copied();
                if let Some(at) = item.by_user && !own.is_some_and(is_fresh) {
                    self.user_at = self.user_at.max(Some(at));
                }
                self.causes.remember(*seq, Cause { path: item.path, ..Default::default() });
            }
            *size += text.len() + 1;
            texts.push(text);
            turn.events.push(receipt);
        }
    }

    fn prepare_intent(&mut self, request: &Queued) -> Result<(), Failure> {
        let Queued::Ask(ask) = request else { return Ok(()) };
        let Question::Command { command, cause, intent: Some(intent), .. } = &ask.question else {
            return Ok(());
        };
        if self.is_closing() || ask.reply.is_closed() {
            return Err(Failure::new(Failure::PEER_GONE, "the command was cancelled"));
        }
        intent.check_active(self.package.as_ref())?;
        intent.check(&self.shared, &self.id, cause)?;
        intent.prepare()?;
        if cause.is_by_user() && let Some(package) = &self.package {
            self.user_at = Some(Instant::now());
            self.unopened = false;
            crate::Kernel(Arc::clone(&self.shared)).open_intent(package, command, &self.settings, cause.by_user);
        }
        Ok(())
    }

    pub(super) fn sent(&mut self, id: u64, request: Queued) {
        let waiting = match request {
            Queued::Call(incoming) => {
                self.causes.remember(id, incoming.cause);
                Waiting::Call {
                    ticket: incoming.ticket,
                    reply: incoming.reply,
                    parts: incoming.parts,
                }
            }
            Queued::Ask(ask) => {
                let options = match ask.question {
                    Question::Command { cause, .. } => { self.causes.remember(id, cause); None }
                    Question::SettingsOptions { query, .. } => Some(query),
                    _ => None,
                };
                Waiting::Ask { ticket: ask.ticket, reply: ask.reply, options }
            }
            _ => unreachable!(),
        };
        self.waiting.insert(id, waiting);
    }
}

impl Queued {
    fn encode(&self, id: u64, unit: &Unit) -> Result<Option<String>, Failure> {
        let message = match self {
            Self::LineExpired(expiry) if unit.owns_line(expiry) => expiry.message(),
            Self::LineExpired(_) => return Ok(None),
            Self::BannerNotice(notice) => notice.message(),
            Self::Call(incoming) => {
                if incoming.reply.is_closed() {
                    return Ok(None);
                }
                let size = incoming.body.len();
                if size > BODY {
                    return Err(too_large("the request", size));
                }
                Inbound::Call {
                    id,
                    service: incoming.service.clone(),
                    method: incoming.method.clone(),
                    body: serde_json::from_slice(&incoming.body)
                        .map_err(|error| Failure::new(Failure::BAD_PARAMS, error.to_string()))?,
                    caller: incoming.cause.names(),
                }
            }
            Self::Ask(ask) => {
                if ask.reply.is_closed() {
                    return Ok(None);
                }
                unit.check_render(ask)?;
                let active = unit.package.as_ref();
                if let Question::Command { intent: Some(intent), cause, .. } = &ask.question {
                    intent.check_active(active)?;
                    intent.check(&unit.shared, &unit.id, cause)?;
                }
                match ask.question.clone() {
                    Question::Render { surface, frame, widget: None, .. } => Inbound::Render { id, surface, frame },
                    Question::Render { surface, frame, widget, .. } => Inbound::RenderWidget {
                        id, surface, frame: fuyu_api::ViewFrame { area: frame, widget },
                    },
                    Question::Rows { surface, list, from, to, .. } => Inbound::Rows {
                        id, surface, list, from, to,
                    },
                    Question::SettingsAction(action) => action.encode(id, unit, ask)?,
                    Question::SettingsOptions { package, query } => {
                        if !active.is_some_and(|now| Arc::ptr_eq(now, &package)) {
                            return Err(Failure::new(Failure::PEER_GONE, "the plugin was replaced"));
                        }
                        Inbound::settings_options(id, &query)?
                    }
                    Question::Command { command, input, .. } => Inbound::Command { id, command, input },
                }
            }
            _ => unreachable!(),
        };
        let text = serde_json::to_string(&message)
            .map_err(|error| Failure::new(Failure::BAD_PARAMS, error.to_string()))?;
        if text.len() > LARGEST {
            return Err(too_large("the request", text.len()));
        }
        Ok(Some(text))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::{Msg, UnitHandle, UnitSeed};
    use super::{Arc, Inbound, Instant, Phase, Status, Unit, lock, view};
    use crate::{AnswerOutcome::*, AnswerTicket, Hears, Kernel, Launch, Launching, Limits, Options, Package, Runner, Running};
    use fuyu_api::{Manifest, PluginRuntime::{self, Node, Rust}, Point, Surface, raw};
    use tokio::sync::mpsc;

    const ID: &str = "@sample/ask";
    struct Host;

    impl Runner for Host {
        fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
            panic!("不应启动实际插件")
        }
    }

    impl Running for Host {
        fn stop(&self) {}
        fn turn(&self, count: u32, batch: Vec<u8>) {
            assert_eq!(count, 1);
            let acts: Vec<Inbound> = serde_json::from_slice(&batch).unwrap();
            assert!(matches!(&acts[..], [Inbound::Act { act, .. }] if act.action == view::Action::of(&"yes")));
        }
    }

    pub(in crate::unit) fn setup(runtime: PluginRuntime) -> (Kernel, Unit, mpsc::UnboundedReceiver<Msg>) { setup_with_capacity(runtime, 1) }

    pub(in crate::unit) fn setup_with_capacity(runtime: PluginRuntime, queued: usize) -> (Kernel, Unit, mpsc::UnboundedReceiver<Msg>) {
        let home = tempfile::tempdir().unwrap();
        let kernel = Kernel::new(Options {
            home: home.path().to_owned(), runner: Arc::new(Host), tells: Arc::new(drop),
            locale: "zh".into(), utc_offset_min: Box::new(|| 0), fallback: Default::default(),
            limits: Limits { queued, ..Default::default() }, runtime: tokio::runtime::Handle::current(),
        });
        let (tx, rx) = mpsc::unbounded_channel();
        let status = Arc::new(std::sync::Mutex::new(Status::Idle));
        let seed = UnitSeed { id: ID.into(), shared: kernel.0.clone(), tx, slowed: Arc::default(), status };
        let mut unit = Unit::new(&seed);
        let manifest = Manifest::new(ID.into(), "1".into(), "MIT".into(), Default::default(), Default::default(), "i".into());
        let package = Arc::new(Package {
            id: seed.id.clone(), manifest: Arc::new(manifest.with_runtime(runtime)),
            folder: home.path().join("packages/a"), code: Some("entry".into()),
        });
        unit.package = Some(package.clone());
        unit.phase = Phase::Idle;
        let mut book = lock(&kernel.0.book);
        let entry = serde_json::json!({"version":"1","folder":"a","runtime":runtime,"since":1});
        book.roster.plugins.insert(ID.into(), serde_json::from_value(entry).unwrap());
        book.packages.insert(seed.id.clone(), package);
        book.units.insert(seed.id, UnitHandle { tx: seed.tx, slowed: seed.slowed, status: seed.status, gate: Arc::default(), task: Arc::default() });
        drop(book);
        (kernel, unit, rx)
    }

    fn card(kernel: &Kernel, unit: &Unit, title: &str) -> u64 {
        let at = Surface::new(Point::Banner, "a");
        let banner = view::Banner::new().with_title(title.into())
            .with_buttons(vec![view::button("答").on("yes").seals("one"), view::button("拒").on("no")]);
        let owner = Arc::downgrade(unit.package.as_ref().unwrap());
        kernel.0.board.put_from(&unit.id, &at, raw(&banner).unwrap().into(), 1, false, owner).unwrap();
        kernel.banner_revision(ID, "a").unwrap()
    }

    fn submit(kernel: &Kernel, revision: u64, index: usize) -> AnswerTicket {
        let ticket = kernel.answer_ticket(ID, "a", revision, index);
        ticket.submit();
        ticket
    }

    #[tokio::test(start_paused = true)]
    async fn only_a_fresh_ticket_can_retry_and_wake_the_unit_with_the_original_press() {
        for runtime in [Rust, Node] {
            let (k, mut u, mut rx) = setup(runtime);
            let rev = card(&k, &u, "初");
            u.say(&Inbound::Cancel { id: 1 });
            let full = submit(&k, rev, 0);
            u.hear(rx.try_recv().unwrap()).await;
            assert_eq!((full.wait().await, u.queue.len(), u.user_at, u.unopened), (NotQueued, 1, None, true));
            u.queue.clear();
            let pressed = Instant::now();
            let first = submit(&k, rev, 0);
            full.submit();
            first.clone().submit();
            assert_eq!(submit(&k, rev, 1).outcome(), NotQueued);
            assert!(!k.take_banner_action(ID, "a", rev));
            assert!(tokio::time::timeout(std::time::Duration::from_secs(2), first.wait()).await.is_err());
            assert_eq!((first.outcome(), rx.len()), (Unknown, 1));
            u.hear(rx.try_recv().unwrap()).await;
            assert_eq!((first.wait().await, u.queue.len(), u.user_at), (Queued, 1, Some(pressed)));
            assert!(u.wants_to_run());
            assert_eq!(submit(&k, rev, 1).outcome(), Stale);
            k.retire_banner(ID, "a", rev);
            u.phase = Phase::Running;
            u.copy = Some(Arc::new(Host));
            u.pump();
            let cause = u.causes.of(Some(u.next));
            assert_eq!(cause.by_user, Some(pressed));
            let click = cause.by(&u.id).caller().click.unwrap();
            assert!(click.take("one") && !click.take("one"));
            assert_eq!((full.outcome(), first.outcome(), u.queue.len()), (NotQueued, Queued, 0));
        }
    }

    #[tokio::test]
    async fn a_late_claim_cannot_spend_or_release_the_next_card() {
        let (k, mut u, mut rx) = setup(Rust);
        let old = submit(&k, card(&k, &u, "旧"), 0);
        let rev = card(&k, &u, "新");
        let new = submit(&k, rev, 0);
        u.hear(rx.try_recv().unwrap()).await;
        assert_eq!((old.outcome(), new.outcome(), u.queue.len()), (Stale, Unknown, 0));
        assert!(!k.take_banner_action(ID, "a", rev));
        u.phase = Phase::Off;
        u.hear(rx.try_recv().unwrap()).await;
        assert_eq!((new.outcome(), u.queue.len(), u.user_at), (NotQueued, 0, None));
        let lost = submit(&k, rev, 0);
        drop(rx);
        assert_eq!(lost.wait().await, NotQueued);
        assert_eq!(submit(&k, rev, 0).outcome(), NotQueued);
        assert!(k.take_banner_action(ID, "a", rev));
    }

    #[tokio::test]
    async fn losing_the_reply_or_cancelling_queued_input_never_reopens_the_card() {
        let (k, mut u, mut rx) = setup(Node);
        let rev = card(&k, &u, "答");
        let (a, b) = std::thread::scope(|scope| {
            let second = scope.spawn(|| submit(&k, rev, 1));
            (submit(&k, rev, 0), second.join().unwrap())
        });
        let (lost, other) = if a.outcome() == Unknown { (a, b) } else { (b, a) };
        assert_eq!((other.outcome(), rx.len()), (NotQueued, 1));
        let Msg::BannerAnswer(pending) = rx.try_recv().unwrap() else { panic!() };
        let (claim, reply) = pending.receive();
        drop(reply);
        assert_eq!(lost.wait().await, Unknown);
        lost.submit();
        assert_eq!(u.enqueue_answer(claim), Queued);
        assert_eq!(u.queue.len(), 1);
        u.package = u.package.as_deref().cloned().map(Arc::new);
        u.phase = Phase::Running;
        u.copy = Some(Arc::new(Host));
        u.pump();
        assert!(u.queue.is_empty() && u.turn.is_none());
        lost.submit();
        assert_eq!((lost.outcome(), submit(&k, rev, 0).outcome()), (Unknown, Stale));
        assert!(rx.is_empty() && !k.take_banner_action(ID, "a", rev));
    }
}
