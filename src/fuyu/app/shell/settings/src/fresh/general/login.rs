use app_kit::{
    Lang, Tone,
    form::{Control, Field, Value},
};
use gpui::{AppContext, Context, Window};

use super::{Change, FreshSettings, GENERAL, General, Outcome, Receipt, Setting, unread};
use crate::{
    AtLogin, LoginOutcome, LoginReceipt, LoginRequest, SaveId, SaveOutcome, SaveRequest, SaveTarget,
    Source, Word, fresh::try_update::TryUpdate, spec::text, startup,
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
}

impl Order {
    fn latest(&self, source: &dyn Source) -> bool {
        let Some(id) = &self.id else { return true };
        let Some(log) = source.save_issues() else { return false };
        let shown = log.view();
        let latest = shown.entries.iter().rev().find(|entry| entry.target == SaveTarget::AtLogin);
        latest.is_some_and(|entry| entry.id == *id)
    }

    fn save(&self, source: &dyn Source, registration: Option<SaveRequest>) -> Option<LoginReceipt> {
        let saves = source.login_saves();
        let receipt = saves.filter(|_| self.latest(source)).map(|saves| saves.save(&self.request));
        let current = saves.is_some_and(|saves| saves.is_current(&self.request)) && self.latest(source);
        if let Some(registration) = registration {
            let outcome = match receipt.as_ref().map(|reply| &reply.result) {
                _ if !current => SaveOutcome::Cancelled,
                Some(LoginOutcome::Saved) => SaveOutcome::Saved,
                None | Some(LoginOutcome::Superseded | LoginOutcome::Unchanged) => SaveOutcome::Cancelled,
                _ => SaveOutcome::NeedsCheck,
            };
            registration.finish(outcome);
        }
        receipt
    }

    fn take(&self, source: &dyn Source, reply: LoginReceipt) -> Option<Receipt> {
        if reply.request != self.request || !source.login_saves()?.take(&reply) {
            return None;
        }
        let result = match reply.result {
            LoginOutcome::Saved => Outcome::Saved(None),
            LoginOutcome::Unchanged => Outcome::Unchanged,
            LoginOutcome::Superseded => return None,
            LoginOutcome::Changed => Outcome::Changed,
            LoginOutcome::Pending => Outcome::Pending,
            LoginOutcome::Unread => Outcome::Unread,
            LoginOutcome::Failed(why) => Outcome::Failed(why),
        };
        let now = reply.now.map(Setting::Login).ok_or_else(String::new);
        Some(Receipt { now, result })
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
        field.title = format!("{} · {}", field.title, Word::SavingSetting.text(lang)).into();
        true
    }

    fn start_login(&mut self, order: Order) {
        self.undo.take_if(|undo| undo.to.key() == startup::KEY);
        self.older.retain(|undo| undo.to.key() != startup::KEY);
        self.notices.retain(|notice| notice.change.to.key() != startup::KEY);
        self.login = Some(order);
    }
}

impl FreshSettings {
    pub(super) fn login_current(&self) -> bool {
        self.general.login.as_ref().is_none_or(|order| {
            self.source.login_saves().is_some_and(|saves| saves.is_current(&order.request))
                && order.id.as_ref().is_none_or(|id| self.issues.as_ref().is_some_and(|review| review.current(id, order.change)))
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
                let source = std::sync::Arc::clone(&self.source);
                cx.spawn_in(window, async move |this, cx| {
                    let opened = cx.background_spawn(async move {
                        source.login_saves().is_some_and(crate::LoginSaves::open_settings)
                    }).await;
                    if !opened {
                        this.try_update_in(cx, |this, window, cx| {
                            this.general.reading.insert(startup::KEY.into());
                            this.fill(window, cx);
                            this.reload(cx);
                        });
                    }
                }).detach();
                return;
            }
            self.general.reading.insert(startup::KEY.into());
            self.fill(window, cx);
            self.reload(cx);
            return;
        }
        if now.is_none() || self.general.awaiting_approval && now == Some(AtLogin::Blocked) {
            self.general.reading.insert(startup::KEY.into());
            self.fill(window, cx);
            self.reload(cx);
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
        self.submit_general(change, None, window, cx);
        self.changes != before
    }

    pub(super) fn submit_login(
        &mut self,
        change: Change,
        retry: Option<&SaveId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Setting::Login(from), Setting::Login(to @ (AtLogin::On | AtLogin::Off))) = (change.from, change.to) else { return };
        let checked = change.undo || retry.is_some();
        let previous = self.general.changing_login();
        if self.general.reading.contains(startup::KEY)
            || (cfg!(target_os = "macos") || self.general.awaiting_approval) && from == AtLogin::Blocked
            || matches!(from, AtLogin::Blocked | AtLogin::Elsewhere) && to != AtLogin::On
            || checked && !self.login_current()
        {
            return;
        }
        if let Some(previous) = previous {
            if checked || !previous.visible || previous.change.to == change.to || !self.login_current() {
                return;
            }
        } else if from == to || self.general.saving(startup::KEY) {
            return;
        }
        let Some(saves) = self.source.login_saves() else { return };
        let registration = match &mut self.issues {
            Some(review) => {
                let Some(ticket) = review.register(change, retry, previous.and_then(|order| order.id.as_ref())) else {
                    self.reload(cx);
                    return;
                };
                Some(ticket)
            }
            None if retry.is_some() => return,
            None => None,
        };
        let from = if let Some(order) = previous
            && let Some((_, SaveOutcome::Saved)) = order.id.as_ref().and_then(SaveId::completion)
            && let Setting::Login(confirmed) = order.change.to
        {
            confirmed
        } else {
            from
        };
        let on = to == AtLogin::On;
        let request = if checked { saves.begin_checked(from, on) } else { saves.begin(from, on) };
        let order = Order { request, change, id: registration.as_ref().map(SaveRequest::id), visible: true };
        self.general.start_login(order.clone());
        let serial = self.start_general(change, window, cx);
        let page = self.at.clone();
        let request = order.request.clone();
        self.save(
            move |source| order.save(source, registration),
            move |this, reply, window, cx| {
                let Some(order) = this.general.changing_login().filter(|order| order.request == request) else { return };
                let id = order.id.clone();
                let visible = order.visible && this.at == page;
                let receipt = reply
                    .filter(|_| this.login_current())
                    .and_then(|reply| order.take(this.source.as_ref(), reply));
                let Some(receipt) = receipt else {
                    this.general.pending.remove(startup::KEY);
                    this.reload(cx);
                    return;
                };
                if !visible {
                    this.general.pending.remove(startup::KEY);
                    if let (Some(id), Some(review)) = (id, &mut this.issues)
                        && let Some((current, word)) = super::feedback::warning_of(change, &receipt)
                    {
                        review.login_warning = Some((id, current, word));
                    }
                    this.reload(cx);
                    cx.notify();
                    return;
                }
                this.receive_general(change, receipt, id, this.changes == serial, window, cx);
            },
            window,
            cx,
        );
    }
}
