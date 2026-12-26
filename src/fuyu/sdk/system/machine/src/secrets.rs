//! `secrets/v1`: passwords and tokens kept in the system credential store.
//!
//! A plugin sees its own secrets. Another plugin's are reached only by naming
//! that plugin in full, and the host notes it down. A private key is the
//! exception: no other plugin reads it, and once `crypto/v1` has taken it over
//! its own plugin does not either; both answer `protected`. A secret that is not there
//! answers `not-found`; one that cannot be read answers with another code, so
//! the two are never mistaken for each other.

use std::{
    collections::BTreeMap,
    fmt,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "secrets/v1";

/// How many secrets one plugin can keep.
pub const MAX_NAMES: usize = 32;

/// How long a name can be.
pub const MAX_NAME_LENGTH: usize = 64;

/// How many characters a value can hold.
pub const MAX_VALUE_LENGTH: usize = 8192;

/// Whether `name` can name a secret: letters, digits, `.`, `_` and `-`,
/// starting with a letter or digit, at most [`MAX_NAME_LENGTH`].
pub fn name_fits(name: &str) -> bool {
    let mut chars = name.chars();
    name.len() <= MAX_NAME_LENGTH
        && chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// Whether `value` can be kept: not empty, at most [`MAX_VALUE_LENGTH`]
/// characters.
pub fn value_fits(value: &str) -> bool {
    !value.is_empty() && value.chars().nth(MAX_VALUE_LENGTH).is_none()
}

/// Which secret to read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Get {
    /// The name it was kept under.
    pub name: String,
    /// The full id of another plugin, to read one of its secrets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
}

impl Get {
    pub fn new(name: String) -> Self {
        Self { name, plugin: None }
    }
}

fuyu_api::setters!(Get { with_plugin => plugin: Option<String> });

/// A secret to keep, replacing the one of the same name.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Set {
    /// The name to keep it under.
    pub name: String,
    /// The secret itself.
    pub value: String,
}

impl Set {
    pub const fn new(name: String, value: String) -> Self {
        Self { name, value }
    }
}

impl fmt::Debug for Set {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Set")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Which secret to forget.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Remove {
    /// The name it was kept under.
    pub name: String,
}

impl Remove {
    pub const fn new(name: String) -> Self {
        Self { name }
    }
}

/// Whose names to list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct List {
    /// The full id of another plugin, to list its names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
}

impl List {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(List { with_plugin => plugin: Option<String> });

/// A secret read back.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Secret {
    /// The secret itself.
    pub value: String,
}

impl Secret {
    pub const fn new(value: String) -> Self {
        Self { value }
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Secret").finish_non_exhaustive()
    }
}

/// The names kept, in order. Values are never listed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Names {
    /// The names.
    pub names: Vec<String>,
}

impl Names {
    pub const fn new(names: Vec<String>) -> Self {
        Self { names }
    }
}

service! {
    /// Passwords and tokens in the system credential store.
    pub trait Secrets as SecretsV1 = "secrets/v1" {
        /// Reads one secret. Answers `not-found` when there is none.
        async fn get(Get) -> Secret;
        /// Keeps a secret. Answers `busy` past [`MAX_NAMES`].
        async fn set(Set) -> ();
        /// Forgets a secret. Forgetting one that is not there succeeds.
        async fn remove(Remove) -> ();
        /// The names kept.
        async fn list(List) -> Names;
    }
}

type Held = BTreeMap<(String, String), String>;

/// A secrets service for plugin tests, kept in memory.
#[derive(Default)]
pub struct FakeSecrets {
    held: Mutex<Held>,
    unreadable: AtomicBool,
}

impl FakeSecrets {
    /// Keeps a secret as `plugin`, such as another plugin's one to read.
    pub fn put(&self, plugin: &str, name: &str, value: &str) {
        self.lock()
            .insert((plugin.to_owned(), name.to_owned()), value.to_owned());
    }

    /// Makes every call fail from here on, as a locked credential store does.
    pub fn set_unreadable(&self, unreadable: bool) {
        self.unreadable.store(unreadable, Ordering::SeqCst);
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn open(&self, caller: &Caller) -> Result<String, Failure> {
        if self.unreadable.load(Ordering::SeqCst) {
            return Err(Failure::new("failed", "the credential store refused"));
        }
        match caller.plugin() {
            Some(plugin) => Ok(plugin.to_owned()),
            None => Err(refuse("only a plugin keeps secrets")),
        }
    }

    fn names(&self, plugin: &str) -> Vec<String> {
        self.lock()
            .keys()
            .filter(|(owner, _)| owner == plugin)
            .map(|(_, name)| name.clone())
            .collect()
    }

    fn read(&self, caller: &Caller, request: Get) -> Result<Secret, Failure> {
        let owner = self.open(caller)?;
        check(&request.name)?;
        let key = (request.plugin.unwrap_or(owner), request.name);
        match self.lock().get(&key) {
            Some(value) => Ok(Secret {
                value: value.clone(),
            }),
            None => Err(Failure::new(Failure::NOT_FOUND, "no secret of that name")),
        }
    }

    fn keep(&self, caller: &Caller, request: Set) -> Result<(), Failure> {
        let owner = self.open(caller)?;
        check(&request.name)?;
        if !value_fits(&request.value) {
            return Err(refuse("the value is empty or too long"));
        }
        let names = self.names(&owner);
        if !names.contains(&request.name) && names.len() >= MAX_NAMES {
            return Err(Failure::new("busy", "too many secrets"));
        }
        self.put(&owner, &request.name, &request.value);
        Ok(())
    }

    fn forget(&self, caller: &Caller, request: Remove) -> Result<(), Failure> {
        let owner = self.open(caller)?;
        check(&request.name)?;
        self.lock().remove(&(owner, request.name));
        Ok(())
    }

    fn all(&self, caller: &Caller, request: List) -> Result<Names, Failure> {
        let owner = self.open(caller)?;
        Ok(Names {
            names: self.names(&request.plugin.unwrap_or(owner)),
        })
    }
}

fn refuse(why: &str) -> Failure {
    Failure::new(Failure::BAD_PARAMS, why)
}

fn check(name: &str) -> Result<(), Failure> {
    if name_fits(name) {
        Ok(())
    } else {
        Err(refuse("that cannot name a secret"))
    }
}

impl Secrets for FakeSecrets {
    fn get(&self, caller: Caller, request: Get) -> BoxFuture<'_, Result<Secret, Failure>> {
        Box::pin(async move { self.read(&caller, request) })
    }

    fn set(&self, caller: Caller, request: Set) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { self.keep(&caller, request) })
    }

    fn remove(&self, caller: Caller, request: Remove) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { self.forget(&caller, request) })
    }

    fn list(&self, caller: Caller, request: List) -> BoxFuture<'_, Result<Names, Failure>> {
        Box::pin(async move { self.all(&caller, request) })
    }
}

#[cfg(test)]
mod tests {
    use std::{
        future::Future,
        pin::pin,
        sync::Arc,
        task::{Context, Poll, Waker},
    };

    use super::*;

    fn now<T>(future: impl Future<Output = T>) -> T {
        match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("the fake answers at once"),
        }
    }

    fn caller() -> Caller {
        Caller::of(&Arc::from("@fuyu/mail"))
    }

    fn get(name: &str, plugin: Option<&str>) -> Get {
        Get {
            name: name.into(),
            plugin: plugin.map(str::to_owned),
        }
    }

    fn set(name: &str, value: &str) -> Set {
        Set {
            name: name.into(),
            value: value.into(),
        }
    }

    fn code<T: fmt::Debug>(result: Result<T, Failure>) -> String {
        result.expect_err("should fail").code
    }

    #[test]
    fn a_plugin_keeps_reads_lists_and_forgets_its_own() {
        let fake = FakeSecrets::default();
        fake.put("@fuyu/other", "key", "theirs");
        now(fake.set(caller(), set("token", "mine"))).unwrap();
        let read = now(fake.get(caller(), get("token", None))).unwrap();
        assert_eq!(read.value, "mine");
        let named = get("key", Some("@fuyu/other"));
        assert_eq!(now(fake.get(caller(), named)).unwrap().value, "theirs");
        assert_eq!(
            now(fake.list(caller(), List::default())).unwrap().names,
            ["token"]
        );
        let remove = Remove {
            name: "token".into(),
        };
        now(fake.remove(caller(), remove.clone())).unwrap();
        now(fake.remove(caller(), remove)).unwrap();
        assert_eq!(
            code(now(fake.get(caller(), get("token", None)))),
            "not-found"
        );
    }

    #[test]
    fn missing_refused_and_unreadable_have_different_codes() {
        let fake = FakeSecrets::default();
        assert_eq!(code(now(fake.get(caller(), get("key", None)))), "not-found");
        assert_eq!(code(now(fake.set(caller(), set(":x", "v")))), "bad-params");
        assert_eq!(code(now(fake.set(caller(), set("x", "")))), "bad-params");
        let long = "字".repeat(MAX_VALUE_LENGTH + 1);
        assert_eq!(code(now(fake.set(caller(), set("x", &long)))), "bad-params");
        for index in 0..MAX_NAMES {
            now(fake.set(caller(), set(&format!("n{index}"), "v"))).unwrap();
        }
        assert_eq!(code(now(fake.set(caller(), set("more", "v")))), "busy");
        fake.set_unreadable(true);
        assert_eq!(code(now(fake.get(caller(), get("n0", None)))), "failed");
        assert_eq!(code(now(fake.list(caller(), List::default()))), "failed");
    }

    #[test]
    fn a_value_never_shows_when_printed() {
        let printed = format!(
            "{:?} {:?}",
            set("token", "hunter2"),
            Secret {
                value: "hunter2".into()
            }
        );
        assert!(!printed.contains("hunter2"));
    }
}
