use app_kernel::Status;
use app_render::{ListGeneration, Page};
use gpui::{Entity, Window};

use super::*;
use crate::plugins::bridge::page_act::Installed;

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Versions {
    page: u64,
    lists: HashMap<String, u64>,
    tree: Option<Tree>,
    input: Option<Arc<Installed>>,
    desktop: Option<Attached>,
    drive: Option<(EntityId, Arc<app_kernel::DriveSource>)>,
}

struct Attached {
    desktop: EntityId,
    source: EntityId,
    instance: Option<Weak<()>>,
}

struct Tree {
    bind_drive: bool,
    source: EntityId,
    owner: Arc<PluginState>,
    banner_revision: Option<u64>,
    pending: HashMap<String, HashMap<u32, Pending>>,
}

struct Pending {
    load: Arc<Load>,
    _stop: oneshot::Sender<()>,
}

pub(in crate::plugins) struct Load {
    at: At,
    range: Range,
    owner: Arc<PluginState>,
    banner_revision: Option<u64>,
    generation: ListGeneration,
}

impl Versions {
    pub(super) fn version(&self, list: &str) -> u64 {
        self.lists.get(list).copied().unwrap_or(self.page)
    }

    pub(super) fn change(&mut self, list: Option<&str>, next: u64) {
        if let Some(list) = list {
            self.lists.insert(list.to_owned(), next);
            if let Some(tree) = &mut self.tree {
                tree.pending.remove(list);
            }
        } else {
            self.page = next;
            self.lists.clear();
            self.tree = None;
        }
    }
}

impl Refresh {
    pub(in crate::plugins) fn installed_banner_rows(&mut self, kernel: &Kernel, at: &At, source: EntityId, revision: u64) {
        let Some(candidate) = installed(kernel, at) else { return };
        if !kernel.banner_rows_match(&at.plugin, &at.surface, revision, &candidate) {
            return;
        }
        self.installed_rows(at, source, Some(Arc::new(candidate)));
        if let Some(tree) = self.versions.get_mut(at).and_then(|versions| versions.tree.as_mut()) {
            tree.banner_revision = Some(revision);
        }
    }

    pub(in crate::plugins) fn installed_rows(&mut self, at: &At, source: EntityId, owner: Option<Arc<PluginState>>) {
        self.installed_tree(at, source, owner, None, None, || None);
    }

    pub(in crate::plugins) fn page_input(&self, at: &At) -> Option<&Arc<Installed>> {
        self.versions.get(at)?.input.as_ref()
    }

    pub(in crate::plugins) fn installed_tree(
        &mut self, at: &At, source: EntityId, owner: Option<Arc<PluginState>>, input: Option<Arc<Installed>>, desktop: Option<EntityId>,
        instance: impl FnOnce() -> Option<Weak<()>>,
    ) {
        let page = self.tick();
        match &owner {
            Some(owner) if at.surface.point != Point::Banner => {
                self.shown.insert(at.clone(), installed::Shown { source, owner: owner.clone(), kernel: None, failed: false });
            }
            _ => { self.shown.remove(at); }
        }
        let desktop = desktop.filter(|_| owner.is_some()).map(|desktop| {
            let prior = self.versions.get(at).and_then(|versions| versions.desktop.as_ref())
                .filter(|old| old.desktop == desktop)
                .and_then(|old| old.instance.as_ref())
                .filter(|bound| bound.strong_count() != 0);
            Attached { desktop, source, instance: prior.cloned().or_else(instance) }
        });
        let drive = self.versions.get_mut(at).and_then(|old| old.drive.take()).filter(|(id, _)| *id == source && owner.is_some());
        let tree = owner.map(|owner| Tree { source, owner, bind_drive: true, banner_revision: None, pending: HashMap::new() });
        self.versions.insert(at.clone(), Versions { page, tree, input, desktop, drive, lists: HashMap::new() });
    }

    pub(in crate::plugins) fn drive_source(
        &mut self, kernel: &Kernel, at: &At, source: EntityId,
    ) -> Option<Weak<app_kernel::DriveSource>> {
        let versions = self.versions.get_mut(at)?;
        if let Some(tree) = versions.tree.as_mut().filter(|tree| tree.source == source)
            && std::mem::take(&mut tree.bind_drive)
        {
            let instance = versions.desktop.as_ref().and_then(|desktop| desktop.instance.clone());
            let next = kernel.bind_drive(&at.plugin, &tree.owner, at.surface.clone(), instance);
            if !versions.drive.as_ref().zip(next.as_ref()).is_some_and(|((_, old), new)| old.same_target(new)) {
                versions.drive = next.map(|drive| (source, drive));
            }
        }
        let (id, drive) = versions.drive.as_ref()?;
        (*id == source).then(|| Arc::downgrade(drive))
    }

    pub(in crate::plugins) fn shown_owner(&self, at: &At, source: EntityId) -> Option<&PluginState> {
        self.shown.get(at).filter(|shown| shown.source == source && !shown.failed).map(|shown| &*shown.owner)
    }

    pub(in crate::plugins) fn has_installed_tree(&self, at: &At) -> bool {
        self.versions.get(at).is_some_and(|versions| versions.desktop.is_some() || versions.tree.is_some())
    }

    pub(in crate::plugins) fn desktop_owner(
        &self, at: &At, desktop: EntityId, source: EntityId, instance: &Weak<()>, pressed_here: bool,
    ) -> Option<&PluginState> {
        let versions = self.versions.get(at)?;
        let attached = versions.desktop.as_ref()?;
        if attached.desktop != desktop || attached.source != source
            || attached.instance.as_ref().is_some_and(|old| !old.ptr_eq(instance))
        {
            return None;
        }
        match &versions.tree {
            Some(tree) => (tree.source == source).then_some(&tree.owner),
            None if pressed_here => self.flights.get(at)?.latest_owner(),
            None => None,
        }
    }

    pub(in crate::plugins) fn row_version(&self, at: &At, source: EntityId, list: &str) -> Option<u64> {
        let versions = self.versions.get(at)?;
        (versions.tree.as_ref()?.source == source).then(|| versions.version(list))
    }

    fn start_rows(
        &mut self, kernel: &Kernel, at: At, range: Range, page: &Page,
    ) -> Option<impl Future<Output = Option<Msg>> + use<>> {
        if range.from >= range.to || self.row_version(&at, range.source, &range.list)? != range.version {
            return None;
        }
        let generation = generation(page, &range)?;
        let tree = self.versions.get_mut(&at)?.tree.as_mut()?;
        let load = Arc::new(Load {
            at, range, owner: tree.owner.clone(), banner_revision: tree.banner_revision, generation,
        });
        if !load.current(kernel) { return None; }
        let (stop, mut stopped) = oneshot::channel();
        let range = &load.range;
        let requests = tree.pending.entry(range.list.clone()).or_default();
        requests.insert(range.from, Pending { load: load.clone(), _stop: stop });
        let read = kernel.rows_for(
            &load.at.plugin, &load.owner, load.at.surface.clone(), range.list.clone(), range.from, range.to,
        );
        let original = load.banner_revision.map(|_| kernel.downgrade());
        Some(async move {
            let rows = while_running(&mut stopped, async {
                if let Some(original) = original && original.upgrade().is_none_or(|kernel| !load.same_banner(&kernel)) {
                    return None;
                }
                let bytes = read.await.ok()?;
                decode::<Rows>(&bytes).ok()
            }).await?;
            Some(Msg::Rows { load, rows })
        })
    }

    fn finish_rows(&mut self, load: &Arc<Load>) -> Option<u64> {
        let range = &load.range;
        let version = self.row_version(&load.at, range.source, &range.list)?;
        let tree = self.versions.get_mut(&load.at)?.tree.as_mut()?;
        let requests = tree.pending.get_mut(&range.list)?;
        if range.version != version || !Arc::ptr_eq(&requests.get(&range.from)?.load, load) {
            return None;
        }
        requests.remove(&range.from);
        Some(version)
    }
}

impl Load {
    fn same_banner(&self, kernel: &Kernel) -> bool {
        match self.banner_revision {
            Some(revision) => kernel.banner_rows_match(&self.at.plugin, &self.at.surface, revision, &self.owner),
            None => self.at.surface.point != Point::Banner,
        }
    }

    fn current(&self, kernel: &Kernel) -> bool {
        matching_install(kernel, &self.at, &self.owner).is_some_and(|state| {
            !state.update_pending && matches!(state.status, Some(Status::Running | Status::Starting | Status::Idle))
        }) && self.same_banner(kernel)
    }
}

fn generation(page: &Page, range: &Range) -> Option<ListGeneration> {
    page.list_ends()?.into_iter()
        .find(|end| end.id == range.list && range.to as usize <= end.total)
        .map(|end| end.generation)
}

impl Bridge {
    pub(in crate::plugins) fn request_rows(&self, kernel: &Kernel, at: At, view: &Entity<Page>, range: Range, cx: &mut App) {
        if self.recovery.closed() || !self.active(&at) { return; }
        let Some(job) = self.refresh.borrow_mut().start_rows(kernel, at, range, view.read(cx)) else { return };
        let inbox = self.inbox.clone();
        cx.background_executor().spawn(async move {
            if let Some(reply) = job.await {
                drop(inbox.unbounded_send(reply));
            }
        }).detach();
    }

    pub(in crate::plugins) fn receive_rows(&self, load: Arc<Load>, rows: Option<Rows>, window: &mut Window, cx: &mut App) {
        let Some(version) = self.refresh.borrow_mut().finish_rows(&load) else { return };
        let (at, range) = (&load.at, &load.range);
        let Some((view, own)) = self.face(at) else { return };
        if self.recovery.closed() || !self.active(at) || self.failed.borrow().contains(at) || view.entity_id() != range.source {
            return;
        }
        self.in_face(at, own, window, cx, |window, cx| {
            if generation(view.read(cx), range) != Some(load.generation) || !self.kernel().is_some_and(|kernel| load.current(&kernel)) {
                return;
            }
            let applied = rows.filter(|rows| range.accepts(view.entity_id(), version, rows)).is_some_and(|rows| {
                view.update(cx, |page, cx| page.put_rows(&range.list, rows.from, rows.rows, window, cx))
            });
            if applied {
                self.bind(at, &view, cx);
            } else {
                view.update(cx, |page, cx| page.rows_failed(&range.list, range.from, cx));
            }
        });
    }
}
