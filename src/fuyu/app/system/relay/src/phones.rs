use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use fuyu_system_base::{Caller, Failure};
use fuyu_system_relay::{NUMBERS_BELOW, Phone, Shown, code};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const TAP_FOR: Duration = Duration::from_secs(10);
const PASS_FOR: Duration = Duration::from_secs(10);
const MOST_TAPS_OF_ONE: usize = 8;
const MOST_PHONES: usize = 64;
const LONGEST_TAP: usize = 1024;
const LONGEST_NAME: usize = 64;
const PUBLIC: usize = 65;

pub trait Kept: Send + Sync {
    fn read(&self) -> Result<Option<String>, String>;
    fn write(&self, text: &str) -> Result<(), String>;
}

pub trait Shipped: Send + Sync {
    fn is_shipped(&self, plugin: &str) -> bool;
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Roles {
    pub phone: String,
    pub list: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Paired {
    pub public: String,
    pub name: String,
    pub first_ms: u64,
    pub may_allow: bool,
}

impl Paired {
    pub fn fingerprint(&self) -> String {
        let public = URL_SAFE_NO_PAD.decode(&self.public).unwrap_or_default();
        let digest = Sha256::digest(&public);
        let parts: Vec<String> = digest[..10].chunks(2).map(|pair| format!("{:02X}{:02X}", pair[0], pair[1])).collect();
        parts.join("-")
    }

    pub fn shown(&self) -> String {
        format!("{} ({})", self.name, self.fingerprint())
    }
}

struct Tap {
    key: u64,
    public: String,
    number: u64,
    at: Instant,
}

struct Pass {
    key: u64,
    public: String,
    shown: Shown,
    at: Instant,
}

#[derive(Default)]
struct Book {
    kept: Option<Vec<Paired>>,
    here: Option<Vec<Phone>>,
    numbers: HashMap<u64, Shown>,
    taps: Vec<Tap>,
    passes: Vec<Pass>,
    unsaved: bool,
}

struct Inner {
    roles: Roles,
    kept: Box<dyn Kept>,
    shipped: Box<dyn Shipped>,
    keeping: Mutex<()>,
    book: Mutex<Book>,
}

#[derive(Clone)]
pub struct Phones(Arc<Inner>);

#[derive(Deserialize)]
struct Frame {
    t: String,
    m: String,
    p: Allows,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Allows {
    id: u64,
    decision: String,
}

fn number_allowed(plain: &[u8]) -> Option<u64> {
    if plain.len() > LONGEST_TAP {
        return None;
    }
    let frame: Frame = serde_json::from_slice(plain).ok()?;
    let allows = frame.t == "req" && frame.m == "approvals.decide" && frame.p.decision == "allow";
    allows.then_some(frame.p.id)
}

fn encoded(public: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(public)
}

fn turns_or_hides(letter: char) -> bool {
    let point = u32::from(letter);
    matches!(point, 0x00AD | 0x061C | 0x180E | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x206F | 0xFEFF)
}

fn name_of(phone: &Phone) -> String {
    let seen = |letter: &char| !letter.is_control() && !turns_or_hides(*letter);
    phone.name.chars().filter(seen).take(LONGEST_NAME).collect()
}

fn failed(why: impl ToString) -> Failure {
    Failure::new("failed", why.to_string())
}

pub(crate) fn not_allowed(why: &str) -> Failure {
    Failure::new(code::NOT_USER, why)
}

fn only_said_by(caller: &Caller, plugins: &[&str]) -> bool {
    caller.path.iter().map(AsRef::as_ref).eq(plugins.iter().copied())
}

impl Book {
    fn known(&self, public: &str) -> Option<&Paired> {
        let here = self.here.as_ref()?.iter().any(|phone| encoded(&phone.public.0) == public);
        self.kept.as_ref()?.iter().find(|phone| here && phone.public == public)
    }

    fn drop_phone(&mut self, public: &str) {
        self.taps.retain(|tap| tap.public != public);
        self.passes.retain(|pass| pass.public != public);
    }

    fn drop_unknown(&mut self) {
        let known = |public: &str| self.known(public).is_some();
        let gone: Vec<String> = self
            .taps
            .iter()
            .map(|tap| &tap.public)
            .chain(self.passes.iter().map(|pass| &pass.public))
            .filter(|public| !known(public))
            .cloned()
            .collect();
        gone.iter().for_each(|public| self.drop_phone(public));
    }

    fn age(&mut self) {
        self.taps.retain(|tap| tap.at.elapsed() < TAP_FOR);
        self.passes.retain(|pass| pass.at.elapsed() < PASS_FOR);
    }
}

fn joined(kept: &[Paired], here: &[Phone]) -> Vec<Paired> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64);
    let mut all: Vec<Paired> = Vec::new();
    for phone in here {
        let public = encoded(&phone.public.0);
        if all.iter().any(|known| known.public == public) {
            continue;
        }
        let before = kept.iter().find(|known| known.public == public);
        let (first_ms, may_allow) = before.map_or((now, false), |known| (known.first_ms, known.may_allow));
        all.push(Paired { public, name: name_of(phone), first_ms, may_allow });
    }
    all
}

impl Phones {
    pub fn new(roles: Roles, kept: Box<dyn Kept>, shipped: Box<dyn Shipped>) -> Self {
        Self(Arc::new(Inner { roles, kept, shipped, keeping: Mutex::default(), book: Mutex::default() }))
    }

    pub fn remote(&self) -> &str {
        &self.0.roles.phone
    }

    pub fn list(&self) -> Result<Vec<Paired>, String> {
        let _keeping = self.keeping();
        self.load()?;
        let book = self.book();
        let all = book.kept.iter().flatten();
        Ok(all.filter(|phone| book.known(&phone.public).is_some()).cloned().collect())
    }

    pub fn let_allow(&self, public: &str, may: bool) -> Result<(), String> {
        let _keeping = self.keeping();
        let mut phones = self.load()?;
        if self.book().known(public).is_none() {
            return Err("this phone is not paired any more".to_owned());
        }
        for phone in phones.iter_mut().filter(|phone| phone.public == public) {
            phone.may_allow = may;
        }
        if !may {
            let mut book = self.book();
            book.kept = Some(phones.clone());
            book.drop_phone(public);
        }
        self.keep(&phones)?;
        self.book().kept = Some(phones);
        Ok(())
    }

    pub fn told(&self, caller: &Caller, phones: Vec<Phone>) -> Result<(), Failure> {
        if !only_said_by(caller, &[self.remote()]) || !self.is_shipped(self.remote()) {
            return Err(not_allowed("只有通过市场验签的手机插件能上报设备 / Only the verified phone plugin can report phones"));
        }
        if phones.len() > MOST_PHONES || phones.iter().any(|phone| phone.public.0.len() != PUBLIC) {
            return Err(Failure::new(Failure::BAD_PARAMS, "not a list of phones"));
        }
        let _keeping = self.keeping();
        {
            let mut book = self.book();
            book.here = Some(phones.clone());
            book.drop_unknown();
        }
        let before = self.load().map_err(failed)?;
        let now = joined(&before, &phones);
        self.book().kept = Some(now.clone());
        if now == before && !self.book().unsaved { Ok(()) } else { self.keep(&now).map_err(failed) }
    }

    pub(crate) fn check_number_caller(&self, caller: &Caller) -> Result<(), Failure> {
        if caller.plugin() != Some(self.remote()) || !self.is_shipped(self.remote()) {
            return Err(not_allowed("只有通过市场验签的手机插件能获取编号 / Only the verified phone plugin can get numbers"));
        }
        Ok(())
    }

    pub fn number(&self, caller: &Caller, shown: &Shown) -> Result<u64, Failure> {
        self.check_number_caller(caller)?;
        let mut book = self.book();
        if let Some((number, _)) = book.numbers.iter().find(|(_, known)| *known == shown) {
            return Ok(*number);
        }
        loop {
            let mut bytes = [0; 8];
            getrandom::fill(&mut bytes).map_err(failed)?;
            let number = u64::from_le_bytes(bytes) % NUMBERS_BELOW;
            if number > 0 && !book.numbers.contains_key(&number) {
                book.numbers.insert(number, shown.clone());
                return Ok(number);
            }
        }
    }

    pub fn is_phone(&self, caller: &Caller) -> bool {
        let Roles { phone, list } = &self.0.roles;
        only_said_by(caller, &[phone, list]) && self.is_shipped(phone) && self.is_shipped(list)
    }

    pub fn pass(&self, caller: &Caller, shown: &Shown) -> Result<Paired, (Option<Paired>, &'static str)> {
        if !self.is_phone(caller) {
            return Err((None, "只有通过市场验签的官方插件能转交手机审批 / Only verified official plugins can pass on phone approvals"));
        }
        let mut book = self.book();
        book.age();
        let number = book.numbers.iter().find(|(_, known)| *known == shown).map(|(number, _)| *number);
        let at = number.and_then(|number| book.taps.iter().position(|tap| tap.number == number));
        let Some(at) = at else { return Err((None, "no phone asked for this")) };
        let tap = book.taps.remove(at);
        let phone = book.known(&tap.public).cloned();
        let Some(phone) = phone.clone().filter(|phone| phone.may_allow) else {
            return Err((phone, "the user did not let this phone allow"));
        };
        book.passes.retain(|pass| pass.shown != *shown);
        book.passes.push(Pass { key: tap.key, public: tap.public, shown: shown.clone(), at: Instant::now() });
        Ok(phone)
    }

    pub fn called(&self, phone: &Paired) -> String {
        let book = self.book();
        let mut others = book.kept.iter().flatten().filter(|other| other.public != phone.public);
        if others.any(|other| other.name == phone.name) { phone.shown() } else { phone.name.clone() }
    }

    pub fn redeem(&self, caller: &Caller, holder: &str, shown: &Shown) -> Option<Paired> {
        let list = &self.0.roles.list;
        let mut book = self.book();
        book.age();
        let at = book.passes.iter().position(|pass| pass.shown == *shown)?;
        let pass = book.passes.remove(at);
        let phone = book.known(&pass.public).filter(|phone| phone.may_allow).cloned();
        drop(book);
        let ours = [self.remote(), list, holder].iter().all(|plugin| self.is_shipped(plugin));
        phone.filter(|_| ours && only_said_by(caller, &[list, holder]))
    }

    pub fn heard(&self, plugin: &str, key: u64, peers: &[Vec<u8>], plain: &[u8]) {
        if plugin != self.remote() || peers.is_empty() {
            return;
        }
        let Some(number) = number_allowed(plain) else { return };
        let mut book = self.book();
        book.age();
        let peers = peers.iter().map(|public| encoded(public));
        let known: Vec<String> = peers.filter(|public| book.known(public).is_some()).collect();
        if let [public] = &known[..]
            && book.taps.iter().filter(|tap| tap.public == *public).count() < MOST_TAPS_OF_ONE
        {
            book.taps.push(Tap { key, public: public.clone(), number, at: Instant::now() });
        }
    }

    pub fn keys_dropped(&self, plugin: &str, keys: &[u64]) {
        if plugin == self.remote() {
            let mut book = self.book();
            book.taps.retain(|tap| !keys.contains(&tap.key));
            book.passes.retain(|pass| !keys.contains(&pass.key));
        }
    }

    pub fn stopped(&self, plugin: &str) {
        if plugin == self.remote() || plugin == self.0.roles.list {
            let mut book = self.book();
            book.taps.clear();
            book.passes.clear();
        }
    }

    pub(crate) fn moved(&self, id: &str) {
        let mut book = self.book();
        let numbers: Vec<u64> = book.numbers.iter().filter(|(_, shown)| shown.id == id).map(|(number, _)| *number).collect();
        book.taps.retain(|tap| !numbers.contains(&tap.number));
        book.passes.retain(|pass| pass.shown.id != id);
    }

    pub(crate) fn over(&self, id: &str) {
        self.moved(id);
        self.book().numbers.retain(|_, shown| shown.id != id);
    }

    pub(crate) fn drop_shown(&self, shown: &Shown) {
        let mut book = self.book();
        let numbers: Vec<u64> = book
            .numbers
            .iter()
            .filter(|(_, known)| *known == shown)
            .map(|(number, _)| *number)
            .collect();
        book.taps.retain(|tap| !numbers.contains(&tap.number));
        book.passes.retain(|pass| pass.shown != *shown);
        book.numbers.retain(|_, known| known != shown);
    }

    fn load(&self) -> Result<Vec<Paired>, String> {
        if let Some(phones) = &self.book().kept {
            return Ok(phones.clone());
        }
        let text = self.0.kept.read()?.unwrap_or_default();
        let read: Vec<Paired> = serde_json::from_str(&text).unwrap_or_default();
        self.book().kept = Some(read.clone());
        Ok(read)
    }

    fn keep(&self, phones: &[Paired]) -> Result<(), String> {
        let text = serde_json::to_string(phones).map_err(|error| error.to_string())?;
        let written = self.0.kept.write(&text);
        self.book().unsaved = written.is_err();
        written
    }

    pub(crate) fn is_shipped(&self, plugin: &str) -> bool {
        self.0.shipped.is_shipped(plugin)
    }

    fn keeping(&self) -> MutexGuard<'_, ()> {
        self.0.keeping.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn book(&self) -> MutexGuard<'_, Book> {
        self.0.book.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[cfg(test)]
    pub(crate) fn age_by(&self, by: Duration) {
        let mut book = self.book();
        let older = |at: Instant| at.checked_sub(by).unwrap_or(at);
        book.taps.iter_mut().for_each(|tap| tap.at = older(tap.at));
        book.passes.iter_mut().for_each(|pass| pass.at = older(pass.at));
    }
}
