use app_kit::form::Value;
use gpui::{Context, Window};

use super::SettingsWindow;
use crate::{
    Word,
    proxy::{Draft, PASSWORD, Proxy, ProxyMode},
};

impl SettingsWindow {
    pub(super) fn keep_proxy(&mut self, kept: Proxy) {
        let is_typing = self.draft != Draft::of(&self.proxy);
        if !is_typing {
            self.draft = Draft::of(&kept);
        }
        self.proxy = kept;
    }

    pub(super) fn change_proxy(
        &mut self,
        key: &str,
        value: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if key == PASSWORD {
            if let Value::Text(text) = value {
                let password = Some(text.to_string()).filter(|text| !text.is_empty());
                self.facts.proxy_password = Some(password.is_some());
                self.send(window, cx, move |source| {
                    source.set_proxy_password(password.as_deref())
                });
            }
            return;
        }
        let before = self.draft.mode;
        if !self.draft.take(key, value) {
            return;
        }
        self.problem = None;
        if self.draft.mode == before || self.draft.mode == ProxyMode::Manual {
            self.rebuild(window, cx);
            return;
        }
        let typed = self.draft.checked();
        let next = Proxy {
            mode: self.draft.mode,
            ..typed.unwrap_or_else(|_| self.proxy.clone())
        };
        self.use_proxy(next, window, cx);
    }

    pub(super) fn save_proxy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.draft.checked() {
            Ok(next) => self.use_proxy(next, window, cx),
            Err(why) => {
                self.say_problem(Word::NotSaved, why.text(self.lang));
                cx.notify();
            }
        }
    }

    fn use_proxy(&mut self, next: Proxy, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = Draft::of(&next);
        self.proxy = next.clone();
        self.send_all(window, cx, Box::new(move |source| source.set_proxy(&next)));
    }
}
