use app_kit::{Lang, button::ConfirmEscape, input::{EditorFocus, editor_focus}};
use gpui::{Context, SharedString, Window};

use super::{Change, FreshSettings, Page, RESOLVE, Setting, Snapshot, Word, feedback::Action, pages};

pub(super) struct Cancelled {
    key: SharedString,
    revision: u64,
    event: ConfirmEscape,
}

impl Change {
    pub(super) fn decision_title(&self, snapshot: &Snapshot, lang: Lang) -> SharedString {
        let Setting::Source((plugin, id), _) = &self.target else {
            return self.target.title(snapshot, &self.from, lang);
        };
        let key = format!("{plugin}#{id}");
        let name = self.from.sources().unwrap_or_default().iter()
            .find(|offer| offer.key == key).map(|offer| offer.name(lang))
            .filter(|name| !name.trim().is_empty() && name != &key);
        let title = name.map(|name| format!("{name} · {key}")).unwrap_or(key);
        match self.runtime() {
            Some(kind) => format!("{title} · {}", kind.text(lang)).into(),
            None => title.into(),
        }
    }
}

impl Page {
    pub(super) fn action_id(&self, key: &SharedString, action: Action) -> SharedString {
        let revision = if action == Action::Apply {
            self.revision
        } else {
            self.focus.issue(key).map_or(self.revision, |issue| issue.revision)
        };
        format!("{key}/{revision}-{action:?}").into()
    }

    pub(super) fn cancellation(&self, snapshot: &Snapshot, lang: Lang) -> Option<(SharedString, SharedString)> {
        let cancelled = self.cancelled.as_ref()?;
        if cancelled.revision != self.revision || cancelled.event.target().is_none() {
            return None;
        }
        let change = &self.attempts.get(&cancelled.key)?.change;
        let text = Word::notice_cancelled(lang);
        let title = change.decision_title(snapshot, lang);
        let spoken = SharedString::from(format!("{text} · {title}"));
        let short = match (&change.target, change.runtime()) {
            (Setting::Source((plugin, id), _), Some(kind)) => {
                format!("{text} · {plugin}#{id} · {}", kind.text(lang)).into()
            }
            _ => spoken.clone(),
        };
        Some((short, spoken))
    }
}

impl FreshSettings {
    pub(super) fn cancelled_notice(
        &mut self, key: &SharedString, revision: u64, event: ConfirmEscape,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        let page = &self.notices;
        let snapshot = &self.known.notices;
        let row = SharedString::from(format!("{RESOLVE}{key}"));
        if self.window != window.window_handle() || !pages::is_notices(&self.at)
            || page.revision != revision || page.reading || !self.rows.contains(&row)
            || page.attempts.get(key).is_none_or(|attempt| page.choices(key, attempt, snapshot).1 != Some(Action::Apply))
        {
            return;
        }
        let Some(target) = event.target().filter(|target| target.is_rendered(window)) else { return };
        let other = event.focused_question.as_ref().is_some_and(|id| {
            page.attempts.keys().any(|other| other != key && *id == gpui::ElementId::from(page.action_id(other, Action::Apply)))
        });
        if other && editor_focus(window, cx) == EditorFocus::Control
            && cx.active_window().is_none_or(|active| active == self.window)
            && !self.asking_quit && !self.options && !self.sides.read(cx).is_drawer_open()
            && !window.has_active_prompt() && !window.has_pending_keystrokes() && !app_kit::has_open_popup(cx)
        {
            window.focus(&target, cx);
            self.form.update(cx, |form, cx| form.point(row, Some(self.scroll.clone()), cx));
        }
        self.notices.cancelled = Some(Cancelled { key: key.clone(), revision, event });
        cx.notify();
    }
}
