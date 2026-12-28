use std::{collections::{HashMap, HashSet}, rc::Rc, sync::Arc};

use app_kernel::{Kernel, News, Placed, PluginRecord, PluginState, PluginStates, Status, TrailStamp};
use app_shell_ui::{Island, TrailEntry, TrailId, TrailTarget};
use fuyu_api::Point;
use fuyu_view::{Action, Line, Trail};
use gpui::{Context, SharedString};
use serde_json::value::RawValue;

use super::{At, Bridge, convert, decode, first_page, refresh::{Refresh, TrailOwner}, said};

#[derive(Default)]
pub(in crate::plugins) struct Presses {
    trails: HashMap<SharedString, BoundTrail>,
    trail_plugins: HashSet<Arc<str>>,
    pub(super) refresh: Refresh,
    pub(super) retired: Vec<At>,
    lines: HashMap<SharedString, Target>,
    conflicts: HashSet<Point>,
    pub(in crate::plugins) seen: Option<SharedString>,
}

pub(in crate::plugins) enum LinePress {
    Dispatch(At, Action),
    BlockPage(SharedString),
    Ignore,
}

struct BoundTrail {
    id: TrailId,
    entry: TrailEntry,
    owner: TrailOwner,
    content: Arc<RawValue>,
    target: Target,
    preview: bool,
    pending: Option<Placed>,
}

pub(super) fn trail_owner<'a>(states: &'a PluginStates, plugin: &str) -> Option<&'a PluginState> {
    let PluginRecord::Installed(owner) = states.get(plugin)? else { return None };
    (owner.saved_on() && !owner.paused && !owner.runtime_blocked && !owner.update_pending
        && matches!(owner.status, Some(Status::Running | Status::Idle))).then_some(owner)
}

impl BoundTrail {
    fn continues(&self, owner: &TrailOwner, next: &Target) -> bool {
        !self.preview && self.owner.package.same_package(&owner.package) == Some(true)
            && self.owner.stamp.same_presence(&owner.stamp)
            && (next.failed || self.owner.stamp.same_action(&owner.stamp))
            && self.target.at == next.at
            && self.target.action == next.action
            && self.target.page == next.page
            && self.target.failed == next.failed
            && (!next.failed || self.target.revision == next.revision)
    }

    fn observe(&mut self, one: &Placed, stamp: &TrailStamp) -> bool {
        if !self.target.owns(one)
            || !self.owner.stamp.same_presence(stamp)
            || (!self.preview && !self.target.failed && !self.owner.stamp.same_action(stamp))
            || (self.target.failed && one.revision != self.target.revision)
            || one.revision < self.target.revision
            || (one.revision == self.target.revision && !Arc::ptr_eq(&self.content, &one.content))
        {
            return false;
        }
        if let Some(pending) = &self.pending {
            if one.revision < pending.revision {
                return false;
            }
            if pending.revision == one.revision {
                return Arc::ptr_eq(&pending.content, &one.content);
            }
        }
        self.pending = (one.revision != self.target.revision).then(|| one.clone());
        true
    }
}

pub(super) struct Target {
    at: At,
    revision: u64,
    action: Action,
    page: Option<SharedString>,
    failed: bool,
    revoked: bool,
}

pub(super) fn key(placed: &Placed) -> SharedString {
    convert::key(&placed.plugin, &placed.surface.id)
}

impl Target {
    fn owns(&self, placed: &Placed) -> bool {
        self.at.plugin == placed.plugin && self.at.surface == placed.surface
    }

    fn same_action(&self, placed: &Placed) -> bool {
        if self.revision == placed.revision {
            return true;
        }
        if self.failed {
            return false;
        }
        let bytes = placed.content.get().as_bytes();
        match self.at.surface.point {
            Point::Collapsed => decode::<Trail>(bytes).is_ok_and(|trail| trail.on == self.action),
            Point::Line => decode::<Line>(bytes).is_ok_and(|line| line.on == self.action && !said(&line).is_empty()),
            _ => false,
        }
    }

    fn current(&mut self, kernel: &Kernel, display: &SharedString) -> Option<Placed> {
        if self.revoked {
            return None;
        }
        let placed = kernel.placed(self.at.surface.point);
        let mut matching = placed.into_iter().filter(|one| key(one) == *display);
        if let Some(one) = matching.next() && self.owns(&one) && matching.next().is_none() {
            return Some(one);
        }
        self.revoked = true;
        None
    }

    fn rejected(&self) -> LinePress {
        self.page.clone().map_or(LinePress::Ignore, LinePress::BlockPage)
    }
}

fn grouped<T>(items: impl ExactSizeIterator<Item = (SharedString, T)>) -> HashMap<SharedString, Option<T>> {
    let mut by_key = HashMap::with_capacity(items.len());
    for (key, one) in items {
        by_key.entry(key).and_modify(|target| *target = None).or_insert(Some(one));
    }
    by_key
}

impl Presses {
    pub(super) fn observe(&mut self, point: Point, placed: &[Placed]) -> HashSet<SharedString> {
        let by_key = grouped(placed.iter().map(|one| (key(one), one)));
        if point == Point::Line {
            for (key, target) in &mut self.lines {
                if !by_key.get(key).copied().flatten().is_some_and(|one| target.owns(one)) {
                    target.revoked = true;
                }
            }
        }
        self.ambiguous(point, by_key)
    }

    fn ambiguous<T>(&mut self, point: Point, by_key: HashMap<SharedString, Option<T>>) -> HashSet<SharedString> {
        let ambiguous: HashSet<_> = by_key.into_iter().filter_map(|(key, one)| one.is_none().then_some(key)).collect();
        if ambiguous.is_empty() {
            self.conflicts.remove(&point);
        } else if self.conflicts.insert(point) {
            log::warn!("plugins: hiding ambiguous entries at {}", point.name());
        }
        ambiguous
    }

    pub(super) fn prepare(&mut self, point: Point, placed: &mut Vec<Placed>) {
        let ambiguous = self.observe(point, placed);
        if !ambiguous.is_empty() {
            placed.retain(|one| !ambiguous.contains(&key(one)));
        }
    }

    fn retain_trails(&mut self, mut keep: impl FnMut(&SharedString, &mut BoundTrail) -> bool) {
        self.trails.retain(|key, bound| {
            if keep(key, bound) {
                return true;
            }
            self.retired.push(bound.target.at.clone());
            false
        });
    }

    pub(super) fn reset_trails(&mut self) {
        self.retain_trails(|_, _| false);
        self.refresh.clear();
    }

    pub(super) fn observe_trails(&mut self, mut placed: Vec<(Placed, TrailStamp)>, states: &PluginStates) {
        self.trail_plugins.clear();
        self.trail_plugins.extend(placed.iter().map(|(one, _)| one.plugin.clone()));
        let by_key = grouped(placed.iter().map(|pair| (key(&pair.0), pair)));
        self.retain_trails(|key, bound| {
            let Some((one, stamp)) = by_key.get(key).copied().flatten() else { return false };
            stamp.is_unique() && bound.observe(one, stamp)
                && trail_owner(states, &one.plugin).is_some_and(|owner| bound.owner.package.same_package(owner) == Some(true))
        });
        let ambiguous = self.ambiguous(Point::Collapsed, by_key);
        if !ambiguous.is_empty() {
            placed.retain(|(one, _)| !ambiguous.contains(&key(one)));
        }
        self.refresh.observe(placed, states);
    }

    pub(super) fn request_trails(&mut self, at: Option<&At>) {
        let trails = &self.trails;
        self.refresh.request(|key| {
            trails.get(key).is_none_or(|bound| {
                bound.pending.is_some() || (bound.target.failed && at.is_none_or(|at| at == &bound.target.at))
            })
        });
    }

    pub(super) fn can_preview(&self, key: &SharedString) -> bool {
        self.trails.get(key).is_none_or(|bound| bound.preview)
    }

    pub(super) fn bind_trail(&mut self, mut entry: TrailEntry, owner: TrailOwner, content: Arc<RawValue>, mut target: Target) {
        let key = entry.key.clone();
        let pending = self.refresh.newer(&key, target.revision).cloned();
        let preview = pending.is_some();
        let id = if preview {
            entry.page = None;
            target.page = None;
            target.action = Action::default();
            TrailId::for_entry(false)
        } else {
            self.trails.remove(&key)
                .filter(|old| old.continues(&owner, &target))
                .map(|old| old.id)
                .unwrap_or_else(|| TrailId::for_entry(!target.action.is_empty() || target.page.is_some()))
        };
        self.trails.insert(key, BoundTrail { id, entry, owner, content, target, preview, pending });
    }

    pub(super) fn trail_entries(&self) -> Vec<(TrailEntry, TrailId)> {
        self.refresh.order.iter().enumerate().filter_map(|(rank, key)| {
            let bound = self.trails.get(key)?;
            let mut entry = bound.entry.clone();
            entry.rank = rank as u32;
            Some((entry, bound.id.clone()))
        }).collect()
    }

    pub(super) fn replace_lines(&mut self, targets: HashMap<SharedString, Target>) {
        self.lines = targets;
    }

    pub(in crate::plugins) fn visible_line(&mut self, kernel: &Kernel) -> Option<At> {
        let key = self.seen.as_ref()?;
        let target = self.lines.get_mut(key)?;
        target.current(kernel, key)?;
        Some(target.at.clone())
    }

    pub(in crate::plugins) fn expired_line(&mut self, kernel: &Kernel, key: &SharedString, revision: u64) -> Option<At> {
        let target = self.lines.get_mut(key)?;
        if target.revision != revision || target.current(kernel, key)?.revision != revision {
            return None;
        }
        Some(target.at.clone())
    }
}

impl Bridge {
    pub(super) fn bar_target(&self, placed: Placed, action: Action, page: Option<SharedString>) -> Target {
        let at = At { plugin: placed.plugin, surface: placed.surface };
        let failed = self.failed.borrow().contains(&at);
        Target { at, revision: placed.revision, action, page, failed, revoked: false }
    }

    pub(in crate::plugins) fn refresh_trails(&self, news: &News, cx: &mut Context<Island>) {
        let refresh = match news {
            News::Status { plugin, status } if !matches!(status, Status::Running | Status::Idle) => {
                let mut presses = self.presses.borrow_mut();
                presses.retain_trails(|_, bound| bound.target.at.plugin != *plugin);
                presses.refresh.stop(plugin);
                drop(presses);
                self.repaint_trails(Self::trails, cx);
                false
            }
            News::Status { plugin, .. } => self.presses.borrow().trail_plugins.contains(plugin),
            News::Plugins => true,
            _ => false,
        };
        if refresh {
            self.read_all(Point::Collapsed, Self::trails, cx);
        }
    }

    pub(in crate::plugins) fn checked_trail(&self, pressed: &TrailTarget) -> Option<(At, Action, Rc<PluginState>)> {
        let kernel = self.kernel()?;
        let plugin = pressed.plugin().as_ref();
        let accepts = kernel.accepts_ui_requests(plugin);
        let current = kernel.placed_trails();
        let states = kernel.plugin_states();
        let mut presses = self.presses.borrow_mut();
        if !presses.refresh.uses(&kernel) {
            presses.reset_trails();
            return None;
        }
        presses.observe_trails(current, &states);
        let bound = presses.trails.get(pressed.key())?;
        let target = &bound.target;
        if bound.preview || pressed.id() != &bound.id
            || plugin != target.at.plugin.as_ref() || pressed.page() != target.page.as_ref()
        {
            return None;
        }
        if !accepts || !trail_owner(&states, plugin).is_some_and(|now| bound.owner.package.same_package(now) == Some(true))
            || target.failed != self.failed.borrow().contains(&target.at)
            || bound.pending.as_ref().is_some_and(|one| !target.same_action(one))
            || (target.action.is_empty() && first_page(&kernel, plugin) != target.page)
        {
            if let Some(old) = presses.trails.remove(pressed.key()) {
                presses.retired.push(old.target.at);
            }
            return None;
        }
        bound.id.interactive().then(|| (target.at.clone(), target.action.clone(), bound.owner.package.clone()))
    }

    pub(in crate::plugins) fn line_press(&self, key: &SharedString) -> LinePress {
        let mut presses = self.presses.borrow_mut();
        let Some(target) = presses.lines.get_mut(key) else {
            return LinePress::Ignore;
        };
        let Some(kernel) = self.kernel() else { return target.rejected() };
        let Some(one) = target.current(&kernel, key) else { return target.rejected() };
        if target.failed != self.failed.borrow().contains(&target.at)
            || !target.same_action(&one)
            || (target.action.is_empty() && first_page(&kernel, &target.at.plugin) != target.page)
        {
            target.revoked = true;
            return target.rejected();
        }
        if !kernel.accepts_ui_requests(&target.at.plugin) {
            return target.rejected();
        }
        if target.action.is_empty() {
            return LinePress::Ignore;
        }
        LinePress::Dispatch(target.at.clone(), target.action.clone())
    }
}
