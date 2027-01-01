use std::{
    collections::BTreeMap,
    fmt,
    sync::{Arc, Mutex, Weak, atomic::Ordering},
};

use fuyu_api::{Edit, Point, Surface};
use serde_json::Value;
use tokio::sync::{OwnedMutexGuard, OwnedRwLockReadGuard};
use tokio::time::Instant;

use crate::{Kernel, Package, Plugin, Status, cause::recent, copy::Run, lock, shared::Shared};

mod live;
pub use live::LiveOrigin;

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

#[derive(Clone)]
struct GestureOrigin {
    since: u64,
    channel: tokio::sync::mpsc::WeakUnboundedSender<crate::unit::Msg>,
}

fn guard_point(
    kernel: &Kernel,
    owner: &Weak<Package>,
    plugin: &str,
    kind: Point,
    id: &str,
    gesture: Option<&GestureOrigin>,
) -> Option<OpenGuard> {
    let shared = &kernel.0;
    let changing = Arc::clone(&shared.changes).try_read_owned().ok()?;
    let book = shared.book.try_lock().ok()?;
    let unit = book.units.get(plugin)?;
    let gate = Arc::clone(&unit.gate.serial).try_lock_owned().ok()?;
    let entry = book.roster.plugins.get(plugin)?;
    let package = book.packages.get(plugin)?;
    let manifest = &package.manifest;
    if let Some(gesture) = gesture
        && (entry.since != gesture.since || !unit.tx.same_channel(&gesture.channel.upgrade()?)
            || package.code.is_none())
    {
        return None;
    }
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
    gesture: Option<GestureOrigin>,
}

impl OpenTarget {
    pub(crate) fn received(package: &Arc<Package>, kind: Point, id: String) -> Self {
        Self { id, origin: Some((Arc::downgrade(package), kind)), action: None, gesture: None }
    }

    pub(crate) fn gesture(
        owner: Weak<Package>, kind: Point, id: String, pressed: Instant, since: u64,
        channel: tokio::sync::mpsc::WeakUnboundedSender<crate::unit::Msg>,
    ) -> Self {
        Self {
            id, origin: Some((owner, kind)), action: Some(UserAction(pressed)),
            gesture: Some(GestureOrigin { since, channel }),
        }
    }

    pub fn is_gesture_window(&self) -> bool {
        self.gesture.is_some() && matches!(self.origin, Some((_, Point::Window)))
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
        if *expected != kind || (self.gesture.is_some() && !self.action.is_some_and(|action| action.is_recent())) {
            return None;
        }
        guard_point(kernel, owner, plugin, kind, &self.id, self.gesture.as_ref())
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
        Self { id, origin: None, action: None, gesture: None }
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

#[derive(Debug)]
pub struct EditOrigin(Weak<Run>);

impl EditOrigin {
    pub(crate) fn capture(
        shared: &Shared, package: &Arc<Package>, unit: &Arc<Mutex<Status>>, number: u64,
    ) -> Option<Self> {
        let launched = lock(&shared.launched);
        let run = launched.get(&package.id)?;
        run.matches(unit, number, package).then(|| Self(Arc::downgrade(run)))
    }

    pub fn is_current(&self, kernel: &Kernel, plugin: &str) -> bool {
        let shared = &kernel.0;
        let book = lock(&shared.book);
        let Some(unit) = book.units.get(plugin) else { return false };
        let Some(entry) = book.roster.plugins.get(plugin) else { return false };
        let Some(package) = book.packages.get(plugin) else { return false };
        let status = lock(&unit.status);
        let launched = lock(&shared.launched);
        let Some(run) = launched.get(plugin) else { return false };
        self.0.ptr_eq(&Arc::downgrade(run))
            && run.unit.ptr_eq(&Arc::downgrade(&unit.status))
            && Arc::ptr_eq(package, &run.package)
            && package.id.as_ref() == plugin
            && package.manifest.id == plugin
            && package.manifest.version == entry.version
            && package.manifest.runtime == entry.runtime
            && package.folder == shared.packages().join(&entry.folder)
            && book.roster.on(plugin)
            && entry.updating.is_none()
            && matches!(*status, Status::Running | Status::Starting | Status::Updating)
            && !unit.tx.is_closed()
            && !run.stopping.load(Ordering::SeqCst)
            && !shared.closing.load(Ordering::SeqCst)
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
        let _guard = guard_point(kernel, &self.0, plugin, Point::Widget, widget, None)?;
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
        origin: EditOrigin,
        surface: Surface,
        key: String,
        edit: Edit,
    },
    Live { plugin: Arc<str>, origin: LiveOrigin, name: String, seq: u64, value: fuyu_api::LiveValue },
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

#[cfg(test)]
mod tests {
    use fuyu_api::Outbound;

    use super::*;
    use crate::{Patience, Why, fake::{self, World}};

    const ID: &str = "@demo/edits";
    const WINDOW: &str = r#"points = [{kind="plugin-window/v1", id="main", title={zh="窗口", en="Window"}}]"#;

    fn editor(text: &'static str) -> fake::Act {
        fake::plain(&[], move |message, out| {
            if matches!(message, fuyu_api::Inbound::Start(_)) {
                let surface = Surface::new(Point::Window, "main");
                out.said.push(Outbound::Edit {
                    surface: surface.clone(), key: "query".into(), edit: Edit::Set(text.into()),
                });
                out.said.push(Outbound::Changed { surface, list: Some(text.into()) });
            }
            Ok(())
        })
    }

    async fn first_edit(world: &World, text: &str) -> EditOrigin {
        world.up(ID).await;
        let mut edits = Vec::new();
        let mut changes = Vec::new();
        for news in lock(&world.news).drain(..) {
            match news {
                News::Edit { plugin, origin, surface, key, edit } => {
                    assert_eq!(plugin.as_ref(), ID);
                    assert_eq!(surface, Surface::new(Point::Window, "main"));
                    assert_eq!(key, "query");
                    assert_eq!(edit, Edit::Set(text.into()));
                    edits.push(origin);
                }
                News::Changed { list: Some(list), .. } => changes.push(list),
                _ => {}
            }
        }
        assert_eq!(changes, [text]);
        assert_eq!(edits.len(), 1);
        let origin = edits.pop().unwrap();
        assert!(origin.is_current(&world.kernel, ID));
        assert!(!origin.is_current(&world.kernel, "@demo/other"));
        origin
    }

    #[tokio::test]
    async fn startup_edits_expire_even_if_a_reader_keeps_the_run_and_the_original_folder_returns() {
        let world = World::new();
        let kernel = &world.kernel;
        world.fakes.script("a", || editor("a"));
        world.fakes.script("b", || editor("b"));
        world.install(ID, "a", WINDOW).await;
        let a = first_edit(&world, "a").await;
        let reader = lock(&kernel.0.launched)[ID].clone();
        world.install(ID, "b", WINDOW).await;
        let b = first_edit(&world, "b").await;
        assert!(!a.is_current(kernel, ID));
        let snapshot = kernel.snapshots(ID).remove(0);
        kernel.go_back_to(ID, &snapshot.name).await.unwrap();
        let restored = first_edit(&world, "a").await;
        assert_eq!(kernel.plugins()[0].folder, reader.package.folder);
        assert!(!a.is_current(kernel, ID));
        assert!(!b.is_current(kernel, ID));
        kernel.close().await;
        assert!(!restored.is_current(kernel, ID));
    }

    #[tokio::test]
    async fn rejected_startup_discards_its_edits_and_does_not_revive_the_prior_run() {
        let world = World::new();
        let kernel = &world.kernel;
        world.fakes.script("good", || editor("good"));
        world.fakes.script("bad", || editor("bad"));
        world.install(ID, "good", WINDOW).await;
        let prior = first_edit(&world, "good").await;
        let folder = world.package(ID, "1.0.0", "bad", &format!("{WINDOW}\nprovides = [\"echo/v1\"]"));
        assert!(kernel.install(folder, false, Patience::User).await.is_err());
        let restored = first_edit(&world, "good").await;
        assert!(!prior.is_current(kernel, ID));
        kernel.turn_off(ID, Why::User).await.unwrap();
        assert!(!restored.is_current(kernel, ID));
        kernel.turn_on(ID).await.unwrap();
        let restarted = first_edit(&world, "good").await;
        assert!(!restored.is_current(kernel, ID));
        kernel.uninstall(ID, false).await.unwrap();
        world.install(ID, "good", WINDOW).await;
        let _fresh = first_edit(&world, "good").await;
        assert!(!restarted.is_current(kernel, ID));
        kernel.close().await;
    }
}
