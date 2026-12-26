use fuyu_plugin::view::{Control, Field, Opt, Section, Tone, form};
use fuyu_plugin::{Env, Node};

use crate::address::{Address, is_local_address};
use crate::choices::{Effort, Other, mark};
use crate::models::Found;
use crate::profiles::MAX_PROFILES;
use crate::providers::{CUSTOM, PROVIDERS, find};
use crate::{Act, AiServices, keys};

pub fn name_of(ai: &AiServices, id: &str, env: &Env) -> String {
    if find(id).is_some() {
        return env.t(&format!("provider.{id}")).to_owned();
    }
    let Some(added) = ai.engines.iter().find(|added| added.engine.id == id) else {
        return id.to_owned();
    };
    let name = &added.engine.name;
    let label = if env.locale().starts_with("zh") { &name.zh } else { &name.en };
    if label.trim().is_empty() { id.to_owned() } else { label.clone() }
}

pub fn settings(ai: &AiServices, env: &Env) -> Node {
    let mut sections = vec![service(ai, env), local(ai, env), purposes(ai, env)];
    sections.extend(profiles(ai, env));
    sections.push(switches(ai, env));
    form(sections).on(Act::Form).into()
}

fn field(key: &str, title: String, help: &str, control: Control) -> Field {
    Field { help: help.to_owned(), ..Field::new(key, title, control) }
}

fn button(env: &Env, key: &str, title: &str, label: &str) -> Field {
    Field::new(key, env.t(title), Control::Button { label: env.t(label).to_owned() })
}

fn text(value: &str, placeholder: &str) -> Control {
    Control::Text { value: value.to_owned(), placeholder: placeholder.to_owned() }
}

fn keyless(ai: &AiServices) -> bool {
    is_local_address(&ai.choices.custom_base_url)
}

fn can_use(ai: &AiServices, id: &str) -> bool {
    keys::missing(&ai.ui.keys, id).is_none() || (id == CUSTOM && keyless(ai))
}

fn service(ai: &AiServices, env: &Env) -> Section {
    let choices = &ai.choices;
    let provider = choices.provider.as_str();
    let built_in = find(provider);
    let mut shown: Vec<String> = ai.all_engines().into_iter().filter(|id| choices.is_enabled(id)).collect();
    if !shown.iter().any(|id| id == provider) {
        shown.push(provider.to_owned());
    }
    let options = shown.iter().map(|id| Opt::new(id.as_str(), name_of(ai, id, env))).collect();
    let mut rows = vec![Field::new("provider", env.t("service.provider"), Control::Select { options, value: provider.to_owned() })];
    if provider == CUSTOM {
        let address = text(&choices.custom_base_url, "https://example.com/v1");
        rows.push(field("address", env.t("service.address").to_owned(), env.t("service.addressHelp"), address));
    }
    if let Some(added) = ai.engines.iter().find(|added| added.engine.id == provider) {
        let by = env.tf(if added.gone { "service.gone" } else { "service.by" }, &[("plugin", &added.plugin)]);
        let tone = if added.gone { Tone::Warn } else { Tone::Plain };
        rows.push(Field::new("by", env.t("service.from"), Control::Status { text: by, tone }));
    } else if built_in.is_none() {
        let text = env.t("service.missing").to_owned();
        rows.push(Field::new("by", env.t("service.from"), Control::Status { text, tone: Tone::Warn }));
    }
    if built_in.is_some() {
        rows.extend(key_rows(ai, provider, env));
    }
    let default = built_in.and_then(|provider| provider.model).map(str::to_owned);
    let default = default.or_else(|| ai.engines.iter().find(|added| added.engine.id == provider).and_then(|added| added.engine.model.clone()));
    let placeholder = default.map_or_else(|| env.t("model.needed").to_owned(), |model| env.tf("model.default", &[("model", &model)]));
    rows.push(Field::new("model", env.t("model.title"), text(choices.model(provider), &placeholder)));
    if built_in.is_some() {
        rows.extend(model_rows(ai, env));
    }
    if built_in.is_none() || can_use(ai, provider) {
        rows.push(button(env, "test", "test.title", if ai.ui.testing.is_some() { "test.running" } else { "test.run" }));
    }
    if let Some(note) = ai.ui.note.as_ref().filter(|note| note.place == provider) {
        let tone = if note.bad { Tone::Danger } else { Tone::Good };
        rows.push(Field::new("note", env.t("service.result"), Control::Status { text: note.text.clone(), tone }));
    }
    let hint = env.t(if env.system() == "macos" { "service.hintMac" } else { "service.hint" });
    Section { title: env.t("service.title").to_owned(), hint: hint.to_owned(), rows }
}

fn key_rows(ai: &AiServices, provider: &str, env: &Env) -> Vec<Field> {
    let kept = ai.ui.keys.contains(provider);
    let optional = provider == CUSTOM && keyless(ai);
    let (placeholder, help) = match (kept, optional) {
        (true, _) => ("key.replace", "key.saved"),
        (false, true) => ("key.enterOptional", "key.optional"),
        (false, false) => ("key.enter", "key.help"),
    };
    let secret = Control::Secret { kept, placeholder: env.t(placeholder).to_owned() };
    let mut rows = vec![field("key", env.t("key.title").to_owned(), env.t(help), secret)];
    if provider == CUSTOM && keys::cleared(&ai.ui.keys) {
        let (text, tone) = if optional { ("key.movedLocal", Tone::Plain) } else { ("key.moved", Tone::Warn) };
        rows.push(Field::new("moved", env.t("key.forgetTitle"), Control::Status { text: env.t(text).to_owned(), tone }));
    }
    if provider == CUSTOM && keys::unconfirmed(&ai.ui.keys) {
        rows.push(Field::new("unknown", env.t("key.forgetTitle"), Control::Status { text: env.t("key.unknown").to_owned(), tone: Tone::Warn }));
        if let Ok(address) = Address::custom(&ai.choices.custom_base_url) {
            let label = env.tf("key.confirm", &[("origin", &address.origin)]);
            let row = format!("confirm@{}", address.origin);
            rows.push(Field::new(row, env.t("key.confirmTitle"), Control::Button { label }));
        }
    }
    if kept {
        rows.push(button(env, "forget", "key.forgetTitle", "key.forget"));
    }
    rows
}

fn model_rows(ai: &AiServices, env: &Env) -> Vec<Field> {
    let choices = &ai.choices;
    let (provider, model) = (choices.provider.as_str(), choices.model(&choices.provider));
    let place = ai.place();
    let running = ai.ui.fetching.as_ref() == Some(&place);
    let mut rows = vec![button(env, "fetch", "model.list", if running { "model.fetching" } else { "model.fetch" })];
    if let Some((_, models)) = ai.ui.fetched.as_ref().filter(|(known, _)| *known == place) {
        if models.is_empty() {
            let text = env.t("model.none").to_owned();
            rows.push(Field::new("fetched", env.t("model.pick"), Control::Status { text, tone: Tone::Plain }));
        } else {
            let mut options: Vec<Opt> = models.iter().map(|model| Opt::new(model.as_str(), model.as_str())).collect();
            if !models.iter().any(|known| known == model) {
                options.insert(0, Opt::new(model, env.t("model.choose")));
            }
            let found = env.tf("model.found", &[("n", &models.len())]);
            rows.push(field("pick", env.t("model.pick").to_owned(), &found, Control::Select { options, value: model.to_owned() }));
        }
    }
    let efforts = Effort::ALL.map(|effort| Opt::new(effort.name(), env.t(&format!("effort.{}", effort.name()))));
    let effort = Control::Select { options: efforts.to_vec(), value: choices.effort(provider, model).name().to_owned() };
    rows.push(field("effort", env.t("effort.title").to_owned(), env.t("effort.help"), effort));
    let images = Control::Toggle(choices.sees_images(provider, model));
    rows.push(field("images", env.t("model.images").to_owned(), env.t("model.imagesHelp"), images));
    rows
}

fn local(ai: &AiServices, env: &Env) -> Section {
    let ui = &ai.ui;
    let running = ui.probing > 0;
    let mut rows = vec![button(env, "detect", "local.find", if running { "local.running" } else { "local.detect" })];
    let count = ui.found.iter().map(|found| found.models.len()).sum::<usize>();
    if !running && ui.probed && count == 0 {
        rows.push(Field::new("nothing", env.t("local.pick"), Control::Status { text: env.t("local.none").to_owned(), tone: Tone::Plain }));
    } else if count > 0 {
        let each = |found: &Found| {
            let server = found.server;
            found.models.iter().map(move |model| Opt::new(format!("{server}\n{model}"), format!("{server} · {model}"))).collect::<Vec<_>>()
        };
        let in_use = |found: &&Found| ai.choices.provider == CUSTOM && ai.choices.custom_base_url == found.base_url;
        let value = ui.found.iter().find(in_use).map(|found| format!("{}\n{}", found.server, ai.choices.model(CUSTOM)));
        let mut options: Vec<Opt> = ui.found.iter().flat_map(each).collect();
        let value = value.filter(|value| options.iter().any(|option| option.id == *value)).unwrap_or_default();
        if value.is_empty() {
            options.insert(0, Opt::new("", env.t("model.choose")));
        }
        let found = env.tf("local.found", &[("n", &count)]);
        rows.push(field("local", env.t("local.pick").to_owned(), &found, Control::Select { options, value }));
    }
    Section { title: env.t("local.title").to_owned(), hint: env.t("local.help").to_owned(), rows }
}

fn purposes(ai: &AiServices, env: &Env) -> Section {
    let others = &ai.choices.overrides;
    let mut rows = Vec::new();
    for (key, other, plugins) in [("translate", &others.translate, true), ("ask", &others.ask, false)] {
        rows.extend(purpose(ai, env, key, other.as_ref(), plugins));
    }
    let seeing = |id: &str, model: &str| {
        let default = find(id).and_then(|provider| provider.model).unwrap_or_default();
        let model = if model.is_empty() { default } else { model };
        let name = name_of(ai, id, env);
        if model.is_empty() { name } else { format!("{name} · {model}") }
    };
    let mut options = vec![Opt::new("", env.t("purpose.follow"))];
    for known in &ai.choices.image_models {
        if let Some((id, model)) = crate::choices::read_mark(known).filter(|(id, _)| find(id).is_some() && can_use(ai, id)) {
            options.push(Opt::new(known.as_str(), seeing(id, model)));
        }
    }
    let value = others.vision.as_ref().map(|other| mark(&other.provider, &other.model)).unwrap_or_default();
    if let Some(other) = others.vision.as_ref().filter(|_| !options.iter().any(|option| option.id == value)) {
        options.push(Opt::new(value.as_str(), seeing(&other.provider, &other.model)));
    }
    let help = env.t(if options.len() > 1 { "purpose.visionHelp" } else { "purpose.visionNone" });
    rows.push(field("vision", env.t("purpose.vision").to_owned(), help, Control::Select { options, value }));
    Section { title: env.t("purpose.title").to_owned(), hint: env.t("purpose.hint").to_owned(), rows }
}

fn purpose(ai: &AiServices, env: &Env, key: &str, other: Option<&Other>, plugins: bool) -> Vec<Field> {
    let own = PROVIDERS.iter().map(|provider| provider.id).filter(|id| can_use(ai, id));
    let added = ai.engines.iter().filter(|added| plugins && added.engine.ready && !added.gone).map(|added| added.engine.id.as_str());
    let mut ids: Vec<&str> = own.chain(added).collect();
    let value = other.map_or("", |other| other.provider.as_str());
    if !value.is_empty() && !ids.contains(&value) {
        ids.push(value);
    }
    let mut options = vec![Opt::new("", env.t("purpose.follow"))];
    options.extend(ids.into_iter().map(|id| Opt::new(id, name_of(ai, id, env))));
    let title = env.t(&format!("purpose.{key}")).to_owned();
    let help = env.t(&format!("purpose.{key}Help")).to_owned();
    let mut rows = vec![field(key, title.clone(), &help, Control::Select { options, value: value.to_owned() })];
    if let Some(other) = other {
        let saved = Some(ai.choices.model(&other.provider)).filter(|model| !model.is_empty());
        let default = saved.or_else(|| find(&other.provider).and_then(|provider| provider.model));
        let placeholder = default.map_or_else(|| env.t("purpose.modelNone").to_owned(), |model| env.tf("model.default", &[("model", &model)]));
        let title = env.tf("purpose.model", &[("purpose", &title)]);
        rows.push(Field::new(format!("{key}Model"), title, text(&other.model, &placeholder)));
    }
    rows
}

fn profiles(ai: &AiServices, env: &Env) -> Option<Section> {
    let choices = &ai.choices;
    let custom = choices.provider == CUSTOM;
    if !custom && choices.custom_profiles.is_empty() {
        return None;
    }
    let mut rows = Vec::new();
    let active = choices.active_profile.as_deref().filter(|_| custom);
    if custom {
        rows.push(Field::new("profileName", env.t("profile.name"), text(&ai.ui.profile_name, env.t("profile.namePlaceholder"))));
        let mut save = button(env, "profileSave", "profile.saveTitle", "profile.save");
        if !choices.can_save_profile() {
            let full = choices.custom_profiles.len() >= MAX_PROFILES;
            save.disabled = env.t(if full { "profile.full" } else { "profile.empty" }).to_owned();
        }
        rows.push(save);
    }
    if !choices.custom_profiles.is_empty() {
        let mut options: Vec<Opt> =
            choices.custom_profiles.iter().filter(|profile| profile.enabled).map(|profile| Opt::new(profile.id.as_str(), profile.name.as_str())).collect();
        if active.is_none() {
            options.insert(0, Opt::new("", env.t("profile.none")));
        }
        let value = active.unwrap_or_default().to_owned();
        rows.push(Field::new("profile", env.t("profile.use"), Control::Select { options, value }));
        if active.is_some() {
            rows.push(button(env, "profileCopy", "profile.copyTitle", "profile.copy"));
            rows.push(button(env, "profileRemove", "profile.removeTitle", "profile.remove"));
        }
        let options = choices.custom_profiles.iter().map(|profile| Opt::new(profile.id.as_str(), profile.name.as_str())).collect();
        let values = choices.custom_profiles.iter().filter(|profile| profile.enabled).map(|profile| profile.id.clone()).collect();
        rows.push(Field::new("profiles", env.t("profile.enabled"), Control::Multi { options, values }));
    }
    Some(Section { title: env.t("profile.title").to_owned(), hint: env.t("profile.help").to_owned(), rows })
}

fn switches(ai: &AiServices, env: &Env) -> Section {
    let all = ai.all_engines();
    let options = all.iter().map(|id| Opt::new(id.as_str(), name_of(ai, id, env))).collect();
    let values = all.iter().filter(|id| ai.choices.is_enabled(id)).cloned().collect();
    let rows = vec![field("providers", env.t("switches.shown").to_owned(), env.t("switches.keepOne"), Control::Multi { options, values })];
    Section { title: env.t("switches.title").to_owned(), hint: env.t("switches.help").to_owned(), rows }
}
