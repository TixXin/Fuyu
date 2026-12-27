use app_kit::Lang;
use gpui::{Context, Window};

use super::{SettingsWindow, Work};
use crate::{AtLogin, LoginOutcome, LoginReceipt, LoginRequest, Word};

pub(super) enum Edit {
    Waiting(LoginRequest),
    Notice {
        request: LoginRequest,
        now: Option<AtLogin>,
        word: Word,
        lang: Lang,
    },
}

fn failure(why: &str) -> Word {
    match why {
        "autostart command exceeds 260 UTF-16 characters" => Word::LoginPathLong,
        "executable path is not valid UTF-8" | "executable path contains invalid characters" => {
            Word::LoginPathInvalid
        }
        _ if cfg!(target_os = "macos") => Word::LoginFailedMac,
        _ => Word::LoginFailed,
    }
}

pub(super) fn closed(reply: Option<LoginReceipt>) {
    if matches!(reply.map(|receipt| receipt.result), Some(LoginOutcome::Failed(_) | LoginOutcome::Unread) | None) {
        log::warn!("settings: could not confirm startup while the window closed");
    }
}

impl SettingsWindow {
    pub(super) fn open_at_login(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(from) = self.facts.at_login else { return };
        let work = if let Some(saves) = self.source.login_saves() {
            let request = saves.begin(from, on);
            self.login_edit = Some(Edit::Waiting(request.clone()));
            Work::Login(request)
        } else {
            Work::Local(Box::new(move |source| source.set_at_login(on).map(|()| None)))
        };
        self.facts.at_login = Some(if on { AtLogin::On } else { AtLogin::Off });
        self.enqueue(window, cx, work);
        self.reload(window, cx);
    }

    pub(super) fn receive_login(
        &mut self, reply: Option<LoginReceipt>, window: &mut Window, cx: &mut Context<Self>,
    ) -> bool {
        let Some(receipt) = reply else { return false };
        let Some(Edit::Waiting(request)) = &self.login_edit else { return true };
        if request != &receipt.request {
            return true;
        }
        let Some(saves) = self.source.login_saves() else { return false };
        if !saves.take(&receipt) {
            if !saves.is_current(request) {
                self.login_edit = None;
            }
            return true;
        }
        let warning = match receipt.result {
            LoginOutcome::Saved | LoginOutcome::Unchanged => None,
            LoginOutcome::Superseded => return true,
            LoginOutcome::Changed => Some(Word::ChangedOutside),
            LoginOutcome::Pending if cfg!(target_os = "macos") => Some(Word::LoginPendingMac),
            LoginOutcome::Pending => Some(Word::LoginPending),
            LoginOutcome::Unread => Some(Word::LoginUnknown),
            LoginOutcome::Failed(_) if receipt.now.is_none() => Some(Word::SaveUnconfirmed),
            LoginOutcome::Failed(why) => Some(failure(&why)),
        };
        self.facts.at_login = receipt.now;
        self.login_edit = None;
        if let Some(word) = warning && self.problem.is_none() {
            self.problem = Some(word.shared(self.lang));
            self.login_edit = Some(Edit::Notice { request: receipt.request, now: receipt.now, word, lang: self.lang });
        }
        self.rebuild(window, cx);
        warning.is_none()
    }

    pub(super) fn refresh_login_notice(&mut self) {
        let Some(Edit::Notice { request, now, word, lang }) = &mut self.login_edit else { return };
        if self.problem.as_deref() != Some(word.text(*lang)) {
            self.login_edit = None;
        } else if self.facts.at_login != *now
            || !self.source.login_saves().is_some_and(|saves| saves.is_current(request))
        {
            self.problem = None;
            self.login_edit = None;
        } else if *lang != self.lang {
            *lang = self.lang;
            self.problem = Some(word.shared(self.lang));
        }
    }
}

#[cfg(test)]
mod tests;
