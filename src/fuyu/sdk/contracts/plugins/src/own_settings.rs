//! `own-settings/v1`: a plugin changes its own ordinary settings, provided by the main program.

use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, Json, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "own-settings/v1";

/// 一次改动。`set` 和 `clear` 里的每个键都要在 `seen` 里带上改之前读到的值，
/// 主程序发现它已经变了就整批不写，回 [`Failure::CONFLICT`]。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Patch {
    /// 要写的键和新值。
    pub set: BTreeMap<String, fuyu_api::Json>,
    /// 要恢复默认值的键。
    pub clear: Vec<String>,
    /// 改之前读到的值。
    pub seen: BTreeMap<String, fuyu_api::Json>,
}

impl Patch {
    pub fn new() -> Self {
        Self::default()
    }

    /// 写一项。`current` 传现在读到的全部设置（`cx.settings()`）。
    pub fn put(mut self, current: &BTreeMap<String, Json>, key: &str, value: impl Into<Json>) -> Self {
        self.saw(current, key);
        self.set.insert(key.to_owned(), value.into());
        self
    }

    /// 把一项恢复成默认值。`current` 同 [`Patch::put`]。
    pub fn reset(mut self, current: &BTreeMap<String, Json>, key: &str) -> Self {
        self.saw(current, key);
        self.clear.push(key.to_owned());
        self
    }

    fn saw(&mut self, current: &BTreeMap<String, Json>, key: &str) {
        if let Some(now) = current.get(key) {
            self.seen.insert(key.to_owned(), now.clone());
        }
    }
}

service! {
    /// The settings of the plugin that calls.
    pub trait OwnSettings as OwnSettingsV1 = "own-settings/v1" {
        /// 整批写进调用者自己的设置，校验和设置窗口一样。密码项和没声明的键回 `bad-params`，
        /// 别人刚改过回 `conflict`。成功后照常收到一次设置变化。
        async fn patch(Patch) -> ();
    }
}

#[derive(Default)]
struct Held {
    current: BTreeMap<String, Json>,
    patches: Vec<Patch>,
}

/// 测试用：记下收到的改动。`current` 里有的键按 `seen` 查冲突；它不认清单，清掉就是删掉。
#[derive(Default)]
pub struct FakeOwnSettings(Mutex<Held>);

impl FakeOwnSettings {
    /// 换掉假主程序手里的值，用来模拟用户刚改过。
    pub fn set_current(&self, values: BTreeMap<String, Json>) {
        self.lock().current = values;
    }

    /// 现在的值。
    pub fn current(&self) -> BTreeMap<String, Json> {
        self.lock().current.clone()
    }

    /// 写成功过的改动，按顺序。
    pub fn patches(&self) -> Vec<Patch> {
        self.lock().patches.clone()
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self, patch: Patch) -> Result<(), Failure> {
        let mut held = self.lock();
        let stale = patch.set.keys().chain(&patch.clear)
            .any(|key| held.current.get(key).is_some_and(|now| patch.seen.get(key) != Some(now)));
        if stale {
            return Err(Failure::new(Failure::CONFLICT, "the setting has changed"));
        }
        held.current.extend(patch.set.clone());
        for key in &patch.clear {
            held.current.remove(key);
        }
        held.patches.push(patch);
        Ok(())
    }
}

impl OwnSettings for FakeOwnSettings {
    fn patch(&self, _: Caller, patch: Patch) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(std::future::ready(self.write(patch)))
    }
}
