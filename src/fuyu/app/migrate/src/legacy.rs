use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use app_kernel::{Did, Kernel, KernelRef, Trail};
use app_system_base::{Code, Error};
use app_system_machine::secrets::{Secrets, Vault, read_whole, room_for_keys};
use fuyu_system_base::{BoxFuture, Caller, Failure};
use fuyu_system_legacy::{Home, Legacy, LegacyV1, Settings, Wanted, secret_name};
use fuyu_system_machine::secrets::name_fits;
use serde::Deserialize;
use serde_json::Value;

use crate::keys::kept_in_backup;
use crate::old::Install;
use crate::source::{self, From, Old, Trouble};
use crate::weblocal::storage::OLD_ORIGIN;
use crate::{scrub, settings, weblocal};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
struct Named<'a> {
    from: &'a str,
    to: &'a str,
    with: Option<(&'a str, &'a str)>,
    crypto_key: bool,
}

impl<'a> Named<'a> {
    const fn same(name: &'a str) -> Self {
        Self { from: name, to: name, with: None, crypto_key: false }
    }

    const fn rename(from: &'a str, to: &'a str) -> Self {
        Self { from, to, with: None, crypto_key: false }
    }

    const fn with(name: &'a str, companion: &'a str) -> Self {
        Self { from: name, to: name, with: Some((companion, companion)), crypto_key: false }
    }

    const fn crypto_key(name: &'a str) -> Self {
        Self { from: name, to: name, with: None, crypto_key: true }
    }
}

enum Source {
    Listed(&'static str),
    Fixed(&'static [Named<'static>]),
    Indexed(&'static str),
    Mailboxes(&'static str),
}

struct Adoptable {
    plugin: &'static str,
    service: &'static str,
    source: Source,
}

const AI_SECRETS: [Named<'static>; 7] = [
    Named::same("deepseek"),
    Named::same("volcengine"),
    Named::same("dashscope"),
    Named::same("moonshot"),
    Named::same("siliconflow"),
    Named::same("openai"),
    Named::with("custom", "custom-key-origins"),
];

const LYRICS_SECRETS: [Named<'static>; 1] = [Named::rename("media-user-token", "apple-music-token")];

const INDEX: &str = "plugin-secrets.json";

const PLAN_SECRETS: [Named<'static>; 2] = [Named::same("glm"), Named::same("kimi")];

const RELAY_SECRETS: [Named<'static>; 3] = [Named::same("openrouter"), Named::same("newapi"), Named::same("sub2api")];

const BARK_SECRETS: [Named<'static>; 1] = [Named::same("device-key")];

const PHONE_SECRETS: [Named<'static>; 3] = [Named::same("identity"), Named::same("relayAccessCode"), Named::same("relayRooms")];

const SYNC_SECRETS: [Named<'static>; 2] = [Named::same("webdav-password"), Named::crypto_key("encryption-data-key")];

const ADOPTABLE: [Adoptable; 10] = [
    Adoptable { plugin: "@fuyu/actions", service: "plugin.actions", source: Source::Indexed("actions") },
    Adoptable { plugin: "@fuyu/calendar", service: "calendar", source: Source::Listed("calendar-sources.json") },
    Adoptable { plugin: "@fuyu/ai-services", service: "translation", source: Source::Fixed(&AI_SECRETS) },
    Adoptable { plugin: "@fuyu/lyrics", service: "apple-music", source: Source::Fixed(&LYRICS_SECRETS) },
    Adoptable { plugin: "@fuyu/agent-usage", service: "plan-usage", source: Source::Fixed(&PLAN_SECRETS) },
    Adoptable { plugin: "@fuyu/agent-usage", service: "relay-balance", source: Source::Fixed(&RELAY_SECRETS) },
    Adoptable { plugin: "@fuyu/mail", service: "qq-mail", source: Source::Mailboxes("fuyu-qq-mail-settings") },
    Adoptable { plugin: "@fuyu/mobile-bridge", service: "plugin.@fuyu/mobile-bridge", source: Source::Fixed(&PHONE_SECRETS) },
    Adoptable { plugin: "@fuyu/push", service: "bark", source: Source::Fixed(&BARK_SECRETS) },
    Adoptable { plugin: "@fuyu/sync", service: "sync", source: Source::Fixed(&SYNC_SECRETS) },
];

pub struct Keys {
    pub old: Arc<dyn Vault>,
    pub new: Secrets,
    pub space: String,
}

impl Keys {
    #[cfg(any(windows, target_os = "macos"))]
    pub fn system(new: Secrets, space: &str) -> Keys {
        Keys { old: Arc::new(app_system_machine::secrets::System), new, space: space.to_owned() }
    }
}

struct Desk {
    install: Install,
    keys: Option<Keys>,
    trail: Trail,
    moving: Mutex<()>,
    kernel: KernelRef,
}

pub fn provide(kernel: &Kernel, install: Install, keys: Option<Keys>) -> Result<(), String> {
    weblocal::clear_leftovers();
    if let Some(keys) = &keys {
        inherit(&install, keys);
    }
    let desk = Arc::new(Desk {
        install,
        keys,
        trail: kernel.trail(),
        moving: Mutex::default(),
        kernel: kernel.downgrade(),
    });
    let service = Arc::new(Service(desk));
    kernel.system(
        "legacy",
        |_| {},
        move |ctx| {
            ctx.provide::<LegacyV1>(service);
            Ok(())
        },
    )
}

fn indexed(home: &Path) -> BTreeMap<String, Vec<String>> {
    let Ok(bytes) = fs::read(home.join(INDEX)) else { return BTreeMap::new() };
    let Ok(all) = serde_json::from_slice::<BTreeMap<String, Value>>(&bytes) else { return BTreeMap::new() };
    all.into_iter()
        .map(|(plugin, names)| {
            let names = names.as_array().into_iter().flatten().filter_map(Value::as_str);
            (plugin, names.filter(|name| name_fits(name)).map(str::to_owned).collect())
        })
        .collect()
}

fn index_is_damaged(home: &Path) -> bool {
    fs::read(home.join(INDEX)).is_ok_and(|bytes| serde_json::from_slice::<BTreeMap<String, Value>>(&bytes).is_err())
}

fn inherit(install: &Install, keys: &Keys) {
    let Some(home) = install.home() else { return };
    for (plugin, names) in indexed(&home) {
        if !plugin.starts_with('@') {
            continue;
        }
        for name in names {
            match exists_in_new(keys, &plugin, &name) {
                Ok(true) => {
                    if let Err(error) = keys.new.inherit(&plugin, &name) {
                        eprintln!("the old secret names of {plugin} were not kept: {}", error.message);
                    }
                }
                Ok(false) => {}
                Err(error) => {
                    eprintln!("the old secret {name} of {plugin} was not checked: {}", error.message);
                }
            }
        }
    }
}

struct Service(Arc<Desk>);

impl Service {
    fn off<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Desk) -> Result<T, Failure> + Send + 'static,
    ) -> BoxFuture<'_, Result<T, Failure>> {
        let desk = Arc::clone(&self.0);
        Box::pin(async move {
            tokio::task::spawn_blocking(move || work(&desk))
                .await
                .unwrap_or_else(|_| Err(Error::failed("reading the old data stopped").into()))
        })
    }
}

impl Legacy for Service {
    fn home(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Home, Failure>> {
        self.off(|desk| Ok(Home::new().with_path(desk.install.home().map(|home| written(&home)))))
    }

    fn settings(&self, _: Caller, wanted: Wanted) -> BoxFuture<'_, Result<Settings, Failure>> {
        self.off(move |desk| Ok(desk.settings(&wanted.keys)))
    }

    fn adopt_secrets(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        self.off(move |desk| desk.adopt(caller.plugin().unwrap_or_default()))
    }

    fn adopt_settings(
        &self,
        caller: Caller,
        values: BTreeMap<String, Value>,
    ) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        self.off(move |desk| desk.carry(caller.plugin().unwrap_or_default(), values))
    }
}

pub(crate) fn stored(install: &Install, wanted: &[String]) -> Settings {
    let nothing = Settings::new(BTreeMap::new(), true);
    let home = install.home();
    if home.is_none() && install.self_contained() {
        return nothing;
    }
    let Some(base) = home.or_else(|| install.app_data.clone()) else { return nothing };
    let mut complete = true;
    let read = install.stores().map_err(Trouble::Io)
        .and_then(|stores| source::read_old(&base, &stores, OLD_ORIGIN, &install.version));
    let mut values = match read {
        Ok(Old::Found { keys, from }) => {
            complete = from != From::SettingsAlone;
            keys
        }
        Ok(Old::NeverRan) => BTreeMap::new(),
        Err(_) => {
            complete = false;
            BTreeMap::new()
        }
    };
    match settings::read(&base) {
        Ok(settings::State::Loaded(document)) => values.extend(document.keys()),
        Ok(settings::State::Damaged(_)) if values.is_empty() => complete = false,
        Ok(_) => {}
        Err(_) => complete = false,
    }
    let values = values
        .into_iter()
        .filter(|(key, _)| kept_in_backup(key) && (wanted.is_empty() || wanted.contains(key)))
        .filter_map(|(key, value)| scrub::setting(&key, value).map(|value| (key, value)))
        .collect();
    Settings::new(values, complete)
}

pub fn host_settings(install: &Install, wanted: &[&str]) -> io::Result<Option<BTreeMap<String, String>>> {
    let home = install.home();
    let web_only = home.is_none();
    if web_only && install.self_contained() {
        return Ok(None);
    }
    let Some(home) = home.or_else(|| install.app_data.clone()) else { return Ok(None) };
    let file = settings::read(&home);
    let loaded = match &file {
        Ok(settings::State::Loaded(document)) => document.keys(),
        _ => BTreeMap::new(),
    };
    let page = install.stores().map_err(Trouble::Io)
        .and_then(|stores| source::read_old(&home, &stores, OLD_ORIGIN, &install.version));
    let mut keys = match page {
        Ok(Old::Found { keys, .. }) => keys,
        Ok(Old::NeverRan) if web_only && loaded.is_empty() => return Ok(None),
        Ok(Old::NeverRan) | Err(Trouble::EmptyButSynced) => BTreeMap::new(),
        Err(_) if wanted.iter().all(|key| loaded.contains_key(*key)) => BTreeMap::new(),
        Err(_) => return Err(io::Error::other("cannot read the old web storage")),
    };
    for (key, text) in loaded {
        if key == "fuyu-desktop-widgets" && keys.contains_key(&key)
            && !serde_json::from_str::<Value>(&text).is_ok_and(|item| item.is_object())
        {
            continue;
        }
        keys.insert(key, text);
    }
    keys.retain(|key, _| wanted.contains(&key.as_str()) && crate::keys::kept_in_settings(key));
    if keys.is_empty() && matches!(file?, settings::State::Damaged(_)) {
        return Err(io::Error::other(settings::FILE));
    }
    Ok(Some(keys))
}

pub(crate) fn object(keys: &BTreeMap<String, String>, key: &str) -> io::Result<Value> {
    let Some(text) = keys.get(key) else { return Ok(Value::Null) };
    serde_json::from_str::<Value>(text).ok().filter(Value::is_object)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, key.to_owned()))
}

fn written(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) { text.replace('\\', "/") } else { text.into_owned() }
}

impl Desk {
    fn settings(&self, wanted: &[String]) -> Settings {
        stored(&self.install, wanted)
    }

    fn carry(&self, plugin: &str, values: BTreeMap<String, Value>) -> Result<Vec<String>, Failure> {
        if plugin.is_empty() {
            return Ok(Vec::new());
        }
        let kernel = self.kernel.upgrade().ok_or_else(|| Error::failed("Fuyu is closing"))?;
        let mut written = Vec::new();
        for (key, value) in values {
            if kernel.adopt(plugin, &key, value).map_err(Error::failed)? {
                written.push(key);
            }
        }
        Ok(written)
    }

    fn may_hold_secrets(&self, home: Option<&Path>) -> bool {
        self.keys.is_some() || home.is_some()
            || self.install.stores().is_ok_and(|stores| stores.leveldb.is_some() || stores.sqlite.is_some())
    }

    fn names(&self, wanted: &Adoptable, home: Option<&Path>) -> Result<Vec<String>, Failure> {
        match (&wanted.source, home) {
            (Source::Listed(list), Some(home)) => listed(&home.join(list)),
            (Source::Indexed(old), Some(home)) => {
                let service = |keys: &Keys| format!("{}{}", keys.space, wanted.service);
                let held = match &self.keys {
                    Some(keys) => keys.old.accounts(&service(keys))?,
                    None => None,
                };
                if held.is_none() && index_is_damaged(home) {
                    return Err(Error::new(Code::Damaged, "the old list is damaged").into());
                }
                let mut names: BTreeSet<String> = indexed(home).remove(*old).unwrap_or_default().into_iter().collect();
                names.extend(held.into_iter().flatten().filter(|name| name_fits(name) && !name.contains(':')));
                Ok(names.into_iter().collect())
            }
            (Source::Mailboxes(key), _) => {
                let mut names = self.settings(&[(*key).to_owned()]).values.get(*key).map(|text| mailboxes(text)).unwrap_or_default();
                if let Some(keys) = &self.keys {
                    names.extend(keys.old.accounts(&format!("{}{}", keys.space, wanted.service))?.into_iter().flatten());
                }
                names.retain(|name| name.contains('@') && !name.contains(':'));
                Ok(names.into_iter().collect())
            }
            _ => Ok(Vec::new()),
        }
    }

    fn adopt(&self, plugin: &str) -> Result<Vec<String>, Failure> {
        let home = self.install.home();
        if home.is_none() && self.install.self_contained() {
            return Ok(Vec::new());
        }
        let mut sets = Vec::new();
        for wanted in ADOPTABLE.iter().filter(|wanted| wanted.plugin == plugin) {
            let names = self.names(wanted, home.as_deref())?;
            sets.push((wanted, names.into_iter().map(|name| (secret_name(&name), name)).collect::<Vec<_>>()));
        }
        let mut entries: Vec<(&str, Named<'_>)> = Vec::new();
        for (wanted, names) in &sets {
            match wanted.source {
                Source::Fixed(fixed) if self.may_hold_secrets(home.as_deref()) => {
                    entries.extend(fixed.iter().map(|entry| (wanted.service, *entry)));
                }
                _ => entries.extend(names.iter().map(|(to, from)| (wanted.service, Named::rename(from, to)))),
            }
        }
        if entries.is_empty() {
            return Ok(Vec::new());
        }
        let keys = self.keys.as_ref().ok_or_else(|| Error::failed("the credential store is not available"))?;
        let _turn = self.moving.lock().unwrap_or_else(PoisonError::into_inner);
        let mut moved = Vec::new();
        let mut failed = Vec::new();
        for (service, entry) in entries {
            let old = format!("{}{service}", keys.space);
            match move_one(keys, plugin, service, entry) {
                Ok(done) => {
                    for (from, to) in done {
                        self.trail.note(plugin, Did::OtherSecret, &format!("{old}/{}", secret_name(from)));
                        moved.push(to.to_owned());
                    }
                }
                Err(error) => failed.push(error.code),
            }
        }
        match failed.first() {
            None => Ok(moved),
            Some(&code) => {
                let message = format!("{} old secrets could not be moved", failed.len());
                Err(Error::new(code, message).into())
            }
        }
    }
}

fn exists_in_new(keys: &Keys, plugin: &str, name: &str) -> Result<bool, Error> {
    match keys.new.get(plugin, None, name) {
        Ok(_) => Ok(true),
        Err(error) if error.code == Code::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn read_old<'a>(keys: &Keys, old: &str, name: &'a str) -> Result<Option<(&'a str, String)>, Error> {
    Ok(read_whole(&*keys.old, old, name)?.filter(|value| !value.is_empty()).map(|value| (name, value)))
}

fn target_owner<'a>(plugin: &'a str, entry: Named<'_>) -> Cow<'a, str> {
    if entry.crypto_key { Cow::Owned(room_for_keys(plugin)) } else { Cow::Borrowed(plugin) }
}

fn encode_symmetric_key(hex: &str) -> Result<String, Error> {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let trimmed = hex.trim();
    if trimmed.len() != 64 || !trimmed.is_ascii() {
        return Err(Error::damaged("the old encryption key is damaged"));
    }
    let mut bytes = [0u8; 32];
    for (index, slot) in bytes.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&trimmed[index * 2..index * 2 + 2], 16)
            .map_err(|_| Error::damaged("the old encryption key is damaged"))?;
    }
    let mut out = String::with_capacity(47);
    out.push_str("sym:");
    for chunk in bytes.as_chunks::<3>().0 {
        let triple = (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8) | u32::from(chunk[2]);
        out.push(char::from(TABLE[((triple >> 18) & 0x3f) as usize]));
        out.push(char::from(TABLE[((triple >> 12) & 0x3f) as usize]));
        out.push(char::from(TABLE[((triple >> 6) & 0x3f) as usize]));
        out.push(char::from(TABLE[(triple & 0x3f) as usize]));
    }
    let tail = (u32::from(bytes[30]) << 8) | u32::from(bytes[31]);
    out.push(char::from(TABLE[((tail >> 10) & 0x3f) as usize]));
    out.push(char::from(TABLE[((tail >> 4) & 0x3f) as usize]));
    out.push(char::from(TABLE[((tail << 2) & 0x3f) as usize]));
    bytes.fill(0);
    Ok(out)
}

fn move_one<'a>(keys: &Keys, plugin: &str, service: &str, entry: Named<'a>) -> Result<Vec<(&'a str, &'a str)>, Error> {
    let (place, mark) = (secret_name(service), secret_name(entry.from));
    if keys.new.was_carried(plugin, &place, &mark)? {
        return Ok(Vec::new());
    }
    let old = format!("{}{service}", keys.space);
    let pending = secret_name(&format!("moving-{service}"));
    let done = if let Some(pair) = entry.with && keys.new.was_carried(plugin, &pending, &mark)? {
        resume_pair(keys, plugin, &old, entry, pair)?
    } else {
        copy_one(keys, plugin, &old, entry, &pending)?
    };
    let owner = target_owner(plugin, entry);
    let primary = exists_in_new(keys, &owner, entry.to)?;
    if let Some((_, name)) = entry.with && keys.new.was_carried(plugin, &pending, &mark)?
        && (!primary || !exists_in_new(keys, &owner, name)?)
    {
        return Err(Error::failed("the interrupted pair is not complete"));
    }
    if primary {
        keys.new.mark_carried(plugin, &place, &mark)?;
    }
    Ok(done)
}

fn resume_pair<'a>(
    keys: &Keys,
    plugin: &str,
    old: &str,
    entry: Named<'a>,
    (from, to): (&'a str, &'a str),
) -> Result<Vec<(&'a str, &'a str)>, Error> {
    let changed = || Error::failed("the interrupted pair no longer matches its source");
    let mut missing = Vec::new();
    for (source, target) in [(entry.from, entry.to), (from, to)] {
        let (_, value) = read_old(keys, old, source)?.ok_or_else(changed)?;
        match keys.new.get(plugin, None, target) {
            Ok(held) if held == value => {}
            Ok(_) => return Err(changed()),
            Err(error) if error.code == Code::NotFound => missing.push((source, target, value)),
            Err(error) => return Err(error),
        }
    }
    let mut done = Vec::new();
    for (source, target, value) in missing {
        keys.new.set(plugin, target, &value)?;
        done.push((source, target));
    }
    Ok(done)
}

fn copy_one<'a>(keys: &Keys, plugin: &str, old: &str, entry: Named<'a>, pending: &str) -> Result<Vec<(&'a str, &'a str)>, Error> {
    let owner = target_owner(plugin, entry);
    if exists_in_new(keys, &owner, entry.to)? {
        return Ok(Vec::new());
    }
    if let Some((_, comp_to)) = entry.with
        && exists_in_new(keys, &owner, comp_to)?
    {
        return Ok(Vec::new());
    }
    let Some((_, raw)) = read_old(keys, old, entry.from)? else { return Ok(Vec::new()) };
    let value = if entry.crypto_key { encode_symmetric_key(&raw)? } else { raw };
    let companion = match entry.with {
        None => None,
        Some((comp_from, comp_to)) => read_old(keys, old, comp_from)?.map(|(_, value)| (comp_from, comp_to, value)),
    };
    if companion.is_some() {
        keys.new.mark_carried(plugin, pending, &secret_name(entry.from))?;
    }
    keys.new.set(&owner, entry.to, &value)?;
    let mut done = vec![(entry.from, entry.to)];
    if let Some((comp_from, comp_to, comp_value)) = companion {
        if let Err(error) = keys.new.set(&owner, comp_to, &comp_value) {
            let _ = keys.new.remove(&owner, entry.to);
            return Err(error);
        }
        done.push((comp_from, comp_to));
    }
    Ok(done)
}

fn mailboxes(text: &str) -> BTreeSet<String> {
    let Ok(old) = serde_json::from_str::<Value>(text) else { return BTreeSet::new() };
    let several = old.get("accounts").and_then(Value::as_array).into_iter().flatten();
    several
        .chain([&old])
        .filter_map(|one| one.get("email").and_then(Value::as_str))
        .map(|email| email.trim().to_ascii_lowercase())
        .collect()
}

fn listed(file: &Path) -> Result<Vec<String>, Failure> {
    #[derive(Deserialize)]
    struct Entry {
        id: String,
    }
    let text = match fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(Error::failed(format!("the old list could not be read: {}", error.kind())).into()),
    };
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let entries: Vec<Entry> =
        serde_json::from_str(text).map_err(|_| Error::new(Code::Damaged, "the old list is damaged"))?;
    Ok(entries.into_iter().map(|entry| entry.id).filter(|id| name_fits(id)).collect())
}
