use app_kernel::{Service, ServicePhase, Status, SwitchAction, SwitchError, SwitchReason, SwitchSnapshot};
use app_kit::{Lang, Size, Tone, badge::Badge, button::Button, toggle::Toggle};
use gpui::{AnyElement, App, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window, div};

use super::{FreshSettings, Place, Request, allowed, message, say};
use crate::{Card, Word, card_state::state, fresh::try_update::TryUpdate, spec::said};

pub(in crate::fresh) struct Switch {
    expected: Result<SwitchSnapshot, SwitchError>,
    place: Place,
    busy: bool,
    source: String,
    lang: Lang,
    pub(in crate::fresh) saved: Option<bool>,
    pub(in crate::fresh) status: Word,
    pub(in crate::fresh) tone: Tone,
    pub(in crate::fresh) description: SharedString,
}

impl Switch {
    pub(in crate::fresh) fn new(view: &FreshSettings, card: &Card, lang: Lang) -> Self {
        let expected = view.known.switch_for(card).cloned();
        let saved = view.known.saved_on(card);
        let busy = view.switch_busy(&card.plugin);
        let (mut status, mut tone, _) = state(card);
        let origin = expected.as_ref().ok();
        if origin.is_some_and(SwitchSnapshot::runtime_blocked) && saved == Some(true) {
            if origin.is_some_and(SwitchSnapshot::suspended)
                && matches!(&card.status, Status::Broken { why } if why != Status::NODE_UNAVAILABLE)
            {
                status = Word::StatePaused;
            } else {
                status = Word::NodeUnavailable;
            }
            tone = Tone::Warn;
        } else if status == Word::StateBroken {
            status = Word::PluginFailed;
        }
        let running = match status {
            Word::StateOff => say(lang, ("未运行", "Not running")),
            Word::StateNotNeeded => say(lang, ("暂时无需运行", "Not needed right now")),
            _ => status.shared(lang),
        };
        let reason = match origin.and_then(SwitchSnapshot::off) {
            Some(SwitchReason::User) => say(lang, ("手动停用", "Off by choice")),
            Some(SwitchReason::Paused) => Word::StatePaused.shared(lang),
            Some(SwitchReason::Faults) => Word::StateFaults.shared(lang),
            Some(SwitchReason::Revoked) => Word::StateRevoked.shared(lang),
            None => match saved {
                Some(true) => Word::ShownOn.shared(lang),
                Some(false) => Word::StateOff.shared(lang),
                None => say(lang, message::UNKNOWN),
            },
        };
        let mut description = reason.to_string();
        if reason != running && !(status == Word::StateOff && saved == Some(false)) {
            description.push_str(&format!(" · {running}"));
        }
        let extra = match &expected {
            _ if busy => Some(say(lang, ("正在处理", "Working…"))),
            Err(SwitchError::Busy) if matches!(card.status, Status::Updating) => None,
            Err(why) => Some(say(lang, message::error(*why))),
            Ok(snapshot) if snapshot.hunted() => Some(say(lang, message::error(SwitchError::Paused))),
            Ok(snapshot) if snapshot.paused() && status != Word::StatePaused => Some(Word::StatePaused.shared(lang)),
            _ => None,
        };
        if let Some(extra) = extra {
            description.push_str(&format!(" · {extra}"));
        }
        let maker = view.known.facts.maker_of(card);
        let version = if card.version.is_empty() { String::new() } else { format!(" · {}", card.version) };
        let source = format!("{} · {} · {}{version} · {}", card.plugin, Word::runtime(card.runtime).text(lang), maker.text(lang), said(&card.title, lang));
        Self {
            expected, place: Place::of(view), busy, source, lang, saved, status, tone,
            description: description.into(),
        }
    }

    fn request(&self, action: SwitchAction) -> Option<Request> {
        let expected = self.expected.as_ref().ok()?;
        (!self.busy && allowed(expected, action)).then(|| Request {
            expected: expected.clone(),
            action,
            place: self.place.clone(),
            service: None,
        })
    }

    pub(super) fn start(&self) -> Option<Request> {
        let expected = self.expected.as_ref().ok()?;
        let action = if expected.saved_on() && !expected.paused() { SwitchAction::Retry } else { SwitchAction::Enable };
        self.request(action)
    }

    fn name(&self, label: &str) -> SharedString {
        format!("{label} · {} · {}", self.source, self.description).into()
    }

    pub(in crate::fresh) fn toggle(&self, to: &WeakEntity<FreshSettings>) -> AnyElement {
        let Some(on) = self.saved else {
            let label = Word::PluginEditLocked.shared(self.lang);
            return div().id("unknown").role(Role::Status).aria_label(self.name(&label))
                .child(Badge::text(label).paint(Tone::Dim)).into_any_element();
        };
        let action = if on { SwitchAction::Disable } else { SwitchAction::Enable };
        let label = match self.expected.as_ref().ok().and_then(SwitchSnapshot::off) {
            Some(SwitchReason::Faults) => say(self.lang, ("重新启用", "Enable again")),
            _ => Word::PluginEnabled.shared(self.lang),
        };
        let name: SharedString = format!("{label} · {}", self.source).into();
        let hint = self.description.clone();
        let Some(request) = self.request(action) else {
            return Toggle::new("locked", name, on).bare().hint(hint).disabled(true).into_any_element();
        };
        Control { slot: "switch", request, to: to.clone(), name, kind: Kind::Toggle(on, hint) }.into_any_element()
    }

    fn button(&self, to: &WeakEntity<FreshSettings>, slot: &'static str, request: Request) -> AnyElement {
        let label = if request.expected.off() == Some(SwitchReason::Faults) {
            say(self.lang, ("重新启用", "Enable again"))
        } else if request.action == SwitchAction::Retry {
            say(self.lang, ("重试启动", "Retry start"))
        } else if request.expected.paused() {
            say(self.lang, ("恢复启用", "Resume"))
        } else {
            say(self.lang, ("启用", "Enable"))
        };
        Control { slot, request, to: to.clone(), name: self.name(&label), kind: Kind::Button(label) }.into_any_element()
    }

    pub(in crate::fresh) fn retry(&self, to: &WeakEntity<FreshSettings>) -> Option<AnyElement> {
        let expected = self.expected.as_ref().ok()?;
        let action = if expected.saved_on() && expected.paused() {
            SwitchAction::Enable
        } else {
            SwitchAction::Retry
        };
        Some(self.button(to, "restart", self.request(action)?))
    }

    pub(in crate::fresh) fn partner(
        &self, view: &FreshSettings, owner: &Card, service: &Service, to: &WeakEntity<FreshSettings>,
    ) -> Option<AnyElement> {
        if !matches!(service.phase, ServicePhase::Off | ServicePhase::Failed) {
            return None;
        }
        let mut request = self.request(SwitchAction::Enable)?;
        let owner = view.known.switch_for(owner).ok()?;
        request.service = Some((owner.clone(), service.clone()));
        Some(self.button(to, "partner", request))
    }
}

enum Kind {
    Toggle(bool, SharedString),
    Button(SharedString),
}

#[derive(IntoElement)]
struct Control {
    slot: &'static str,
    request: Request,
    to: WeakEntity<FreshSettings>,
    name: SharedString,
    kind: Kind,
}

impl RenderOnce for Control {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { slot, request, to, name, kind } = self;
        let state = window.use_keyed_state((gpui::ElementId::from(slot), "original"), cx, |_, _| (0usize, request.clone()));
        let (number, original) = state.update(cx, |state, _| {
            if state.1 != request {
                *state = (state.0 + 1, request);
            }
            state.clone()
        });
        let press = move |cx: &mut App| {
            if state.read(cx).0 == number {
                to.try_update(cx, |this, cx| this.apply_switch(original.clone(), cx));
            }
        };
        let id = (slot, number);
        let control = match kind {
            Kind::Toggle(on, hint) => Toggle::new(id, name, on).bare().hint(hint)
                .on_change(move |_, _, cx| press(cx)).into_any_element(),
            Kind::Button(label) => Button::new(id, label).name(name).size(Size::S)
                .on_press(move |_, cx| press(cx)).into_any_element(),
        };
        div().flex_none().flex().child(control).capture_key_down(|event, window, cx| {
            if event.is_held && matches!(event.keystroke.key.as_str(), "space" | "enter") {
                window.prevent_default();
                cx.stop_propagation();
            }
        })
    }
}
