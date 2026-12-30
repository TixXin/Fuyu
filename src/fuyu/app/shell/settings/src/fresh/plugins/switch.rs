mod control;
mod message;
mod peek;
#[cfg(test)]
mod tests;

use std::{collections::HashMap, sync::Arc};

use app_kernel::{
    Service, ServicePhase, Status, SwitchAction, SwitchError, SwitchOutcome, SwitchReason,
    SwitchSnapshot, SwitchStart,
};
use app_kit::{Lang, Size, Theme, Tone, button::Button, text::Text};
use gpui::{AnyElement, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, div};

use super::{FreshSettings, views::say};
use crate::{Card, Word, fresh::{known::Known, pages, try_update::TryUpdate}};

pub(super) use message::UNKNOWN;
pub(in crate::fresh) use control::Switch;

#[derive(Default)]
pub(super) struct Switching {
    selection: u64,
    next: u64,
    pending: HashMap<String, u64>,
    report: Option<Report>,
}

impl Switching {
    pub(super) fn selection_changed(&mut self) {
        self.selection += 1;
        self.report = None;
    }
}

#[derive(Clone, PartialEq)]
struct Place {
    page: SharedString,
    selection: u64,
    peek: Option<String>,
}

impl Place {
    fn of(view: &FreshSettings) -> Self {
        let shelf = &view.shelf;
        Self {
            page: view.at.clone(),
            selection: shelf.switching.selection,
            peek: shelf.peeking.then(|| shelf.peeked.clone()).flatten(),
        }
    }
}

#[derive(Clone, PartialEq)]
struct Request {
    expected: SwitchSnapshot,
    action: SwitchAction,
    place: Place,
    service: Option<(SwitchSnapshot, Service)>,
}

fn allowed(expected: &SwitchSnapshot, action: SwitchAction) -> bool {
    if expected.update_pending() || expected.off() == Some(SwitchReason::Revoked) {
        return false;
    }
    match action {
        SwitchAction::Disable => expected.saved_on(),
        SwitchAction::Enable => !expected.hunted() && (!expected.saved_on() || expected.paused()),
        SwitchAction::Retry => expected.can_retry()
            && (expected.saved_on() || expected.off() == Some(SwitchReason::Faults)),
    }
}

impl Request {
    fn current(&self, view: &FreshSettings) -> bool {
        let known = &view.known;
        let same = |original: &SwitchSnapshot| {
            known.switches.current_for(original).is_ok_and(|now| now == original)
        };
        self.place == Place::of(view)
            && same(&self.expected)
            && allowed(&self.expected, self.action)
            && self.service.as_ref().is_none_or(|(owner, service)| {
                same(owner)
                    && service.provider.as_deref() == Some(self.expected.id())
                    && matches!(service.phase, ServicePhase::Off | ServicePhase::Failed)
                    && known.facts.card(owner.id()).is_some_and(|card| card.services.contains(service))
            })
    }
}

type ResultOfSwitch = Result<SwitchOutcome, SwitchError>;

struct Report {
    number: u64,
    place: Place,
    target: String,
    owner: Option<SwitchSnapshot>,
    checked: Option<SwitchSnapshot>,
    result: ResultOfSwitch,
    stamp: u64,
}

impl Report {
    fn received(number: u64, request: Request, result: ResultOfSwitch, known: &Known) -> Self {
        let before = &request.expected;
        let checked = known.switches.current_for(before).ok().cloned();
        let result = match &checked {
            None => Err(SwitchError::Conflict),
            Some(now) => {
                let matches = match result {
                    Ok(SwitchOutcome::Disabled | SwitchOutcome::DisabledCleanupFailed) =>
                        !now.saved_on() && now.off() == Some(SwitchReason::User),
                    Ok(SwitchOutcome::Enabled { .. }) => now.saved_on() && now.off().is_none() && !now.paused(),
                    Err(SwitchError::Interrupted) => true,
                    _ => now == before,
                };
                if matches { result } else { Err(SwitchError::Conflict) }
            }
        };
        Self {
            number,
            place: request.place,
            target: before.id().to_owned(),
            owner: request.service.map(|(owner, _)| owner),
            checked,
            result,
            stamp: known.stamp,
        }
    }

    fn message(&self, known: &Known, card: Option<&Card>, lang: Lang) -> Option<(SharedString, Tone)> {
        if let Some(owner) = &self.owner {
            known.switches.current_for(owner).ok()?;
        }
        let Some(saved) = &self.checked else {
            return (known.stamp == self.stamp).then(|| (say(lang, message::UNVERIFIED), Tone::Warn));
        };
        let now = known.switches.current_for(saved).ok()?;
        if saved != now {
            return None;
        }
        if let Some(card) = card.filter(|card| card.plugin == self.target) {
            match self.result {
                Ok(SwitchOutcome::Enabled { start: SwitchStart::NotNeeded, .. })
                    if matches!(card.status, Status::NotNeeded) => return None,
                Ok(SwitchOutcome::Enabled { start: SwitchStart::RuntimeBlocked, written: true })
                    if now.runtime_blocked() => return None,
                _ => return message::receipt(self.result, lang),
            }
        }
        let (words, tone) = message::receipt(self.result, lang)?;
        Some((format!("{} · {words}", name_of(known, &self.target, lang)).into(), tone))
    }
}

fn name_of(known: &Known, id: &str, lang: Lang) -> SharedString {
    known.facts.card(id).map_or_else(|| id.to_owned().into(), |card| crate::spec::said(&card.title, lang))
}

impl FreshSettings {
    fn switch_busy(&self, id: &str) -> bool {
        self.busy.contains_key(id) || self.shelf.switching.pending.contains_key(id)
    }

    fn apply_switch(&mut self, request: Request, cx: &mut Context<Self>) {
        let id = request.expected.id().to_owned();
        if self.switch_busy(&id) {
            return;
        }
        if !request.current(self) {
            self.reload(cx);
            return;
        }
        let state = &mut self.shelf.switching;
        state.next += 1;
        let number = state.next;
        state.pending.insert(id.clone(), number);
        state.report = None;
        self.busy.insert(id.clone(), request.expected.saved_on());
        cx.notify();
        let source = Arc::clone(&self.source);
        cx.spawn(async move |this, cx| {
            let expected = request.expected.clone();
            let action = request.action;
            let result = cx.background_spawn(async move {
                source.apply_plugin_switch(&expected, action).await
            }).await;
            let read = this.try_update(cx, |this, cx| {
                this.changes += 1;
                this.read(cx)
            });
            let Some(read) = read else { return };
            read.await;
            this.try_update(cx, |this, cx| {
                if this.shelf.switching.pending.get(&id) != Some(&number) {
                    return;
                }
                this.shelf.switching.pending.remove(&id);
                this.busy.remove(&id);
                let here = request.place == Place::of(this) && this.shelf.switching.next == number;
                if !here && let Err(why) = result {
                    let lang = Theme::of(cx).lang;
                    let name = name_of(&this.known, &id, lang);
                    this.say_problem_of(&name, Word::NotDone, &say(lang, message::error(why)), cx);
                }
                if here {
                    let report = Report::received(number, request, result, &this.known);
                    if let Err(why) = report.result && pages::plugin_of(&this.at).is_some() {
                        let lang = Theme::of(cx).lang;
                        this.say_problem(Word::NotDone, &say(lang, message::error(why)), cx);
                    }
                    this.shelf.switching.report = Some(report);
                }
                cx.notify();
            });
        }).detach();
    }

    pub(in crate::fresh) fn switch_feedback(&self, card: Option<&Card>, lang: Lang, cx: &Context<Self>) -> Option<AnyElement> {
        let report = self.shelf.switching.report.as_ref()?;
        if report.place != Place::of(self) || card.is_none() && self.shelf.peeking {
            return None;
        }
        if let Some(owner) = card && owner.plugin != report.owner.as_ref().map_or(report.target.as_str(), SwitchSnapshot::id) {
            return None;
        }
        let (message, tone) = report.message(&self.known, card, lang)?;
        let (this, number) = (cx.weak_entity(), report.number);
        let close = Button::icon_only(("switch-close", number as usize), "x", Word::BarClose.shared(lang))
            .size(Size::S)
            .on_press(move |_, cx| {
                this.try_update(cx, |this, cx| {
                    if this.shelf.switching.report.as_ref().is_some_and(|report| report.number == number) {
                        this.shelf.switching.report = None;
                        cx.notify();
                    }
                });
            });
        Some(div().id("switch-feedback").role(Role::Status).aria_label(message.clone())
            .w_full().flex_none().flex().items_center().gap(Theme::of(cx).space(Size::S))
            .child(Text::plain("result", message).grow(true).paint(tone).size(Size::S).lines(3))
            .child(close).into_any_element())
    }

    pub(in crate::fresh) fn start(&mut self, plugin: &str, cx: &mut Context<Self>) {
        let lang = Theme::of(cx).lang;
        let request = self.known.facts.card(plugin).and_then(|card| Switch::new(self, card, lang).start());
        if let Some(request) = request {
            return self.apply_switch(request, cx);
        }
        let hint = say(lang, ("请在插件列表里确认来源，再用卡片上的开关。", "Check the source in Plugins and use the switch on its card."));
        self.say_problem(Word::NotDone, &hint, cx);
    }
}
