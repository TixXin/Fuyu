mod follow;

use std::sync::{Arc, Mutex};

use app_kit::{
    Lang, Tone,
    form::{Control, Field, Value},
};
use gpui::{AppContext, Context, Window};

use super::{Change, FreshSettings, GENERAL, General, Outcome, Receipt, Setting, unread};
use crate::{
    AtLogin, LoginOutcome, LoginReceipt, LoginRequest, SaveId, SaveOutcome, SaveRequest, SaveTarget,
    Source, Word, fresh::try_update::TryUpdate, spec::text, startup, writes::lock,
};

#[cfg(test)]
mod tests;

pub(super) fn field(now: Option<AtLogin>, has_backend: bool, lang: Lang) -> Field {
    let (label, help) = match now {
        None if !has_backend => {
            return Field::new(
                startup::KEY,
                Word::AtLogin.shared(lang),
                Control::Status {
                    text: text(lang, "此副本不支持登录启动", "Unavailable for this copy"),
                    tone: Tone::Dim,
                },
            );
        }
        None => return unread(startup::KEY, Word::AtLogin, Word::LoginUnknown, lang),
        Some(AtLogin::On | AtLogin::Off) => {
            let control = Control::Toggle(now == Some(AtLogin::On));
            return Field::new(startup::KEY, Word::AtLogin.shared(lang), control).default(Value::Flag(false));
        }
        Some(AtLogin::Blocked) if cfg!(target_os = "macos") => (
            text(lang, "打开登录项", "Open Login Items"),
            Word::LoginPendingMac.shared(lang),
        ),
        Some(AtLogin::Blocked) => (
            text(lang, "重新启用", "Enable"),
            text(lang, "Windows 已在「启动应用」中停用浮屿", "Windows disabled Fuyu in Startup apps"),
        ),
        Some(AtLogin::Elsewhere) => (
            text(lang, "改用这份", "Use this copy"),
            text(lang, "登录时会打开另一份浮屿。切换后不能在这里撤销", "Another copy opens at login. You can’t undo the switch here"),
        ),
    };
    let control = Control::Button { label, tone: Tone::Accent, confirm: None };
    Field::new(startup::KEY, Word::AtLogin.shared(lang), control).help(help)
}

#[derive(Clone)]
pub(super) struct Order {
    pub(super) request: LoginRequest,
    change: Change,
    id: Option<SaveId>,
    visible: bool,
    checked: bool,
    sequence: Arc<Mutex<follow::Sequence>>,
}

impl Order {
    fn latest(&self, source: &dyn Source) -> bool {
        let Some(id) = &self.id else { return true };
        let Some(log) = source.save_issues() else { return false };
        let shown = log.view();
        let latest = shown.entries.iter().rev().find(|entry| entry.target == SaveTarget::AtLogin);
        latest.is_some_and(|entry| entry.id == *id && !id.superseded())
    }

    fn save(&self, source: &dyn Source, registration: Option<SaveRequest>) -> Option<LoginReceipt> {
        let saved = source.login_saves().filter(|_| self.latest(source)).map(|saves| saves.save_traced(&self.request));
        let wrote = saved.as_ref().is_some_and(|(_, wrote)| *wrote);
        let receipt = saved.map(|(receipt, _)| receipt);
        let latest = self.latest(source);
        let saves = source.login_saves();
        let mut sequence = lock(&self.sequence);
        let current = latest && self.id.as_ref().is_none_or(|id| !id.superseded())
            && saves.is_some_and(|saves| saves.is_current(&self.request));
        if wrote {
            sequence.wrote(self.change.to);
        }
        let outcome = sequence.record(self.change, receipt.as_ref(), current);
        if let Some(registration) = registration {
            registration.finish(outcome);
        }
        receipt
    }

    fn take(&self, source: &dyn Source, reply: LoginReceipt) -> Option<(Change, Receipt)> {
        if reply.request != self.request || !source.login_saves()?.take(&reply) {
            return None;
        }
        let mut change = self.change;
        let sequence = lock(&self.sequence);
        let result = match reply.result {
            LoginOutcome::Saved => Outcome::Saved(None),
            LoginOutcome::Unchanged if sequence.saved(change) => Outcome::Saved(None),
            LoginOutcome::Unchanged => Outcome::Unchanged,
            LoginOutcome::Superseded => return None,
            LoginOutcome::Changed => Outcome::Changed,
            LoginOutcome::Pending => Outcome::Pending,
            LoginOutcome::Unread => Outcome::Unread,
            LoginOutcome::Failed(why) => {
                change.from = sequence.before(change.from);
                Outcome::Failed(why)
            }
        };
        let now = reply.now.map(Setting::Login).ok_or_else(String::new);
        Some((change, Receipt { now, result }))
    }
}

impl General {
    fn changing_login(&self) -> Option<&Order> {
        self.login.as_ref().filter(|_| self.pending.contains(startup::KEY))
    }

    pub(in crate::fresh) fn dismiss_login(&mut self) {
        if let Some(order) = &mut self.login && self.pending.contains(startup::KEY) {
            order.visible = false;
        }
    }

    pub(super) fn preview_login(&self, field: &mut Field, lang: Lang) -> bool {
        let Some(order) = self.changing_login() else { return false };
        if !order.visible || !matches!(field.control, Control::Toggle(_)) {
            return false;
        }
        field.control = Control::Toggle(order.change.to == Setting::Login(AtLogin::On));
        field.default = None;
        if order.checked {
            return false;
        }
        field.title = format!("{} · {}", field.title, Word::SavingSetting.text(lang)).into();
        true
    }

    fn clear_login_feedback(&mut self) {
        self.undo.take_if(|undo| undo.to.key() == startup::KEY);
        self.older.retain(|undo| undo.to.key() != startup::KEY);
        self.notices.retain(|notice| notice.change.to.key() != startup::KEY);
    }
}

impl FreshSettings {
    pub(super) fn login_current(&self) -> bool {
        self.general.login.as_ref().is_none_or(|order| {
            self.source.login_saves().is_some_and(|saves| saves.is_current(&order.request))
                && order.id.as_ref().is_none_or(|id| {
                    !id.superseded() && self.issues.as_ref().is_some_and(|review| review.current(id, order.change))
                })
        })
    }

    pub(super) fn press_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.at != GENERAL || self.general.saving(startup::KEY) || self.general.reading.contains(startup::KEY) {
            return;
        }
        let now = self.known.facts.at_login;
        if now.is_none() && self.source.login_saves().is_none() {
            return;
        }
        if cfg!(target_os = "macos") && now == Some(AtLogin::Blocked) {
            if self.source.login_saves().is_some() {
                let source = Arc::clone(&self.source);
                cx.spawn_in(window, async move |this, cx| {
                    let opened = cx.background_spawn(async move {
                        source.login_saves().is_some_and(crate::LoginSaves::open_settings)
                    }).await;
                    if !opened {
                        this.try_update_in(cx, |this, window, cx| {
                            this.read_login(window, cx);
                        });
                    }
                }).detach();
                return;
            }
            self.read_login(window, cx);
            return;
        }
        if now.is_none() || self.general.awaiting_approval && now == Some(AtLogin::Blocked) {
            self.read_login(window, cx);
        } else if let Some(from @ (AtLogin::Blocked | AtLogin::Elsewhere)) = now {
            let change = Change { from: Setting::Login(from), to: Setting::Login(AtLogin::On), undo: false };
            self.save_general(change, window, cx);
        }
    }

    pub(in crate::fresh) fn restore_login(&mut self, value: &Value, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.loaded {
            return false;
        }
        let Value::Flag(on) = *value else { return false };
        let (from, to) = match (self.known.facts.at_login, on) {
            (Some(AtLogin::On), false) => (AtLogin::On, AtLogin::Off),
            (Some(AtLogin::Off), true) => (AtLogin::Off, AtLogin::On),
            _ => return false,
        };
        let change = Change { from: Setting::Login(from), to: Setting::Login(to), undo: false };
        let before = self.changes;
        if self.general.login.is_some() || self.source.login_saves().is_some() {
            self.submit_login(change, None, None, true, window, cx);
        } else {
            self.submit_general(change, None, window, cx);
        }
        self.changes != before
    }

    pub(super) fn submit_login(
        &mut self,
        change: Change,
        retry: Option<&SaveId>,
        batch: Option<u64>,
        checked: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let (Setting::Login(from), Setting::Login(to @ (AtLogin::On | AtLogin::Off))) = (change.from, change.to) else { return false };
        let previous = self.general.changing_login();
        if self.general.reading.contains(startup::KEY)
            || (cfg!(target_os = "macos") || self.general.awaiting_approval) && from == AtLogin::Blocked
            || matches!(from, AtLogin::Blocked | AtLogin::Elsewhere) && to != AtLogin::On
        {
            return false;
        }
        if let Some(previous) = previous {
            if checked || previous.checked || !previous.visible || self.at != GENERAL || previous.change.to == change.to
                || !matches!(previous.change.from, Setting::Login(AtLogin::On | AtLogin::Off))
            {
                return false;
            }
        } else if from == to || self.general.saving(startup::KEY) {
            return false;
        }
        let Some((order, registration)) = self.begin_login(change, retry, checked) else {
            if self.general.changing_login().is_some() {
                if !self.login_current() {
                    self.general.dismiss_login();
                }
                if self.at == GENERAL {
                    self.fill(window, cx);
                }
            } else {
                self.read_login(window, cx);
            }
            return false;
        };
        self.general.clear_login_feedback();
        self.general.login = Some(order.clone());
        let serial = if batch.is_some() {
            self.mark_general_pending(startup::KEY, window, cx)
        } else {
            self.start_general(order.change, window, cx)
        };
        let page = self.at.clone();
        let request = order.request.clone();
        self.save(
            move |source| order.save(source, registration),
            move |this, reply, window, cx| {
                let Some(order) = this.general.changing_login().filter(|order| order.request == request) else {
                    if let Some(batch) = batch {
                        this.general_reply(batch, change, SaveOutcome::Unknown, None, cx);
                    }
                    return;
                };
                let id = order.id.clone();
                let visible = order.visible && this.at == page;
                let receipt = reply
                    .filter(|_| this.login_current())
                    .and_then(|reply| order.take(this.source.as_ref(), reply));
                let Some((change, receipt)) = receipt else {
                    this.general.pending.remove(startup::KEY);
                    if let Some(batch) = batch {
                        this.general_reply(batch, change, SaveOutcome::Unknown, None, cx);
                    }
                    this.read_login(window, cx);
                    return;
                };
                if let Some(batch) = batch {
                    let outcome = receipt.outcome(change);
                    this.general.pending.remove(startup::KEY);
                    this.general.awaiting_approval = matches!(receipt.result, Outcome::Pending) && !cfg!(target_os = "macos");
                    receipt.apply(change.to, &mut this.known);
                    this.general_reply(batch, change, outcome, id, cx);
                    this.show_login(window, cx);
                    return;
                }
                if !visible {
                    this.general.pending.remove(startup::KEY);
                    if let (Some(id), Some(review)) = (id, &mut this.issues)
                        && let Some((current, word)) = super::feedback::warning_of(change, &receipt)
                    {
                        review.login_warning = Some((id, current, word));
                    }
                    this.general.awaiting_approval = matches!(receipt.result, Outcome::Pending) && !cfg!(target_os = "macos");
                    receipt.apply(change.to, &mut this.known);
                    this.show_login(window, cx);
                    return;
                }
                this.receive_general(change, receipt, id, this.changes == serial, window, cx);
            },
            window,
            cx,
        );
        true
    }
}
