pub mod address;
pub mod answer;
pub mod choices;
pub mod conversation;
pub mod keys;
pub mod models;
pub mod old;
mod page;
pub mod profiles;
pub mod prompts;
pub mod providers;
pub mod redact;
pub mod refusal;
pub mod registry;
pub mod serve;
pub mod talk;
pub mod trouble;

use std::collections::BTreeSet;
use std::sync::Arc;

use fuyu_contracts_ai::ai::AiV1;
use fuyu_contracts_ai::codes;
use fuyu_contracts_ai::engines::{Job, TranslatorEnginesV1, Wanted};
use fuyu_contracts_ai::translator::TranslatorV1;
use fuyu_contracts_plugins::commands::{CommandsV1, Plugin as Installed};
use fuyu_plugin::api::{Caller, Failure};
use fuyu_plugin::{Cx, Env, Node, Plugin, Point, Surface, Texts};
use fuyu_system_base::blob::BlobV1;
use fuyu_system_base::timer::TimerV1;
use fuyu_system_machine::secrets::SecretsV1;
use fuyu_system_net::net::NetV1;
use serde::{Deserialize, Serialize};

use crate::choices::{Choices, Effort, Other, read_mark};
use crate::models::{Found, SERVERS};
use crate::providers::{CUSTOM, PROVIDERS};
use crate::registry::Added;
use crate::serve::{Desk, lock};
use crate::talk::Host;
use crate::trouble::{Trouble, Words};

pub const PAGE: &str = "services";
pub(crate) const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AiServices {
    pub choices: Choices,
    pub engines: Vec<Added>,
    pub imported: bool,
    pub keys_owed: bool,
    pub chosen: bool,
    #[serde(skip)]
    desk: Option<Desk>,
    #[serde(skip)]
    ui: Ui,
    #[serde(skip)]
    asked: u64,
}

#[derive(Default)]
pub(crate) struct Ui {
    shown: bool,
    keys: BTreeSet<String>,
    note: Option<Note>,
    testing: Option<String>,
    fetching: Option<String>,
    fetched: Option<(String, Vec<String>)>,
    probing: usize,
    probed: bool,
    found: Vec<Found>,
    profile_name: String,
}

pub(crate) struct Note {
    place: String,
    text: String,
    bad: bool,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Form,
    #[serde(skip)]
    Look,
    #[serde(skip)]
    EnginesChanged,
    #[serde(skip)]
    PluginsChanged,
    #[serde(skip)]
    Plugins(u64, Result<Vec<Installed>, Failure>),
    #[serde(skip)]
    Wanted(Wanted),
    #[serde(skip)]
    Dropped(Job),
    #[serde(skip)]
    Keys(Result<BTreeSet<String>, Trouble>),
    #[serde(skip)]
    Kept(String, Result<(), Trouble>),
    #[serde(skip)]
    Forgot(String, Result<(), Trouble>),
    #[serde(skip)]
    Confirmed(Result<(), Trouble>),
    #[serde(skip)]
    Tried(String, Effort, Result<(), Failure>),
    #[serde(skip)]
    Fetched(String, Result<Vec<String>, Trouble>),
    #[serde(skip)]
    Probed(Option<Found>),
    #[serde(skip)]
    OldRead(Result<Option<old::Found>, Failure>),
}

impl Plugin for AiServices {
    type Act = Act;

    const TEXT: Texts = TEXT;

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        page::settings(self, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        let untouched = Choices::default();
        self.choices.tidy();
        self.chosen |= self.choices != untouched;
        let host = Host {
            net: cx.service::<NetV1>(),
            secrets: cx.service::<SecretsV1>(),
            blobs: cx.service::<BlobV1>(),
            timer: cx.service::<TimerV1>(),
        };
        let desk = Desk {
            host,
            words: Arc::new(Words::of(TEXT, cx.locale())),
            choices: Arc::default(),
            registry: Arc::default(),
            handle: cx.handle(),
        };
        *lock(&desk.choices) = self.choices.clone();
        lock(&desk.registry).added.clone_from(&self.engines);
        cx.provide::<AiV1>(Arc::new(desk.clone()));
        cx.provide::<TranslatorV1>(Arc::new(desk.clone()));
        cx.provide::<TranslatorEnginesV1>(Arc::new(desk.clone()));
        self.desk = Some(desk);
        cx.watch(CommandsV1::changed(), (), |()| Act::PluginsChanged);
        if !self.engines.is_empty() {
            self.ask_for_plugins(cx);
        }
        self.import(cx);
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if surface.point == Point::Settings {
            self.ui.shown = visible;
            if visible {
                self.look_for_keys(cx);
            }
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        let before = self.choices.clone();
        let mut keys_moved = false;
        match act {
            Act::Look => {}
            Act::Form => self.edited(cx),
            Act::EnginesChanged => self.engines_changed(cx),
            Act::PluginsChanged => self.ask_for_plugins(cx),
            Act::Plugins(asked, Ok(plugins)) if asked == self.asked => self.keep_engines_of(plugins, cx),
            Act::Plugins(..) => {}
            Act::Wanted(wanted) => cx.publish(TranslatorEnginesV1::wanted(), &wanted),
            Act::Dropped(job) => cx.publish(TranslatorEnginesV1::dropped(), &job),
            Act::Keys(keys) => match keys {
                Ok(keys) => self.ui.keys = keys,
                Err(trouble) => self.note(&self.choices.provider.clone(), self.told(&trouble, cx), true),
            },
            Act::Kept(provider, result) => self.key_changed(provider, result, "key.kept", cx),
            Act::Forgot(provider, result) => self.key_changed(provider, result, "key.forgotten", cx),
            Act::Confirmed(result) => self.key_changed(CUSTOM.to_owned(), result, "key.confirmed", cx),
            Act::Tried(engine, effort, result) => self.tried(engine, effort, result, cx),
            Act::Fetched(place, result) => self.fetched(place, result, cx),
            Act::Probed(found) => {
                self.ui.probing = self.ui.probing.saturating_sub(1);
                self.ui.found.extend(found);
            }
            Act::OldRead(found) => keys_moved = self.old_read(found),
        }
        if before.custom_base_url != self.choices.custom_base_url || (keys_moved && self.ui.shown) {
            self.look_for_keys(cx);
        }
        if before != self.choices
            && let Some(desk) = &self.desk
        {
            *lock(&desk.choices) = self.choices.clone();
        }
        if before != self.choices || keys_moved {
            cx.publish(AiV1::changed(), &());
            cx.publish(TranslatorV1::changed(), &());
        }
    }
}

impl AiServices {
    pub fn from_old(raw: &str) -> Self {
        Self { choices: Choices::from_old(raw), ..Self::default() }
    }

    fn place(&self) -> String {
        let provider = &self.choices.provider;
        if provider == CUSTOM { format!("{provider} {}", self.choices.custom_base_url.trim()) } else { provider.clone() }
    }

    fn note(&mut self, place: &str, text: String, bad: bool) {
        self.ui.note = Some(Note { place: place.to_owned(), text, bad });
    }

    fn told(&self, trouble: &Trouble, env: &Env) -> String {
        self.told_of(&self.choices.provider, trouble, env)
    }

    fn told_of(&self, provider: &str, trouble: &Trouble, env: &Env) -> String {
        let name = page::name_of(self, provider, env);
        self.desk.as_ref().map(|desk| desk.words.failure(trouble, &name).message).unwrap_or_default()
    }

    fn look_for_keys(&self, cx: &mut Cx<Act>) {
        let secrets = cx.service::<SecretsV1>();
        let address = self.choices.custom_base_url.clone();
        cx.run(async move { keys::settled(&*secrets, &address).await }, Act::Keys);
    }

    fn ask_for_plugins(&mut self, cx: &mut Cx<Act>) {
        let Some(desk) = &self.desk else { return };
        lock(&desk.registry).start_asking();
        self.asked += 1;
        let asked = self.asked;
        let commands = cx.service::<CommandsV1>();
        cx.run(async move { commands.plugins(Caller::default(), ()).await }, move |plugins| Act::Plugins(asked, plugins));
    }

    fn keep_engines_of(&mut self, plugins: Vec<Installed>, cx: &mut Cx<Act>) {
        let Some(desk) = &self.desk else { return };
        let on = plugins.into_iter().filter(|plugin| plugin.on).map(|plugin| plugin.id).collect();
        lock(&desk.registry).keep_only(&on);
        self.engines_changed(cx);
    }

    fn engines_changed(&mut self, cx: &mut Cx<Act>) {
        let Some(desk) = &self.desk else { return };
        let engines = lock(&desk.registry).added.clone();
        if engines != self.engines {
            self.engines = engines;
            cx.publish(TranslatorV1::changed(), &());
        }
    }

    fn key_changed(&mut self, provider: String, result: Result<(), Trouble>, done: &str, cx: &mut Cx<Act>) {
        if result.is_ok() {
            self.chosen = true;
        }
        let text = match &result {
            Ok(()) => cx.t(done).to_owned(),
            Err(trouble) => self.told_of(&provider, trouble, cx),
        };
        self.look_for_keys(cx);
        self.note(&provider, text, result.is_err());
        cx.publish(AiV1::changed(), &());
        cx.publish(TranslatorV1::changed(), &());
    }

    fn tried(&mut self, engine: String, effort: Effort, result: Result<(), Failure>, cx: &mut Cx<Act>) {
        if self.ui.testing.as_deref() == Some(engine.as_str()) {
            self.ui.testing = None;
        }
        let (text, bad) = match result {
            Ok(()) => (cx.t("test.ok").to_owned(), false),
            Err(failure) if effort != Effort::Default => (cx.tf("effort.failed", &[("message", &failure.message)]), true),
            Err(failure) => (failure.message, true),
        };
        self.note(&engine, text, bad);
    }

    fn fetched(&mut self, place: String, result: Result<Vec<String>, Trouble>, cx: &mut Cx<Act>) {
        if self.ui.fetching.as_deref() == Some(place.as_str()) {
            self.ui.fetching = None;
        }
        match result {
            Ok(models) => self.ui.fetched = Some((place, models)),
            Err(trouble) => {
                self.ui.fetched.take_if(|(known, _)| *known == place);
                let provider = place.split(' ').next().unwrap_or_default().to_owned();
                let text = self.told_of(&provider, &trouble, cx);
                self.note(&provider, text, true);
            }
        }
    }

    fn all_engines(&self) -> Vec<String> {
        let own = PROVIDERS.iter().map(|provider| provider.id.to_owned());
        own.chain(self.engines.iter().filter(|added| !added.gone).map(|added| added.engine.id.clone())).collect()
    }

    fn edited(&mut self, cx: &mut Cx<Act>) {
        let Some(row) = cx.row().map(str::to_owned) else { return };
        let provider = self.choices.provider.clone();
        let text: String = cx.value().unwrap_or_default();
        let filled = !text.trim().is_empty();
        let model = self.choices.model(&provider).to_owned();
        match row.as_str() {
            "provider" => self.choices.choose(&text),
            "address" if redact::holds_secret(text.trim()) => {
                let said = cx.t("service.addressRefused").to_owned();
                self.note(&provider, said, true);
            }
            "address" if filled && !text.contains("://") => {
                let said = cx.t(codes::URL_FULL).to_owned();
                self.note(&provider, said, true);
            }
            "address" => {
                self.choices.custom_base_url = text.trim().to_owned();
                self.choices.sync_profile();
            }
            "key" if filled => {
                let secrets = cx.service::<SecretsV1>();
                let (address, name) = (self.choices.custom_base_url.clone(), provider.clone());
                cx.run(async move { keys::save(&*secrets, &name, &text, &address).await }, move |result| Act::Kept(provider, result));
            }
            "key" | "forget" => {
                let secrets = cx.service::<SecretsV1>();
                let name = provider.clone();
                cx.run(async move { keys::remove(&*secrets, &name).await }, move |result| Act::Forgot(provider, result));
            }
            row if row.strip_prefix("confirm@").is_some_and(|origin| {
                address::Address::custom(&self.choices.custom_base_url).is_ok_and(|address| address.origin == origin)
            }) => {
                let secrets = cx.service::<SecretsV1>();
                let address = self.choices.custom_base_url.clone();
                cx.run(async move { keys::confirm(&*secrets, &address).await }, Act::Confirmed);
            }
            "test" => self.test(provider, cx),
            "model" | "pick" => self.choices.set_model(&provider, &text),
            "fetch" => self.fetch(cx),
            "detect" => self.detect(cx),
            "local" => self.take_local(&text),
            "effort" => {
                self.choices.set_effort(&provider, &model, Effort::read(&text).unwrap_or_default());
                self.choices.sync_profile();
            }
            "images" => {
                self.choices.mark_images(&provider, &model, cx.value().unwrap_or_default());
                self.choices.sync_profile();
            }
            "translate" => self.choices.overrides.translate = self.other(&text),
            "ask" => self.choices.overrides.ask = self.other(&text),
            "translateModel" => set_other_model(&mut self.choices.overrides.translate, &text),
            "askModel" => set_other_model(&mut self.choices.overrides.ask, &text),
            "vision" => {
                self.choices.overrides.vision =
                    read_mark(&text).map(|(provider, model)| Other { provider: provider.to_owned(), model: model.to_owned() });
            }
            "profile" => self.choices.use_profile(&text),
            "profileName" => self.ui.profile_name = text,
            "profileSave" => {
                let name = std::mem::take(&mut self.ui.profile_name);
                self.choices.save_profile(&name, cx.t("profile.fallback"));
            }
            "profileCopy" | "profileRemove" => {
                if let Some(id) = self.choices.active_profile.clone() {
                    if row == "profileCopy" {
                        self.choices.copy_profile(&id, cx.t("profile.copySuffix"));
                    } else {
                        self.choices.remove_profile(&id);
                    }
                }
            }
            "profiles" => {
                let on: Vec<String> = cx.value().unwrap_or_default();
                let ids: Vec<String> = self.choices.custom_profiles.iter().map(|profile| profile.id.clone()).collect();
                ids.iter().for_each(|id| self.choices.enable_profile(id, on.contains(id)));
            }
            "providers" => {
                let on: Vec<String> = cx.value().unwrap_or_default();
                let all = self.all_engines();
                all.iter().filter(|id| on.contains(id)).for_each(|id| self.choices.enable_provider(id, true, &all));
                all.iter().filter(|id| !on.contains(id)).for_each(|id| self.choices.enable_provider(id, false, &all));
            }
            _ => {}
        }
        if !matches!(row.as_str(), "test" | "fetch" | "detect" | "profileName" | "key") || (row == "key" && filled) {
            self.chosen = true;
        }
        if self.choices.provider != CUSTOM {
            self.ui.profile_name.clear();
        }
    }

    fn other(&self, provider: &str) -> Option<Other> {
        (!provider.is_empty()).then(|| Other { provider: provider.to_owned(), model: self.choices.model(provider).to_owned() })
    }

    fn test(&mut self, provider: String, cx: &mut Cx<Act>) {
        let Some(desk) = self.desk.clone().filter(|_| self.ui.testing.is_none()) else { return };
        self.ui.testing = Some(provider.clone());
        self.ui.note = None;
        let effort = desk.effort_in_use(&provider);
        let engine = provider.clone();
        cx.run(async move { desk.try_out(engine).await }, move |result| Act::Tried(provider, effort, result));
    }

    fn fetch(&mut self, cx: &mut Cx<Act>) {
        let (Some(desk), Some(provider)) = (self.desk.clone(), providers::find(&self.choices.provider)) else { return };
        let place = self.place();
        if self.ui.fetching.as_ref() == Some(&place) {
            return;
        }
        self.ui.fetching = Some(place.clone());
        self.ui.note = None;
        let choices = self.choices.clone();
        cx.run(async move { models::list(&desk.host, provider, &choices).await }, move |result| Act::Fetched(place, result));
    }

    fn detect(&mut self, cx: &mut Cx<Act>) {
        let Some(desk) = self.desk.clone().filter(|_| self.ui.probing == 0) else { return };
        self.ui.probing = SERVERS.len();
        self.ui.probed = true;
        self.ui.found.clear();
        for server in SERVERS {
            let host = desk.host.clone();
            cx.run(async move { models::probe(&host, server).await }, Act::Probed);
        }
    }

    fn take_local(&mut self, picked: &str) {
        let Some((server, model)) = picked.split_once('\n') else { return };
        let Some(found) = self.ui.found.iter().find(|found| found.server == server) else { return };
        self.choices.choose(CUSTOM);
        self.choices.active_profile = None;
        self.choices.custom_base_url.clone_from(&found.base_url);
        self.choices.set_model(CUSTOM, model);
        self.ui.note = None;
    }
}

fn set_other_model(other: &mut Option<Other>, model: &str) {
    if let Some(other) = other {
        model.trim().clone_into(&mut other.model);
    }
}

fuyu_plugin::export!(AiServices);
