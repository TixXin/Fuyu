use std::{collections::BTreeMap, sync::Mutex};

use fuyu_api::{BoxFuture, Caller, Failure, service};
pub use fuyu_api::DeliveryState;
use serde::{Deserialize, Serialize};

pub const SERVICE: &str = "notifications/v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    pub action: String,
    pub label: String,
}

/// A notification of this plugin.
///
/// A locked screen, or one whose state the host cannot read, does not stop it. The host leaves the
/// buttons out, and where the user's lock screen settings hide words it shows the plugin's name and
/// a line of its own instead of `title` and `body`. Once the screen is known to be open the same
/// notification gets its words and buttons back, without a sound or a popup. Macs always hide.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Show {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub actions: Vec<Action>,
    #[serde(default)]
    pub replace: bool,
}

impl Show {
    pub fn check(&self) -> Result<(), Failure> {
        let invalid = self.actions.iter().any(|a| a.action.trim().is_empty() || a.label.trim().is_empty());
        if self.id.trim().is_empty() || self.title.trim().is_empty() || self.actions.len() > 2
            || invalid || self.actions.windows(2).any(|pair| pair[0].action == pair[1].action)
        {
            return Err(Failure::new(Failure::BAD_PARAMS, "invalid notification or actions"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delivery {
    pub id: String,
    pub revision: u64,
    pub state: DeliveryState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Acted {
    pub id: String,
    /// 点正文时为空。
    pub action: Option<String>,
    /// 等于这次 show 回的 revision。
    pub seq: u64,
}

service! {
    pub trait Notifications as NotificationsV1 = "notifications/v1" {
        /// `Shown` also for a notification that went out covered on a locked screen.
        async fn show(Show) -> Delivery;
        async fn close(String) -> ();
        /// While the screen is locked only a press on the notification itself arrives, not one on a button.
        event acted -> Acted;
    }
}

#[derive(Default)]
struct Pending {
    next: u64,
    active: BTreeMap<String, (u64, Show)>,
    state: Option<DeliveryState>,
    locked: bool,
}

#[derive(Default)]
pub struct FakeNotifications(Mutex<Pending>);

impl FakeNotifications {
    pub fn respond(&self, state: DeliveryState) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).state = Some(state);
    }

    /// 假装锁屏或解锁。锁着时照常送达，按钮点不动，点正文照常。
    pub fn set_locked(&self, locked: bool) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).locked = locked;
    }

    /// 点一次。过期、重复或不存在的按钮不会产生事件。
    pub fn press(&self, id: &str, seq: u64, action: Option<&str>) -> Option<Acted> {
        let mut data = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if data.locked && action.is_some() {
            return None;
        }
        let (revision, show) = data.active.get(id)?;
        if *revision != seq || action.is_some_and(|key| !show.actions.iter().any(|a| a.action == key)) {
            return None;
        }
        data.active.remove(id);
        Some(Acted { id: id.to_owned(), action: action.map(str::to_owned), seq })
    }
}

impl Notifications for FakeNotifications {
    fn show(&self, _: Caller, show: Show) -> BoxFuture<'_, Result<Delivery, Failure>> {
        Box::pin(async move {
            show.check()?;
            let mut data = self.0.lock().unwrap_or_else(|e| e.into_inner());
            let id = show.id.clone();
            if !show.replace && data.active.contains_key(&id) {
                return Err(Failure::new("conflict", "notification already exists"));
            }
            data.next += 1;
            let revision = data.next;
            let state = data.state.unwrap_or(DeliveryState::Shown);
            if state != DeliveryState::Unavailable {
                data.active.insert(id.clone(), (revision, show));
            } else {
                data.active.remove(&id);
            }
            Ok(Delivery { id, revision, state })
        })
    }

    fn close(&self, _: Caller, id: String) -> BoxFuture<'_, Result<(), Failure>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).active.remove(&id);
        Box::pin(std::future::ready(Ok(())))
    }
}
