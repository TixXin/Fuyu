use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::{Cx, api::Caller};
use fuyu_system_legacy::{Legacy, LegacyV1};
use fuyu_system_machine::secrets::{Get, Remove, Secrets, SecretsV1, Set};
use serde::Deserialize;
use serde_json::Value;

use crate::{
    Act, Limits,
    plan::Plan,
    relay::{self, Relay},
};

#[derive(Debug, Default)]
pub struct Taken {
    done: bool,
    zai: bool,
    relays: Vec<(Relay, Option<String>)>,
}

#[derive(Default)]
enum Saved {
    #[default]
    Plain,
    Dropped,
    Unpacked(Option<String>),
}

#[derive(Deserialize)]
struct Login {
    key: String,
    url: Option<String>,
    refresh_token: Option<String>,
    platform: Option<String>,
}

async fn read(secrets: &dyn Secrets, name: &str) -> Option<String> {
    let get = Get {
        name: name.to_owned(),
        plugin: None,
    };
    let found = secrets.get(Caller::default(), get).await.ok()?;
    Some(found.value).filter(|value| !value.is_empty())
}

async fn write(secrets: &dyn Secrets, name: &str, value: &str) -> bool {
    let set = Set {
        name: name.to_owned(),
        value: value.to_owned(),
    };
    secrets.set(Caller::default(), set).await.is_ok()
}

async fn drop_saved(secrets: &dyn Secrets, name: &str) {
    let remove = Remove {
        name: name.to_owned(),
    };
    let _ = secrets.remove(Caller::default(), remove).await;
}

fn usable(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= relay::MAX_SUB2API_SECRET
        && text.bytes().all(|byte| byte.is_ascii_graphic())
}

async fn login(secrets: &dyn Secrets, name: &str) -> Option<Option<Login>> {
    let saved = read(secrets, name).await?;
    if !saved.trim_start().starts_with('{') {
        return None;
    }
    let login = serde_json::from_str::<Login>(&saved).ok();
    Some(login.filter(|login| usable(login.key.trim())))
}

async fn plan_login(legacy: &dyn Legacy, secrets: &dyn Secrets, id: &str, chosen: &str) -> Saved {
    let Some(login) = login(secrets, id).await else {
        return Saved::Plain;
    };
    let Some(login) = login else {
        drop_saved(secrets, id).await;
        return Saved::Dropped;
    };
    let zai = id == "glm" && login.platform.as_deref() == Some("zai");
    if zai {
        let values = BTreeMap::from([("glmPlatform".to_owned(), Value::from("zai"))]);
        let written = legacy.adopt_settings(Caller::default(), values).await;
        let carried = written.is_ok_and(|keys| keys.iter().any(|key| key == "glmPlatform"));
        if !carried && chosen != "zai" {
            drop_saved(secrets, id).await;
            return Saved::Dropped;
        }
    }
    if !write(secrets, id, login.key.trim()).await {
        drop_saved(secrets, id).await;
        return Saved::Dropped;
    }
    Saved::Unpacked(zai.then(|| "zai".to_owned()))
}

async fn relay_login(secrets: &dyn Secrets, relay: Relay) -> Saved {
    let Some(login) = login(secrets, relay.id()).await else {
        return Saved::Plain;
    };
    let Some(login) = login else {
        drop_saved(secrets, relay.id()).await;
        return Saved::Dropped;
    };
    let url = login
        .url
        .as_deref()
        .filter(|_| relay != Relay::OpenRouter)
        .and_then(relay::normalize_url);
    let mut kept = true;
    if let Some(authority) = url.as_deref().and_then(relay::authority) {
        kept = write(secrets, &relay::origin_name(relay), &authority).await;
    }
    let refresh = login.refresh_token.as_deref().map(str::trim);
    if let Some(refresh) = refresh.filter(|token| relay == Relay::Sub2Api && usable(token)) {
        write(secrets, relay::SUB2API_REFRESH_SECRET, refresh).await;
    }
    if !kept || !write(secrets, relay.id(), login.key.trim()).await {
        drop_saved(secrets, relay.id()).await;
        return Saved::Dropped;
    }
    Saved::Unpacked(url)
}

async fn take(
    legacy: Arc<dyn Legacy>,
    secrets: Arc<dyn Secrets>,
    ask: bool,
    chosen: String,
) -> Taken {
    let mut taken = Taken {
        done: true,
        ..Taken::default()
    };
    let mut moved = Vec::new();
    if ask {
        match legacy.adopt_secrets(Caller::default(), ()).await {
            Ok(names) => moved = names,
            Err(failure) => {
                taken.done = false;
                eprintln!("the old usage keys were not moved: {}", failure.code);
            }
        }
    }
    let mut found = Vec::new();
    for id in ["glm", "kimi"] {
        match plan_login(legacy.as_ref(), secrets.as_ref(), id, &chosen).await {
            Saved::Unpacked(platform) => {
                taken.zai |= platform.is_some();
                found.push(id);
            }
            Saved::Plain if moved.iter().any(|name| name == id) => found.push(id),
            Saved::Plain | Saved::Dropped => {}
        }
    }
    for relay in [Relay::OpenRouter, Relay::NewApi, Relay::Sub2Api] {
        match relay_login(secrets.as_ref(), relay).await {
            Saved::Unpacked(url) => {
                found.push(relay.id());
                taken.relays.push((relay, url));
            }
            Saved::Plain if moved.iter().any(|name| name == relay.id()) => found.push(relay.id()),
            Saved::Plain | Saved::Dropped => {}
        }
    }
    let values: BTreeMap<String, Value> = found
        .into_iter()
        .map(|id| (id.to_owned(), Value::Bool(true)))
        .collect();
    if !values.is_empty() && legacy.adopt_settings(Caller::default(), values).await.is_err() {
        taken.done = false;
    }
    taken
}

impl Limits {
    pub(crate) fn adopt(&mut self, cx: &mut Cx<Act>) {
        self.adopting = true;
        let (legacy, secrets) = (cx.service::<LegacyV1>(), cx.service::<SecretsV1>());
        let task = take(
            legacy,
            secrets,
            !self.keys_taken,
            cx.setting("glmPlatform"),
        );
        cx.run(task, |taken| Act::Adopted(Box::new(taken)));
    }

    pub(crate) fn adopted(&mut self, cx: &mut Cx<Act>, taken: Taken) {
        self.keys_taken |= taken.done;
        for (relay, url) in taken.relays {
            let held = self.relay_slots(relay).0;
            if held.url.is_none() {
                *held = relay::State {
                    url,
                    ..relay::State::default()
                };
            }
        }
        self.glm.look_again_at_once();
        self.kimi.look_again_at_once();
        self.adopting = false;
        self.awaiting_zai |= taken.zai;
        self.read(cx);
    }

    pub(crate) fn glm(cx: &Cx<Act>) -> Plan {
        if cx.setting::<String>("glmPlatform") == "zai" {
            Plan::Zai
        } else {
            Plan::Glm
        }
    }
}
