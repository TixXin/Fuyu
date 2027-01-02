use std::{cell::Cell, rc::Rc};

use app_kit::form::FormTyped;
use gpui::{App, Context, SharedString, Subscription, WeakFocusHandle, Window};

use super::{FreshSettings, Target, needs_plugin};
use crate::widget_target::CheckedVisit;

pub(in crate::fresh) enum Later {
    Plain(Target),
    Checked(Box<Waiting>),
}

pub(in crate::fresh) struct Waiting {
    visit: CheckedVisit,
    landed: Option<(SharedString, SharedString)>,
    focus: Option<WeakFocusHandle>,
    changes: u64,
    interrupted: Rc<Cell<bool>>,
    _keys: Subscription,
    _typed: Subscription,
}

impl Waiting {
    fn new(
        view: &FreshSettings, visit: CheckedVisit, landed: Option<(SharedString, SharedString)>,
        window: &Window, cx: &mut Context<FreshSettings>,
    ) -> Self {
        let focus = window.focused(cx).map(|handle| handle.downgrade());
        let here = window.window_handle();
        let interrupted = Rc::new(Cell::new(false));
        let keys = interrupted.clone();
        let typed = interrupted.clone();
        Self {
            visit, landed, focus, changes: view.changes, interrupted,
            _keys: cx.intercept_keystrokes(move |_, window, _| {
                if window.window_handle() == here {
                    keys.set(true);
                }
            }),
            _typed: cx.subscribe(&view.form, move |_, _, event: &FormTyped, _| {
                if event.value.is_some() {
                    typed.set(true);
                }
            }),
        }
    }

    fn uninterrupted(&self, view: &FreshSettings, window: &Window, cx: &App) -> bool {
        !self.interrupted.get() && self.changes == view.changes && !window.has_active_prompt()
            && self.focus == window.focused(cx).map(|handle| handle.downgrade())
    }
}

impl FreshSettings {
    fn accepts(&self, visit: &CheckedVisit, cx: &App) -> bool {
        self.flushing.is_none() && !self.asking_quit
            && needs_plugin(&visit.target).is_some_and(|id| visit.valid(id, &*self.source, cx))
    }

    fn has_original_page(&self, visit: &CheckedVisit) -> bool {
        let Some(id) = needs_plugin(&visit.target) else { return false };
        let facts = &self.known.facts;
        let Some(card) = facts.card(id) else { return false };
        if !self.loaded || !self.plugin_edit.has_read(self.reading.get())
            || card.runtime != visit.owner.runtime || visit.owner.version.as_deref() != Some(&card.version)
        {
            return false;
        }
        let mut entries = facts.entries.iter().filter(|entry| entry.plugin == id);
        if let Some(entry) = entries.next() {
            return entries.next().is_none() && entry.values.read_owner.upgrade()
                .is_some_and(|manifest| visit.owner.matches_manifest(&manifest) == Some(true));
        }
        let Some(kernel) = &self.plugin_form.kernel else { return false };
        let Ok(shown) = self.known.switch_for(card) else { return false };
        kernel.plugins_with_switches().iter().any(|(plugin, snapshot)| {
            plugin.id.as_ref() == id && shown.same_installation(snapshot)
                && plugin.manifest.as_ref().is_some_and(|manifest| visit.owner.matches_manifest(manifest) == Some(true))
        })
    }

    pub fn visit_checked(&mut self, visit: CheckedVisit, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let ready = self.has_original_page(&visit);
        let landed = if ready {
            if !self.turn_checked(&visit, window, cx) {
                return false;
            }
            self.cancel_locate_focus();
            self.wanted.take().map(|point| (self.at.clone(), point))
        } else {
            if !self.accepts(&visit, cx) {
                return false;
            }
            self.wanted = None;
            self.cancel_locate_focus();
            self.land(window, cx);
            None
        };
        self.later = (!ready || landed.is_some())
            .then(|| Later::Checked(Box::new(Waiting::new(self, visit, landed, window, cx))));
        self.reload(cx);
        true
    }

    fn turn_checked(&mut self, visit: &CheckedVisit, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.accepts(visit, cx) {
            return false;
        }
        self.land(window, cx);
        self.turn_to(&visit.target, window, cx);
        true
    }

    pub(super) fn arrive_checked(&mut self, waiting: Waiting, window: &mut Window, cx: &mut Context<Self>) {
        if !waiting.uninterrupted(self, window, cx) || !self.has_original_page(&waiting.visit) {
            return;
        }
        let visit = waiting.visit;
        let (page, point) = match waiting.landed {
            Some((page, point)) => (page, Some(point)),
            None if self.turn_checked(&visit, window, cx) => (self.at.clone(), self.wanted.take()),
            None => return,
        };
        if let Some(point) = point
            && self.at == page && self.accepts(&visit, cx)
        {
            self.wanted = Some(point);
            self.point_wanted(window, cx);
        }
    }
}

#[cfg(test)]
mod tests;
