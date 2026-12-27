use std::sync::{Arc, atomic::Ordering};

use fuyu_api::{Failure, Inbound, SettingsQuery, Surface, UserAct};
use serde_json::value::RawValue;
use tokio::time::Instant;

use super::{Ask, Incoming, Phase, Question, Queued, Turn, Unit, Waiting, is_fresh, not_ready};
use crate::{cause::Cause, hub::Content, lock, news::News, runner::BATCH_LIMIT};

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

    pub(super) fn user(&mut self, surface: Surface, act: UserAct, seal: String) {
        if !matches!(self.phase, Phase::Off) && self.queue.len() < self.shared.limits.queued {
            self.queue.push_back(Queued::User(surface, act, seal));
        }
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
        if let Question::Command { intent: Some(intent), cause, .. } = &ask.question {
            if ask.reply.is_closed() {
                return;
            }
            if self.closing || matches!(self.phase, Phase::Off) {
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
        let mut size = 0;
        let mut turn = Turn { events: Vec::new() };
        if open && std::mem::take(&mut self.news) {
            self.take_news(&mut texts, &mut size, &mut turn);
        }
        let mut kept = std::collections::VecDeque::new();
        let isolated = turn.events.first().is_some_and(|receipt| receipt.retry);
        while let Some(queued) = self.queue.pop_front() {
            if isolated || texts.len() >= MESSAGES || size >= BATCH {
                kept.push_back(queued);
                break;
            }
            if !open && !matches!(queued, Queued::Raw(_)) {
                kept.push_back(queued);
                continue;
            }
            let (text, space, request) = match queued {
                Queued::Raw((text, space)) => (text, space, None),
                Queued::User(surface, act, seal) => {
                    let seq = self.number();
                    self.causes.remember(seq, Cause::by_a_press(seal));
                    let Some(text) = self.text(&Inbound::Act { seq, surface, act }) else {
                        continue;
                    };
                    if text.len() > LARGEST {
                        self.log(too_large("the request", text.len()).to_string());
                        continue;
                    }
                    (text, None, None)
                }
                request => {
                    let id = self.number();
                    let text = match request.encode(id, self.package.as_ref()) {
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
            if let Some((id, request)) = request {
                if let Err(failure) = self.prepare_intent(&request) {
                    request.refuse(&failure);
                    continue;
                }
                self.sent(id, request);
            }
            size += text.len() + 1;
            texts.push(text);
        }
        kept.append(&mut self.queue);
        self.queue = kept;
        if texts.is_empty() {
            return;
        }
        self.busy_at = Instant::now();
        if open && !by_user {
            self.count_wake();
        }
        self.turn = Some(turn);
        let messages = texts.len() as u32;
        copy.turn(messages, format!("[{}]", texts.join(",")).into_bytes());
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
        if self.closing || ask.reply.is_closed() {
            return Err(Failure::new(Failure::PEER_GONE, "the command was cancelled"));
        }
        intent.check(&self.shared, &self.id, cause)?;
        intent.prepare()?;
        if cause.is_by_user() && let Some(package) = &self.package {
            self.user_at = Some(Instant::now());
            self.unopened = false;
            crate::Kernel(Arc::clone(&self.shared)).open_intent(package, command, &self.settings, cause.by_user);
        }
        Ok(())
    }

    fn sent(&mut self, id: u64, request: Queued) {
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
                    Question::Command { cause, .. } => {
                        self.causes.remember(id, cause);
                        None
                    }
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
    fn encode(&self, id: u64, active: Option<&Arc<super::Package>>) -> Result<Option<String>, Failure> {
        let message = match self {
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
                if let Question::Command { intent: Some(intent), .. } = &ask.question {
                    intent.check_active(active)?;
                }
                match ask.question.clone() {
                    Question::Render { surface, frame, widget: None } => Inbound::Render { id, surface, frame },
                    Question::Render { surface, frame, widget } => Inbound::RenderWidget {
                        id, surface, frame: fuyu_api::ViewFrame { area: frame, widget },
                    },
                    Question::Rows { surface, list, from, to } => Inbound::Rows {
                        id, surface, list, from, to,
                    },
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
