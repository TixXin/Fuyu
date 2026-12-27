use crate::services::{Secrets, SecretsV1};
use std::sync::Arc;

use fuyu_plugin::{Cx, api::Caller};
use fuyu_system_machine::secrets::{List, Remove, Set};

use crate::{
    Act, Limits, plan,
    relay::{self, Relay},
};

async fn forget(secrets: Arc<dyn Secrets>, relay: Relay) -> bool {
    let caller = Caller::default();
    let name = relay.id().to_owned();
    let ok = secrets.remove(caller.clone(), Remove::new(name)).await.is_ok();
    if relay == Relay::OpenRouter {
        return ok;
    }
    let name = relay::origin_name(relay);
    let ok = secrets.remove(caller.clone(), Remove::new(name)).await.is_ok() && ok;
    if relay != Relay::Sub2Api {
        return ok;
    }
    let name = relay::SUB2API_REFRESH_SECRET.to_owned();
    secrets.remove(caller, Remove::new(name)).await.is_ok() && ok
}

async fn settle(secrets: Arc<dyn Secrets>, relay: Relay, to: Option<String>, moved: bool) -> Option<bool> {
    let bound = relay::origin(secrets.as_ref(), relay).await;
    if moved || bound.as_ref().is_some_and(|bound| Some(bound) != to.as_ref()) {
        return forget(secrets, relay).await.then_some(true);
    }
    if let (None, Some(value)) = (bound, to) {
        let caller = Caller::default();
        let names = secrets.list(caller.clone(), List::default()).await.ok()?;
        if names.names.iter().any(|name| name == relay.id()) {
            let name = relay::origin_name(relay);
            secrets.set(caller, Set::new(name, value)).await.ok()?;
        }
    }
    Some(false)
}

impl Limits {
    pub(crate) fn form(&mut self, cx: &mut Cx<Act>) {
        let Some(row) = cx.row().map(str::to_owned) else {
            return;
        };
        if let Some(id) = row.strip_suffix(".url") {
            self.form_url(cx, id);
            return;
        }
        if row == "sub2api.refresh" {
            self.form_sub2api_refresh(cx);
            return;
        }
        let (id, forget) = match row.strip_suffix(".forget") {
            Some(id) => (id, true),
            None => (row.as_str(), false),
        };
        if let Some(relay) = [Relay::OpenRouter, Relay::NewApi, Relay::Sub2Api]
            .into_iter()
            .find(|relay| relay.id() == id)
        {
            self.form_relay_key(cx, relay, forget);
            return;
        }
        if let Some(id) = ["glm", "kimi"].into_iter().find(|known| *known == id) {
            self.form_plan_key(cx, id, forget);
        }
    }

    pub(crate) fn relay_moved(&mut self, cx: &mut Cx<Act>, relay: Relay, url: Option<String>, dropped: Option<bool>) {
        self.note = match dropped {
            Some(true) => Some("keys.moved"),
            Some(false) => None,
            None => Some("keys.failed"),
        };
        if dropped.is_some() {
            self.relay_reset(cx, relay, url);
        }
    }

    pub(crate) fn relay_kept(&mut self, cx: &mut Cx<Act>, relay: Relay, ok: bool) {
        self.note = (!ok).then_some("keys.failed");
        if ok {
            let url = self.relay_slots(relay).0.url.clone();
            self.relay_reset(cx, relay, url);
        }
    }

    fn relay_reset(&mut self, cx: &mut Cx<Act>, relay: Relay, url: Option<String>) {
        let (held, busy, changed) = self.relay_slots(relay);
        *held = relay::State {
            url,
            ..relay::State::default()
        };
        *changed = *busy;
        self.publish(cx);
        self.refresh(cx, false);
    }

    fn form_url(&mut self, cx: &mut Cx<Act>, id: &str) {
        let Some(relay) = [Relay::NewApi, Relay::Sub2Api]
            .into_iter()
            .find(|relay| relay.id() == id)
        else {
            return;
        };
        let raw: String = cx.value().unwrap_or_default();
        let trimmed = raw.trim();
        let next = if trimmed.is_empty() {
            None
        } else {
            let Some(normalized) = relay::normalize_url(trimmed) else {
                self.note = Some("keys.invalidUrl");
                return;
            };
            Some(normalized)
        };
        self.note = None;
        let (state, _, _) = self.relay_slots(relay);
        let held = state.url.as_deref().and_then(relay::authority);
        let to = next.as_deref().and_then(relay::authority);
        let moved = held.is_some() && held != to;
        let secrets = cx.service::<SecretsV1>();
        cx.run(settle(secrets, relay, to, moved), move |dropped| {
            Act::RelayMoved(relay, next, dropped)
        });
    }

    fn form_sub2api_refresh(&mut self, cx: &mut Cx<Act>) {
        let text: String = cx.value().unwrap_or_default();
        let value = text.trim().to_owned();
        let usable = value.len() <= relay::MAX_SUB2API_SECRET
            && value.bytes().all(|byte| byte.is_ascii_graphic());
        self.note = (!usable).then_some("keys.invalid");
        if !usable {
            return;
        }
        let secrets = cx.service::<SecretsV1>();
        let kept = async move {
            let caller = Caller::default();
            let name = relay::SUB2API_REFRESH_SECRET.to_owned();
            if value.is_empty() {
                secrets.remove(caller, Remove::new(name)).await.is_ok()
            } else {
                secrets.set(caller, Set::new(name, value)).await.is_ok()
            }
        };
        cx.run(kept, |ok| Act::RelayKept(Relay::Sub2Api, ok));
    }

    fn form_relay_key(&mut self, cx: &mut Cx<Act>, relay: Relay, dropped: bool) {
        let text: String = if dropped {
            String::new()
        } else {
            cx.value().unwrap_or_default()
        };
        let trimmed = text.trim().to_owned();
        let secrets = cx.service::<SecretsV1>();
        if trimmed.is_empty() {
            self.note = None;
            cx.run(forget(secrets, relay), move |ok| Act::RelayKept(relay, ok));
            return;
        }
        let (value, refresh) = if relay == Relay::Sub2Api {
            let Some(parsed) = relay::parse_sub2api_input(&trimmed, None) else {
                self.note = Some("keys.invalid");
                return;
            };
            parsed
        } else {
            let usable = trimmed.len() <= relay::MAX_KEY
                && trimmed.bytes().all(|byte| byte.is_ascii_graphic());
            if !usable {
                self.note = Some("keys.invalid");
                return;
            }
            (trimmed, None)
        };
        self.note = None;
        let name = relay.id().to_owned();
        let bound = self.relay_slots(relay).0.url.as_deref().and_then(relay::authority);
        let kept = async move {
            let caller = Caller::default();
            if relay != Relay::OpenRouter {
                let name = relay::origin_name(relay);
                if secrets.remove(caller.clone(), Remove::new(name)).await.is_err() {
                    return false;
                }
            }
            let mut ok = secrets.set(caller.clone(), Set::new(name, value)).await.is_ok();
            if ok && relay != Relay::OpenRouter && let Some(value) = bound {
                let name = relay::origin_name(relay);
                ok = secrets.set(caller.clone(), Set::new(name, value)).await.is_ok();
            }
            if ok && relay == Relay::Sub2Api {
                let name = relay::SUB2API_REFRESH_SECRET.to_owned();
                let _ = match refresh {
                    Some(value) => secrets.set(caller, Set::new(name, value)).await.map(drop),
                    None => secrets.remove(caller, Remove::new(name)).await.map(drop),
                };
            }
            ok
        };
        cx.run(kept, move |ok| Act::RelayKept(relay, ok));
    }

    fn form_plan_key(&mut self, cx: &mut Cx<Act>, id: &str, forget: bool) {
        let text: String = if forget {
            String::new()
        } else {
            cx.value().unwrap_or_default()
        };
        let value = text.trim().to_owned();
        let usable =
            value.len() <= plan::MAX_KEY && value.bytes().all(|byte| byte.is_ascii_graphic());
        self.note = (!usable).then_some("keys.invalid");
        if !usable {
            return;
        }
        let secrets = cx.service::<SecretsV1>();
        let name = id.to_owned();
        let kimi = id == "kimi";
        let kept = async move {
            let caller = Caller::default();
            if value.is_empty() {
                secrets.remove(caller, Remove::new(name)).await.is_ok()
            } else {
                secrets.set(caller, Set::new(name, value)).await.is_ok()
            }
        };
        cx.run(kept, move |ok| Act::Kept(kimi, ok));
    }
}
