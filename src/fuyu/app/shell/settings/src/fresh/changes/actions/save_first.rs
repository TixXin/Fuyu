mod editing;

use app_kit::{Theme, form::FormEvent};

pub(super) use editing::Editing;

use super::{
    Actions, Context, Control, EditorFocus, Entity, FormSpec, FreshSettings, Installations, Lang,
    Origin, Request, SharedString, State, Window, Word, editor_focus, spec, unique,
};

pub(super) struct Waiting {
    origin: Entity<Origin>,
    read: u64,
    serial: u64,
}

pub(super) fn not_run(lang: Lang) -> SharedString {
    spec::text(lang, "未执行，请核对设置后重试", "Not run. Check settings and try again.")
}

impl Actions {
    pub(super) fn cancel_waits(&mut self, matches: impl Fn(&str) -> bool) -> bool {
        let mut canceled = false;
        for request in self.requests.values_mut() {
            if matches!(request.state, State::Saving(_)) && matches(&request.action.plugin) {
                request.state = State::NotRun;
                canceled = true;
            }
        }
        canceled
    }
}

impl FreshSettings {
    pub(super) fn action_incomplete(&mut self, cx: &mut Context<Self>) {
        self.say_problem(Word::NotDone, &not_run(Theme::of(cx).lang), cx);
    }

    pub(super) fn check_waits(
        &mut self, made: &FormSpec, states: &std::cell::OnceCell<Option<Installations>>, cx: &Context<Self>,
    ) {
        let mut stale = Vec::new();
        for (key, request) in &self.actions.requests {
            let State::Saving(wait) = &request.state else { continue };
            let row = unique(made.sections.iter().flat_map(|s| &s.fields).filter(|row| row.key == *key));
            let current = states.get_or_init(|| {
                Installations::read(self.source.as_ref(), self.plugin_form.kernel.as_deref()?)
            });
            if !row.is_some_and(|row| row.blocked.is_empty() && matches!(row.control, Control::Run { .. }))
                || wait.read != self.reading.get()
                || self.actions.unchecked(&request.action.plugin)
                || self.action_progress(&request.action.plugin, cx).is_none_or(|(serial, _)| serial != wait.serial)
                || current.as_ref().and_then(|states| wait.origin.read(cx).checked(self, states)).is_none()
            {
                stale.push(key.clone());
            }
        }
        for key in stale {
            if let Some(request) = self.actions.requests.get_mut(&key) {
                request.state = State::NotRun;
            }
        }
    }

    pub(super) fn save_before_action(
        &mut self, target: &Entity<Origin>, window: &mut Window, cx: &mut Context<Self>,
    ) -> bool {
        let origin = target.read(cx);
        let plugin = origin.action.plugin.clone();
        let key = origin.key.clone();
        let active = self.plugin_form.kernel.as_deref()
            .and_then(|kernel| Installations::read(self.source.as_ref(), kernel))
            .is_some_and(|states| origin.checked(self, &states).is_some());
        if !active || self.actions.unchecked(&plugin) || editor_focus(window, cx) == EditorFocus::Composing || window.has_active_prompt()
            || self.flushing.is_some() || self.asking_quit || !self.plugin_edit.has_read(self.reading.get())
        {
            self.action_incomplete(cx);
            return false;
        }
        let inputs: Vec<_> = self.plugin_form.typed.iter()
            .filter(|(key, _)| spec::parts(key).is_some_and(|(id, _)| id == plugin))
            .map(|(key, value)| (key.clone(), value.clone())).collect();
        for (key, value) in inputs {
            if !self.action_input(&key, &value) {
                self.action_incomplete(cx);
                return false;
            }
            self.hear(&self.form.clone(), &FormEvent::Change { key, value }, window, cx);
        }
        let state = match self.action_progress(&plugin, cx) {
            Some((_, true)) if self.actions.ready.get(&key) == Some(target) => return true,
            Some((serial, false)) if self.actions.ready.get(&key) == Some(target) => {
                State::Saving(Waiting { origin: target.clone(), read: self.reading.get(), serial })
            }
            _ => State::NotRun,
        };
        self.actions.next += 1;
        self.actions.requests.insert(key, Request {
            action: target.read(cx).action.clone(), number: self.actions.next, state,
        });
        self.fill(window, cx);
        cx.notify();
        false
    }

    pub(in crate::fresh) fn action_receipt(
        &mut self, plugin: &str, serial: u64, success: bool, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let mut ready = Vec::new();
        let mut changed = false;
        for request in self.actions.requests.values_mut() {
            let State::Saving(wait) = &request.state else { continue };
            if request.action.plugin != plugin || serial > wait.serial { continue; }
            if success && serial < wait.serial { continue; }
            if success && wait.read == self.reading.get() {
                ready.push(wait.origin.clone());
            }
            request.state = State::NotRun;
            changed = true;
        }
        if !changed { return; }
        if !ready.is_empty() && self.window == window.window_handle() && !window.has_active_prompt()
            && !self.actions.unchecked(plugin)
            && editor_focus(window, cx) != EditorFocus::Composing
            && self.action_progress(plugin, cx) == Some((serial, true))
        {
            for target in ready {
                self.dispatch_action(&target, window, cx);
            }
            return;
        }
        self.fill(window, cx);
        cx.notify();
    }
}
