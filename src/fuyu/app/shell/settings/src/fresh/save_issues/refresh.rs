use std::sync::Arc;

use app_kernel::Preferences;
use app_shell_core::settings::Language;
use gpui::{AppContext, Context, Window};

use super::{FreshSettings, GENERAL, Known, Review, SaveSnapshot, SaveTarget, attention, field};
use crate::{AtLogin, Source};

#[cfg(test)]
mod tests;

pub(super) enum Refresh {
    None,
    General,
    All,
}

impl Review {
    pub(super) fn refresh(&self, shown: &SaveSnapshot, completed: u64, reload: u64) -> Refresh {
        if completed <= self.completed {
            return Refresh::None;
        }
        let recent = |entry: &crate::SaveIssue| {
            entry.id.completion().is_some_and(|(at, _)| at > self.completed && at <= completed)
        };
        if reload > self.completed {
            let mut entries = shown.entries.iter().chain(&self.shown.entries);
            if entries.any(|entry| recent(entry) && field(&entry.target).is_none()) {
                return Refresh::All;
            }
            return Refresh::General;
        }
        if self.refreshing.is_some() || shown.entries.iter().filter(attention).any(recent) {
            return Refresh::General;
        }
        Refresh::None
    }
}

struct General {
    language: Language,
    language_error: Option<String>,
    island_off: bool,
    visibility_error: Option<String>,
    login: Option<Option<AtLogin>>,
}

impl General {
    fn read(source: &dyn Source, kept: &Preferences, check_login: bool) -> Self {
        let (language, language_error) = source.language();
        let island_off = source.island_off();
        let visibility_error = kept.get::<bool>("island_off").err();
        let login = check_login.then(|| match source.login_saves() {
            Some(saves) => saves.now(),
            None => source.facts().at_login,
        });
        Self { language, language_error, island_off, visibility_error, login }
    }

    fn apply(self, known: &mut Known) {
        known.language = self.language;
        known.language_error = self.language_error;
        known.island_off = self.island_off;
        known.visibility_error = self.visibility_error;
        if let Some(login) = self.login && known.facts.at_login != login {
            Arc::make_mut(&mut known.facts).at_login = login;
        }
    }
}

impl FreshSettings {
    pub(super) fn refresh_saves(&mut self, refresh: Refresh, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = &mut self.issues else { return };
        if matches!(refresh, Refresh::None) {
            return;
        }
        review.checking = true;
        let request = self.reading.get();
        if matches!(refresh, Refresh::All) || !self.loaded || !self.plugin_edit.has_read(request) {
            self.reload(cx);
            return;
        }
        let check_login = self.known.facts.at_login == Some(AtLogin::Blocked)
            || review.shown.omitted > 0
            || review.shown.entries.iter().any(|entry| entry.target == SaveTarget::AtLogin);
        let completed = review.completed;
        let source = Arc::clone(&self.source);
        let kept = self.kept.clone();
        let (writing, changes) = (self.writing.clone(), self.changes);
        review.refreshing = Some(cx.spawn_in(window, async move |this, cx| {
            writing.await;
            let latest = cx.background_spawn(async move { General::read(&*source, &kept, check_login) }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(review) = &mut this.issues else { return };
                if this.reading.get() != request || review.completed != completed {
                    return;
                }
                if this.changes != changes {
                    this.refresh_saves(Refresh::General, window, cx);
                    return;
                }
                let was_off = this.known.island_off;
                latest.apply(&mut this.known);
                this.general.reloaded(&this.known);
                review.read(&this.known);
                if this.at == GENERAL {
                    this.fill(window, cx);
                } else if was_off != this.known.island_off {
                    this.show_beside(window, cx);
                }
                this.panels.look_again(cx);
                cx.notify();
            });
        }));
    }
}
