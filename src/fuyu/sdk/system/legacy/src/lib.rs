//! `legacy/v1`: what the previous Fuyu left on this computer, for a plugin to
//! import on its first start.
//!
//! The plugin asks where the old files are, reads them itself and writes its
//! own storage. The old files belong to the old app, which the user may go back
//! to: read them, never write, rename or remove them. Read files through
//! `fs/v1`; open an old SQLite database with `db/v1` and `readOnly`.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The service name.
pub const SERVICE: &str = "legacy/v1";

/// The name an old secret has in `secrets/v1`. A name that fits there stays as
/// it is. Any other, such as a mail address, becomes `old-` and 16 hexadecimal
/// digits that are always the same for the same old name.
pub fn secret_name(old: &str) -> String {
    let fits = old.len() <= 64
        && old.starts_with(|c: char| c.is_ascii_alphanumeric())
        && old.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    if fits {
        return old.to_owned();
    }
    let hash = old.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("old-{hash:016x}")
}

/// Where the old files are.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Home {
    /// The old data folder, written with forward slashes. None when the old app
    /// left nothing here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

impl Home {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Home { with_path => path: Option<String> });

/// Which of the old interface settings to read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Wanted {
    /// The old storage keys, such as `fuyu-settings`. Empty asks for all of
    /// them.
    pub keys: Vec<String>,
}

impl Wanted {
    pub const fn new(keys: Vec<String>) -> Self {
        Self { keys }
    }
}

/// The old interface settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Settings {
    /// Each key that was there, with its value as the old app stored it: often
    /// JSON text. Passwords, tokens and the like are taken out.
    pub values: BTreeMap<String, String>,
    /// False when some of the old settings could not be read this time, so
    /// `values` may miss keys the user had. Ask again on a later start before
    /// treating a missing key as never set.
    pub complete: bool,
}

impl Settings {
    pub const fn new(values: BTreeMap<String, String>, complete: bool) -> Self {
        Self { values, complete }
    }
}

service! {
    /// What the previous Fuyu left on this computer.
    pub trait Legacy as LegacyV1 = "legacy/v1" {
        /// Where the old data folder is.
        async fn home(()) -> Home;
        /// Reads old interface settings.
        async fn settings(Wanted) -> Settings;
        /// Copies the passwords the old built-in feature kept, now this
        /// plugin's job, into the plugin's own `secrets/v1`, under the names
        /// the old app used, or [`secret_name`] where those do not fit. Answers the names copied by this call; the values
        /// are never handed over. A name the plugin already has is left as it
        /// is, and the old entry stays. Only some official plugins have any:
        /// for the others the answer is empty. Fails when an entry could not be
        /// moved, keeping those already moved; calling again moves the rest.
        /// Call it once, while importing: a later call would bring back a
        /// secret the user has removed since.
        async fn adopt_secrets(()) -> Vec<String>, within 120;
        /// Carries choices made in the old app into the calling plugin's own
        /// settings. The plugin turns what `settings` answered into its own
        /// keys and values; the main program writes them. A key the user has
        /// already chosen here is left as it is, and so is a key the plugin
        /// does not declare and a value of another JSON type than its default.
        /// Answers the keys written. The plugin is told of the new values the
        /// same way as when the user changes them.
        async fn adopt_settings(BTreeMap<String, Value>) -> Vec<String>;
    }
}

#[derive(Default)]
struct Held {
    home: Option<String>,
    values: BTreeMap<String, String>,
    incomplete: bool,
    secrets: BTreeSet<(String, String)>,
    refusing: bool,
    asked: usize,
    chosen: BTreeSet<String>,
    carried: BTreeMap<String, Value>,
}

/// A `legacy/v1` for plugin tests: a computer with nothing old on it until told
/// otherwise.
#[derive(Default)]
pub struct FakeLegacy {
    held: Mutex<Held>,
}

impl FakeLegacy {
    /// Says where the old data folder is.
    pub fn set_home(&self, path: &str) {
        self.lock().home = Some(path.replace('\\', "/"));
    }

    /// Keeps one old setting.
    pub fn put(&self, key: &str, value: &str) {
        self.lock().values.insert(key.to_owned(), value.to_owned());
    }

    /// Answers `complete: false` from here on, or true again.
    pub fn set_incomplete(&self, incomplete: bool) {
        self.lock().incomplete = incomplete;
    }

    /// Leaves one secret waiting for `plugin` to adopt.
    pub fn put_secret(&self, plugin: &str, name: &str) {
        self.lock()
            .secrets
            .insert((plugin.to_owned(), name.to_owned()));
    }

    /// Refuses `adopt_secrets` from here on, as a locked keychain does, or
    /// answers it again.
    pub fn set_refusing(&self, refusing: bool) {
        self.lock().refusing = refusing;
    }

    /// How many times `adopt_secrets` was called.
    pub fn asked(&self) -> usize {
        self.lock().asked
    }

    /// Says the user has already chosen this setting here, so nothing old
    /// replaces it.
    pub fn choose(&self, key: &str) {
        self.lock().chosen.insert(key.to_owned());
    }

    /// The settings carried over so far.
    pub fn carried(&self) -> BTreeMap<String, Value> {
        self.lock().carried.clone()
    }

    fn carry(&self, values: BTreeMap<String, Value>) -> Vec<String> {
        let mut held = self.lock();
        let mut written = Vec::new();
        for (key, value) in values {
            if held.chosen.insert(key.clone()) {
                held.carried.insert(key.clone(), value);
                written.push(key);
            }
        }
        written
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn read(&self, wanted: Wanted) -> Settings {
        let held = self.lock();
        let values = held
            .values
            .iter()
            .filter(|(key, _)| wanted.keys.is_empty() || wanted.keys.contains(key))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        Settings {
            values,
            complete: !held.incomplete,
        }
    }

    fn adopt(&self, caller: &Caller) -> Vec<String> {
        let mut held = self.lock();
        let (taken, left): (BTreeSet<_>, BTreeSet<_>) = std::mem::take(&mut held.secrets)
            .into_iter()
            .partition(|(plugin, _)| Some(plugin.as_str()) == caller.plugin());
        held.secrets = left;
        taken.into_iter().map(|(_, name)| name).collect()
    }
}

impl Legacy for FakeLegacy {
    fn home(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Home, Failure>> {
        Box::pin(async move {
            Ok(Home {
                path: self.lock().home.clone(),
            })
        })
    }

    fn settings(&self, _: Caller, wanted: Wanted) -> BoxFuture<'_, Result<Settings, Failure>> {
        Box::pin(async move { Ok(self.read(wanted)) })
    }

    fn adopt_secrets(&self, caller: Caller, (): ()) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        Box::pin(async move {
            let refusing = {
                let mut held = self.lock();
                held.asked += 1;
                held.refusing
            };
            if refusing {
                return Err(Failure::new("os-permission", "the old secrets could not be read"));
            }
            Ok(self.adopt(&caller))
        })
    }

    fn adopt_settings(
        &self,
        _: Caller,
        values: BTreeMap<String, Value>,
    ) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        Box::pin(async move { Ok(self.carry(values)) })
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

    fn now<T>(future: impl Future<Output = Result<T, Failure>>) -> T {
        match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value.expect("the fake never fails"),
            Poll::Pending => panic!("the fake answers at once"),
        }
    }

    fn of(plugin: &str) -> Caller {
        Caller::of(&Arc::from(plugin))
    }

    #[test]
    fn an_old_secret_keeps_its_name_only_where_it_fits() {
        assert_eq!(secret_name("cal-1"), "cal-1");
        let long = "a".repeat(65);
        for unfit in ["me@example.com", "", "-a", "a b", "名字", &long] {
            let name = secret_name(unfit);
            assert_eq!((name.len(), &name[..4]), (20, "old-"), "{unfit}");
        }
        assert_eq!(secret_name("me@example.com"), secret_name("me@example.com"));
        assert_ne!(secret_name("me@example.com"), secret_name("you@example.com"));
    }

    #[test]
    fn a_clean_computer_has_nothing_old() {
        let fake = FakeLegacy::default();
        assert_eq!(now(fake.home(of("@a/b"), ())).path, None);
        let settings = now(fake.settings(of("@a/b"), Wanted::default()));
        assert!(settings.values.is_empty() && settings.complete);
        assert!(now(fake.adopt_secrets(of("@a/b"), ())).is_empty());
    }

    #[test]
    fn what_was_left_is_answered_and_secrets_move_once() {
        let fake = FakeLegacy::default();
        fake.set_home(r"C:\Users\me\.fuyu");
        fake.put("fuyu-locale", "en");
        fake.put("fuyu-settings", "{}");
        fake.put_secret("@a/b", "cal-1");
        assert_eq!(
            now(fake.home(of("@a/b"), ())).path.as_deref(),
            Some("C:/Users/me/.fuyu")
        );
        let wanted = Wanted {
            keys: vec!["fuyu-locale".into(), "fuyu-none".into()],
        };
        let settings = now(fake.settings(of("@a/b"), wanted));
        assert_eq!(settings.values.keys().collect::<Vec<_>>(), ["fuyu-locale"]);
        assert!(now(fake.adopt_secrets(of("@a/other"), ())).is_empty());
        assert_eq!(now(fake.adopt_secrets(of("@a/b"), ())), ["cal-1"]);
        assert!(now(fake.adopt_secrets(of("@a/b"), ())).is_empty());
    }

    #[test]
    fn a_setting_is_carried_once_and_never_over_a_choice() {
        let fake = FakeLegacy::default();
        fake.choose("mine");
        let values = BTreeMap::from([
            ("mine".to_owned(), Value::from(1)),
            ("old".to_owned(), Value::from(true)),
        ]);
        assert_eq!(now(fake.adopt_settings(of("@a/b"), values.clone())), ["old"]);
        assert!(now(fake.adopt_settings(of("@a/b"), values)).is_empty());
        assert_eq!(fake.carried().keys().collect::<Vec<_>>(), ["old"]);
    }
}
