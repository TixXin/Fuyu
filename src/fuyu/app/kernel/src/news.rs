use std::{
    collections::BTreeMap,
    fmt,
    sync::{Arc, Weak, atomic::Ordering},
};

use fuyu_api::{Edit, Point, Surface};
use serde_json::Value;
use tokio::sync::{OwnedMutexGuard, OwnedRwLockReadGuard};
use tokio::time::Instant;

use crate::{Kernel, Package, Plugin, Status, cause::recent};

#[derive(Clone, Copy, Debug)]
pub struct UserAction(Instant);

impl UserAction {
    pub(crate) fn from_time(at: Option<Instant>) -> Option<Self> {
        at.map(Self).filter(Self::is_recent)
    }

    pub fn is_recent(&self) -> bool {
        recent(Some(self.0))
    }
}

#[must_use]
pub struct OpenGuard {
    _gate: OwnedMutexGuard<()>,
    _changing: OwnedRwLockReadGuard<()>,
}

fn guard_point(
    kernel: &Kernel,
    owner: &Weak<Package>,
    plugin: &str,
    kind: Point,
    id: &str,
) -> Option<OpenGuard> {
    let shared = &kernel.0;
    let changing = Arc::clone(&shared.changes).try_read_owned().ok()?;
    let book = shared.book.try_lock().ok()?;
    let unit = book.units.get(plugin)?;
    let gate = Arc::clone(&unit.gate.serial).try_lock_owned().ok()?;
    let entry = book.roster.plugins.get(plugin)?;
    let package = book.packages.get(plugin)?;
    let manifest = &package.manifest;
    let usable = match *unit.status.try_lock().ok()? {
        Status::Running | Status::Idle => true,
        Status::Starting => matches!(kind, Point::Window | Point::IslandPage),
        _ => false,
    };
    if shared.closing.load(Ordering::SeqCst)
        || !owner.ptr_eq(&Arc::downgrade(package))
        || !book.roster.on(plugin)
        || entry.updating.is_some()
        || unit.tx.is_closed()
        || !usable
        || package.id.as_ref() != plugin
        || manifest.id != plugin
        || manifest.version != entry.version
        || manifest.runtime != entry.runtime
        || package.folder != shared.packages().join(&entry.folder)
        || !manifest.points.iter().any(|point| point.kind == kind && point.id == id)
    {
        return None;
    }
    Some(OpenGuard { _gate: gate, _changing: changing })
}

#[derive(Clone)]
pub struct OpenTarget {
    id: String,
    origin: Option<(Weak<Package>, Point)>,
    action: Option<UserAction>,
}

impl OpenTarget {
    pub(crate) fn received(package: &Arc<Package>, kind: Point, id: String) -> Self {
        Self { id, origin: Some((Arc::downgrade(package), kind)), action: None }
    }

    pub fn action_expired(&self) -> bool {
        self.action.is_some_and(|action| !action.is_recent())
    }

    pub fn as_str(&self) -> &str {
        &self.id
    }

    pub fn is_bound(&self) -> bool {
        self.origin.is_some()
    }

    pub fn try_enter(&self, kernel: &Kernel, plugin: &str, kind: Point) -> Option<OpenGuard> {
        let (owner, expected) = self.origin.as_ref()?;
        if *expected != kind {
            return None;
        }
        guard_point(kernel, owner, plugin, kind, &self.id)
    }

    pub fn belongs_to(&self, plugin: &Plugin) -> bool {
        let Some((owner, _)) = &self.origin else { return false };
        owner.upgrade().is_some_and(|package| {
            package.id == plugin.id
                && plugin.manifest.as_ref().is_some_and(|now| Arc::ptr_eq(now, &package.manifest))
        })
    }
}

impl From<String> for OpenTarget {
    fn from(id: String) -> Self {
        Self { id, origin: None, action: None }
    }
}

impl From<&str> for OpenTarget {
    fn from(id: &str) -> Self {
        id.to_owned().into()
    }
}

impl fmt::Display for OpenTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.id, f)
    }
}

impl fmt::Debug for OpenTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.id, f)
    }
}

impl PartialEq for OpenTarget {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl PartialEq<str> for OpenTarget {
    fn eq(&self, other: &str) -> bool {
        self.id == other
    }
}

impl PartialEq<&str> for OpenTarget {
    fn eq(&self, other: &&str) -> bool {
        self.id == *other
    }
}

#[derive(Clone)]
pub struct WidgetOwner(Weak<Package>);

impl WidgetOwner {
    pub fn try_with_current<T>(
        &self,
        kernel: &Kernel,
        plugin: &str,
        widget: &str,
        apply: impl FnOnce() -> T,
    ) -> Option<T> {
        let _guard = guard_point(kernel, &self.0, plugin, Point::Widget, widget)?;
        Some(apply())
    }
}

pub struct WidgetPatch {
    pub owner: WidgetOwner,
    pub values: BTreeMap<String, Value>,
}

impl WidgetPatch {
    pub(crate) fn new(package: &Arc<Package>, values: BTreeMap<String, Value>) -> Self {
        Self { owner: WidgetOwner(Arc::downgrade(package)), values }
    }
}

impl fmt::Debug for WidgetPatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WidgetPatch").finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowAt {
    Pointer,
    Center,
}

#[derive(Debug)]
pub enum News {
    Plugins,
    Commands,
    Open {
        plugin: Arc<str>,
        page: OpenTarget,
        by_user: bool,
    },
    Fold,
    FoldRequested {
        plugin: Option<Arc<str>>,
        by_user: bool,
    },
    FoldByUser {
        plugin: Option<Arc<str>>,
        action: UserAction,
    },
    Settings {
        plugin: Arc<str>,
    },
    OpenWindow {
        plugin: Arc<str>,
        window: OpenTarget,
        at: Option<WindowAt>,
    },
    CloseWindow {
        plugin: Arc<str>,
        window: String,
    },
    Hold {
        plugin: Arc<str>,
        page: String,
        held: bool,
    },
    Stay {
        plugin: Arc<str>,
        on: bool,
    },
    Status {
        plugin: Arc<str>,
        status: Status,
    },
    Changed {
        plugin: Arc<str>,
        surface: Surface,
        list: Option<String>,
    },
    Placed {
        plugin: Arc<str>,
        surface: Surface,
    },
    Edit {
        plugin: Arc<str>,
        surface: Surface,
        key: String,
        edit: Edit,
    },
    Live { plugin: Arc<str>, name: String, seq: u64, value: fuyu_api::LiveValue },
    WidgetUpdate { plugin: Arc<str>, instance: String, expected_revision: u64, patch: WidgetPatch },
    Log {
        plugin: Arc<str>,
        line: String,
    },
    Trouble {
        plugin: Option<Arc<str>>,
        detail: String,
    },
}

impl News {
    pub(crate) fn open_page(plugin: Arc<str>, mut page: OpenTarget, by_user: Option<Instant>) -> Self {
        page.action = UserAction::from_time(by_user);
        Self::Open { plugin, by_user: page.action.is_some(), page }
    }

    pub(crate) fn command_window(plugin: Arc<str>, mut window: OpenTarget, action: UserAction) -> Self {
        window.action = Some(action);
        Self::OpenWindow { plugin, window, at: None }
    }
}

pub type Tells = Arc<dyn Fn(News) + Send + Sync>;
