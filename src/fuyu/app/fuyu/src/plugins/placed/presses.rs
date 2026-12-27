use std::{collections::{HashMap, HashSet}, sync::Arc};

use app_kernel::{Kernel, News, Placed, PluginRecord, PluginState, PluginStates, Status};
use app_shell_ui::{Island, TrailEntry, TrailId, TrailTarget};
use fuyu_api::Point;
use fuyu_view::{Action, Line, Trail};
use gpui::{Context, SharedString};

use super::{At, Bridge, convert, decode, first_page, said};

#[derive(Default)]
pub(in crate::plugins) struct Presses {
    trails: HashMap<SharedString, BoundTrail>,
    trail_plugins: HashSet<Arc<str>>,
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
    owner: PluginState,
    target: Target,
    pending: Option<Placed>,
}

pub(super) fn trail_owner<'a>(states: &'a PluginStates, plugin: &str) -> Option<&'a PluginState> {
    let PluginRecord::Installed(owner) = states.get(plugin)? else { return None };
    (owner.saved_on() && !owner.paused && !owner.runtime_blocked && !owner.update_pending
        && matches!(owner.status, Some(Status::Running | Status::Idle))).then_some(owner)
}

impl BoundTrail {
    fn continues(&self, owner: &PluginState, next: &Target) -> bool {
        self.owner.same_package(owner) == Some(true)
            && self.target.at == next.at
            && self.target.action == next.action
            && self.target.page == next.page
            && self.target.failed == next.failed
            && (!next.failed || self.target.revision == next.revision)
    }

    fn observe(&mut self, one: &Placed) -> bool {
        if !self.target.owns(one) {
            return false;
        }
        if let Some(pending) = &self.pending {
            if pending.revision == one.revision {
                return true;
            }
            if !self.target.same_action(pending) {
                return false;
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

fn key(placed: &Placed) -> SharedString {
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

impl Presses {
    pub(super) fn observe(&mut self, point: Point, placed: &[Placed]) -> HashSet<SharedString> {
        let mut by_key = HashMap::with_capacity(placed.len());
        for one in placed {
            by_key.entry(key(one)).and_modify(|target| *target = None).or_insert(Some(one));
        }
        let live = |key: &SharedString| by_key.get(key).copied().flatten();
        if point == Point::Collapsed {
            self.trail_plugins.clear();
            self.trail_plugins.extend(placed.iter().map(|one| one.plugin.clone()));
            self.trails.retain(|key, bound| live(key).is_some_and(|one| bound.observe(one)));
        } else if point == Point::Line {
            for (key, target) in &mut self.lines {
                if !live(key).is_some_and(|one| target.owns(one)) {
                    target.revoked = true;
                }
            }
        }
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

    pub(super) fn bind_trails(&mut self, items: Vec<(TrailEntry, PluginState, Target)>) -> Vec<(TrailEntry, TrailId)> {
        let mut before = std::mem::take(&mut self.trails);
        items.into_iter().map(|(entry, owner, target)| {
            let id = before.remove(&entry.key)
                .filter(|old| old.continues(&owner, &target))
                .map(|old| old.id)
                .unwrap_or_default();
            let bound = BoundTrail { id: id.clone(), owner, target, pending: None };
            self.trails.insert(entry.key.clone(), bound);
            (entry, id)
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
                self.presses.borrow_mut().trails.retain(|_, bound| bound.target.at.plugin != *plugin);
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

    pub(in crate::plugins) fn checked_trail(&self, pressed: &TrailTarget) -> Option<(At, Action)> {
        let kernel = self.kernel()?;
        let plugin = pressed.plugin().as_ref();
        let page = pressed.page().and_then(|_| first_page(&kernel, plugin));
        let accepts = kernel.accepts_ui_requests(plugin);
        let current = kernel.placed(Point::Collapsed);
        let states = kernel.plugin_states();
        let mut presses = self.presses.borrow_mut();
        presses.observe(Point::Collapsed, &current);
        let bound = presses.trails.get(pressed.key())?;
        let target = &bound.target;
        if pressed.id() != &bound.id || plugin != target.at.plugin.as_ref() || pressed.page() != target.page.as_ref() {
            return None;
        }
        if !accepts || !trail_owner(&states, plugin).is_some_and(|now| bound.owner.same_package(now) == Some(true))
            || target.failed != self.failed.borrow().contains(&target.at)
            || bound.pending.as_ref().is_some_and(|one| !target.same_action(one))
            || (target.action.is_empty() && (page.is_none() || page != target.page))
        {
            presses.trails.remove(pressed.key());
            return None;
        }
        Some((target.at.clone(), target.action.clone()))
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
