mod feedback;
mod history;

use std::sync::Arc;

use app_kit::{Theme, form::{Control, Section, Value}};
use app_shell_core::settings::{APART, LookSettings, Side};
use gpui::{App, Context, EntityId, SharedString, Window};

use super::{Dress, FreshSettings, pages};
use crate::{
    LookError, LookSnapshot, Word,
    desk::side_edit::{SideAction, SidePlan, SideReceipt, SideSave, SideUndo},
    look, row::say,
};
use feedback::{Message, Outcome};
use history::Step;

pub(in crate::fresh) fn field_key(row: &str) -> &str {
    row.split_once('/').filter(|(id, _)| id.starts_with("peek-") || id.starts_with("closed-"))
        .map_or(row, |(_, key)| key)
}

pub(in crate::fresh) fn apart(key: &str) -> bool {
    key.strip_prefix(look::PREFIX).is_some_and(|name| APART.contains(&name))
}

#[derive(Default)]
pub(in crate::fresh) struct State {
    pub(in crate::fresh) original: Option<Arc<LookSnapshot>>,
    pub(in crate::fresh) visit: u64,
    stack: u64,
    pending: Vec<Pending>,
    steps: Vec<Step>,
    messages: Vec<Message>,
}

impl State {
    pub(in crate::fresh) fn busy(&self) -> bool {
        !self.pending.is_empty()
    }

    pub(in crate::fresh) fn waits(&self, side: Side) -> bool {
        self.pending.iter().any(|item| item.target.side == side || item.undo())
    }

    pub(in crate::fresh) fn leave_stack(&mut self) {
        self.stack += 1;
        self.steps.clear();
        self.messages.clear();
    }
}

pub(super) struct Drawn {
    pub(super) visit: u64,
    pub(super) stamp: u64,
    side: Side,
    form: EntityId,
    original: Option<Arc<LookSnapshot>>,
}

#[derive(Clone)]
enum Change {
    Card(Dress),
    Field(SharedString, Option<Value>),
}

#[derive(Clone)]
struct Target {
    side: Side,
    change: Change,
}

impl Target {
    fn plan(&self, original: &LookSnapshot) -> Result<SidePlan, LookError> {
        let action = match &self.change {
            Change::Card(dress) => (*dress).into(),
            Change::Field(key, Some(value)) => SideAction::Set(key, value),
            Change::Field(key, None) => SideAction::Follow(key),
        };
        original.plan_side(self.side, action)
    }

    fn preview(&self, look: &mut LookSettings) {
        match &self.change {
            Change::Card(dress) => look.change(self.side, |own| dress.put_on(own)),
            Change::Field(key, Some(value)) => look.change(self.side, |own| { look::store(own, key, value); }),
            Change::Field(key, None) => {
                if let Some(name) = key.strip_prefix(look::PREFIX) {
                    look.follow(self.side, name);
                }
            }
        }
    }
}

struct Pending {
    serial: u64,
    stack: u64,
    target: Target,
    basis: Basis,
}

fn apply_preview(control: &mut Control, value: &Value) {
    match (control, value) {
        (Control::Toggle(now), Value::Flag(next)) => *now = *next,
        (Control::Slider { value: now, .. }, Value::Number(next)) => *now = *next,
        (
            Control::Choice { value: now, .. }
            | Control::Select { value: now, .. }
            | Control::Color { value: now }
            | Control::AutoColor { value: now },
            Value::Text(next),
        ) => *now = next.clone(),
        _ => {}
    }
}

enum Basis {
    Apply(Box<LookSettings>),
    Undo(u64),
}

impl Pending {
    fn undo(&self) -> bool {
        matches!(self.basis, Basis::Undo(_))
    }
}

enum Work {
    Apply(Box<SidePlan>),
    Undo(SideUndo),
}

impl Work {
    fn run(self, source: &dyn crate::Source) -> (SideReceipt, Option<SideUndo>) {
        let receipt = match self {
            Self::Apply(plan) => plan.save(source),
            Self::Undo(step) => {
                let latest = source.read_look();
                if !latest.as_ref().is_ok_and(|now| step.is_current(now)) {
                    let error = latest.as_ref().err().copied().unwrap_or(LookError::Conflict);
                    return (SideReceipt { result: SideSave::Rejected(error), latest }, Some(step));
                }
                step.undo()
            }
        };
        (receipt, None)
    }
}

impl FreshSettings {
    pub(super) fn dress_id(&self, id: &str) -> SharedString {
        let side = self.side_shown();
        if side == Side::Open {
            return id.to_owned().into();
        }
        format!("{side:?}-{}-{id}", self.appearance.sides.visit).into()
    }

    pub(super) fn dress_target(&self) -> Drawn {
        Drawn {
            visit: self.appearance.sides.visit,
            stamp: self.known.stamp,
            side: self.side_shown(),
            form: self.form.entity_id(),
            original: self.appearance.sides.original.clone(),
        }
    }

    pub(super) fn press_dress(&mut self, shown: &Drawn, dress: Dress, window: &mut Window, cx: &mut Context<Self>) {
        let side = shown.side;
        if !pages::is_look(&self.at) || self.side_shown() != side || self.appearance.sides.visit != shown.visit
            || self.known.stamp != shown.stamp || self.form.entity_id() != shown.form
        {
            return;
        }
        if side == Side::Open {
            if !self.appearance.sides.busy() {
                self.choose_dress(dress, window, cx);
            }
            return;
        }
        let Some(original) = &shown.original else { return };
        if !self.accepts_side(side) || self.wears(dress, &original.settings().on(side)) {
            return;
        }
        let target = Target { side, change: Change::Card(dress) };
        self.submit_side(target, original, window, cx);
    }

    pub(super) fn preview_side(&self, look: &mut LookSettings) {
        let state = &self.appearance.sides;
        let side = self.side_shown();
        if let Some(target) = state.messages.iter().rev()
            .find(|m| m.side == side && m.stamp == self.known.stamp)
            .and_then(|m| m.target.as_ref())
        {
            target.preview(look);
        }
        if let Some(item) = state.pending.iter().rfind(|item| {
            item.stack == state.stack && item.target.side == side && !item.undo()
        }) {
            item.target.preview(look);
        }
    }

    fn pending_side_look(&self, side: Side, original: &LookSettings) -> Option<LookSettings> {
        let state = &self.appearance.sides;
        let saved = state.messages.iter().rev()
            .find(|m| m.side == side && m.stamp == self.known.stamp)
            .and_then(|m| m.target.as_ref());
        let pending = state.pending.iter().rfind(|item| {
            item.stack == state.stack && item.target.side == side && !item.undo()
        });
        if saved.is_none() && pending.is_none() {
            return None;
        }
        let mut preview = original.clone();
        if let Some(target) = saved {
            target.preview(&mut preview);
        }
        if let Some(item) = pending {
            item.target.preview(&mut preview);
        }
        Some(preview)
    }

    pub(in crate::fresh) fn accepts_side(&self, side: Side) -> bool {
        let sides = &self.appearance.sides;
        let behind = sides.pending.iter().any(|item| item.stack == sides.stack && item.target.side != side);
        self.loaded && self.flushing.is_none() && side != Side::Open && self.side_shown() == side
            && self.stage.pending_edits == sides.pending.len()
            && !(behind && sides.messages.iter().any(|m| m.side == side && m.stamp == self.known.stamp))
            && self.appearance.side_ready(side, behind)
            && (!self.worn.busy() || behind && self.theme_pending().is_none())
    }

    pub(in crate::fresh) fn accepts_side_while_reading(&self, side: Side) -> bool {
        let sides = &self.appearance.sides;
        let behind = sides.pending.iter().any(|item| item.stack == sides.stack && item.target.side != side);
        self.loaded && self.flushing.is_none() && side != Side::Open && self.side_shown() == side
            && self.stage.pending_edits == sides.pending.len()
            && !(behind && sides.messages.iter().any(|m| m.side == side && m.stamp == self.known.stamp))
            && self.appearance.side_ready(side, true)
            && !self.worn.is_saving()
    }

    pub(super) fn bind_side_fields(&self, sections: &mut [Section], cx: &App) {
        let side = self.side_shown();
        if side == Side::Open || !pages::is_look(&self.at) {
            return;
        }
        let Some(original) = self.known.look.snapshot() else { return };
        let lang = Theme::of(cx).lang;
        let prefix = if side == Side::Peek { "peek" } else { "closed" };
        let sides = &self.appearance.sides;
        let ready = self.accepts_side(side);
        let reading_slide = !ready && self.accepts_side_while_reading(side);
        let preview = (!ready).then(|| self.pending_side_look(side, original.settings())).flatten();
        let preview_values = preview.as_ref().map(|look| {
            crate::look::sections(&look.on(side), &[], lang).into_iter()
                .flat_map(|section| section.fields)
                .filter_map(|field| Some((field.key, field.control.value()?)))
                .collect::<std::collections::HashMap<_, _>>()
        });
        let default_hint = say(("已指定此值。还原后跟随默认设置。", "Value set manually. Reset to follow the default."), lang);
        for field in sections.iter_mut().flat_map(|section| &mut section.fields).filter(|field| apart(&field.key)) {
            let key = field.key.clone();
            let row_key: SharedString = format!("{prefix}-{}/{key}", sides.visit).into();
            let active_slide = reading_slide && self.appearance.has_active_side_slide(&row_key, self.form.entity_id(), side);
            let reading = field.blocked == Word::ReadingSetting.text(lang);
            if (ready || active_slide) && reading {
                field.blocked = SharedString::default();
            } else if !ready && !active_slide && (reading || field.blocked.is_empty()) {
                let saving = sides.waits(side) || sides.busy() || self.stage.pending_edits > 0 || self.worn.busy();
                field.blocked = if saving { Word::SavingSetting.shared(lang) } else { Word::ReadingSetting.shared(lang) };
            }
            if !ready && !active_slide
                && let Some(value) = preview_values.as_ref().and_then(|values| values.get(&key))
            {
                apply_preview(&mut field.control, value);
            }
            if let Ok(value) = original.value(&key) {
                field.default = Some(value);
            }
            if let Control::Color { value } = &field.control {
                field.control = Control::AutoColor { value: value.clone() };
            }
            if field.help.ends_with(default_hint.as_ref()) {
                field.help = field.help.trim_end_matches(default_hint.as_ref()).trim_end().to_owned().into();
            }
            if !field.changed() && field.blocked.is_empty() && field.default.is_some()
                && let Some(name) = key.strip_prefix(look::PREFIX)
                && crate::fresh::appearance::side_override(original.settings(), side, name)
            {
                let hint = say(("已单独指定。还原后跟随展开。", "Set separately. Reset to follow Open."), lang);
                field.help = if field.help.is_empty() { hint } else { format!("{}\n{hint}", field.help).into() };
            }
            field.key = row_key;
        }
    }

    pub(in crate::fresh) fn edit_side(
        &mut self, side: Side, original: &LookSnapshot, key: &str, value: Option<Value>,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        if value.as_ref().is_some_and(|value| original.on(side).value(key).as_ref() == Ok(value)) {
            return;
        }
        let target = Target { side, change: Change::Field(key.to_owned().into(), value) };
        self.submit_side(target, original, window, cx);
    }

    fn submit_side(&mut self, target: Target, original: &LookSnapshot, window: &mut Window, cx: &mut Context<Self>) {
        match target.plan(original) {
            Ok(plan) => {
                if let Change::Card(dress) = target.change {
                    self.worn.reveal.set(Some(dress));
                }
                let basis = Basis::Apply(Box::new(original.settings().clone()));
                self.save_side(target, basis, Work::Apply(Box::new(plan)), window, cx);
            }
            Err(error) => {
                let lang = Theme::of(cx).lang;
                let reason = feedback::rejected(error, false);
                self.say_problem_of(&target.label(lang), Word::NotSaved, &say(reason, lang), cx);
                self.fill(window, cx);
            }
        }
    }

    fn save_side(&mut self, target: Target, basis: Basis, work: Work, window: &mut Window, cx: &mut Context<Self>) {
        self.changes += 1;
        let serial = self.changes;
        let sides = &mut self.appearance.sides;
        sides.messages.retain(|item| item.side != target.side);
        sides.pending.push(Pending { serial, stack: sides.stack, target, basis });
        self.stage.pending_edits += 1;
        self.show_tried(None, cx);
        self.save(move |source| work.run(source), move |this, (receipt, retained), _, cx| {
            this.side_reply(serial, receipt, retained, cx);
        }, window, cx);
        self.fill(window, cx);
        cx.notify();
    }

    fn side_reply(&mut self, serial: u64, receipt: SideReceipt, retained: Option<SideUndo>, cx: &mut Context<Self>) {
        let state = &mut self.appearance.sides;
        let Some(index) = state.pending.iter().position(|p| p.serial == serial) else { return };
        let item = state.pending.remove(index);
        self.stage.pending_edits -= 1;
        let here = item.stack == state.stack && pages::is_tab(&self.at) && self.flushing.is_none();
        let outcome = self.accept_receipt(&item, receipt, retained, here);
        if here {
            self.appearance.sides.messages.push(Message::new(&item, self.known.stamp, outcome));
        } else if outcome.problem() && self.problem.is_none() {
            let lang = Theme::of(cx).lang;
            self.problem = Some(crate::fresh::changes::Problem {
                what: item.target.label(lang),
                why: outcome.words(lang, item.undo()),
                is_note: false,
            });
        }
        if !self.appearance.sides.busy() && self.flushing.is_none() {
            self.reload(cx);
        }
        cx.notify();
    }
}
