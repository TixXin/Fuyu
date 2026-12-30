use std::sync::Arc;

use app_kit::{Theme, form::Value};
use gpui::{AppContext, Context, Window};

use super::{Stage, docks, gestures};
use crate::{Word, commands, deputy, desktop, fresh::{FreshSettings, pages}, phones, proxy, startup, updates};

impl FreshSettings {
    pub(in crate::fresh) fn topic_change(&mut self, key: &str, value: &Value, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if docks::handles(key) {
            self.choose_dock(key, value, window, cx);
            return false;
        }
        if gestures::handles(key) {
            return false;
        }
        let text = || if let Value::Text(text) = value { Some(text.to_string()) } else { None };
        if key == startup::KEY {
            return self.restore_login(value, window, cx);
        } else if key == crate::fresh::general::SHOW {
            return self.restore_show(value, window, cx);
        } else if key == updates::CHANNEL {
            let beta = text().as_deref() == Some("beta");
            if let Some(news) = &mut Arc::make_mut(&mut self.known.facts).updates {
                news.beta = beta;
            }
            self.tell(move |source| source.take_beta_updates(beta).map(|()| None), window, cx);
        } else if key == deputy::KEY {
            self.choose_deputy(text().filter(|id| !id.is_empty()), window, cx);
        } else if let Some(agent) = key.strip_prefix(deputy::HOOKS) {
            let (Some(chosen), agent) = (text(), agent.to_owned()) else { return false };
            if let Some(hook) = Arc::make_mut(&mut self.known.facts).hooks.iter_mut().find(|hook| hook.agent == agent) {
                hook.taker = Some(chosen.clone());
            }
            self.tell(move |source| source.choose_hooks(&agent, &chosen).map(|()| None), window, cx);
        } else if let Some(public) = key.strip_prefix(phones::PREFIX) {
            let (Value::Flag(may), public) = (value.clone(), public.to_owned()) else { return false };
            if let Some(phone) = Arc::make_mut(&mut self.known.facts).phones.iter_mut().find(|phone| phone.public == public) {
                phone.may_allow = may;
            }
            self.tell(move |source| source.let_phone_allow(&public, may).map(|()| None), window, cx);
        } else if commands::parts(key).is_some() {
            let Some(keys) = text() else { return false };
            return self.set_keys(key, keys, window, cx);
        } else if key == proxy::PASSWORD {
            let Value::Text(text) = value else { return false };
            let password = Some(text.to_string()).filter(|text| !text.is_empty());
            let has_password = password.is_some();
            let lang = Theme::of(cx).lang;
            let title = crate::row::say(("密码", "Password"), lang);
            self.changes += 1;
            self.problem = None;
            self.save(
                move |source| source.set_proxy_password(password.as_deref()),
                move |this, result, window, cx| {
                    match result {
                        Ok(()) => {
                            Arc::make_mut(&mut this.known.facts).proxy_password = Some(has_password);
                            this.remember_as(proxy::PASSWORD.into(), title, None, Stage::Saved, cx);
                        }
                        Err(why) => this.say_problem(Word::NotSaved, &why, cx),
                    }
                    this.fill(window, cx);
                    this.panels.look_again(cx);
                },
                window,
                cx,
            );
            return false;
        } else if key.starts_with(proxy::PREFIX) {
            let is_host = key == "proxy/host";
            match self.known.keep_proxy(key, value) {
                Ok(Some(write)) => {
                    self.topics.typed.clear();
                    self.tell(write, window, cx);
                }
                Ok(None) => {
                    let lang = Theme::of(cx).lang;
                    if is_host && self.known.draft.drops_credentials() {
                        self.problem = Some(crate::fresh::changes::Problem {
                            what: crate::row::say(("链接里的账号和密码不会自动保存", "Credentials in the link are not saved automatically"), lang),
                            why: crate::row::say(("请在下方「用户名」和「密码」栏重新填写并确认", "Re-enter and confirm them in User name and Password below"), lang),
                            is_note: true,
                        });
                    } else {
                        self.problem = None;
                    }
                    self.fill(window, cx);
                    return false;
                }
                Err(why) => {
                    self.say_problem(Word::NotSaved, why.text(Theme::of(cx).lang), cx);
                    self.fill(window, cx);
                    return false;
                }
            }
        } else if let Some(write) = self.written(key, value) {
            self.tell(write, window, cx);
            if key.starts_with(desktop::PREFIX) {
                self.reload(cx);
            }
            if pages::is_on_bar(key) {
                self.idle_placed(window, cx);
            }
        } else {
            self.problem = None;
            self.fill(window, cx);
            return false;
        }
        true
    }

    pub(in crate::fresh) fn choose_deputy(&mut self, chosen: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let deputy = &mut Arc::make_mut(&mut self.known.facts).deputy;
        deputy.chosen.clone_from(&chosen);
        deputy.lapsed = None;
        self.tell(move |source| source.choose_deputy(chosen.as_deref()).map(|()| None), window, cx);
    }

    pub(in crate::fresh) fn pick_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::Stage;
        let version = match self.known.facts.updates.as_ref().map(|news| &news.stage) {
            Some(Stage::Idle) => None,
            Some(Stage::Ready(version) | Stage::Portable(version)) => Some(version.clone()),
            _ => return,
        };
        self.tell(move |source| {
            source.pick_update(version);
            Ok(None)
        }, window, cx);
        self.reload(cx);
    }

    pub(super) fn open_permission(&mut self, name: String, cx: &mut Context<Self>) {
        self.problem = None;
        cx.notify();
        let source = std::sync::Arc::clone(&self.source);
        cx.spawn(async move |this, cx| {
            let opened = cx.background_spawn(async move { source.open_permission(&name) }).await;
            if let Err(why) = opened {
                let _ = this.update(cx, |this, cx| this.say_problem(Word::NotDone, &why, cx));
            }
        }).detach();
    }
}
