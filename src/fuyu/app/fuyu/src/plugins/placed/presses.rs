use std::collections::{HashMap, HashSet};

use app_kernel::{Kernel, Placed};
use fuyu_api::Point;
use fuyu_view::{Action, Line, Trail};
use gpui::SharedString;

use super::{At, Bridge, convert, decode, first_page, said};

#[derive(Default)]
pub(in crate::plugins) struct Presses {
    shown: HashMap<Point, HashMap<SharedString, Target>>,
    conflicts: HashSet<Point>,
    pub(in crate::plugins) seen: Option<SharedString>,
}

pub(in crate::plugins) enum BarPress {
    Dispatch(At, Action),
    BlockPage(SharedString),
    Ignore,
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

    fn rejected(&self) -> BarPress {
        self.page.clone().map_or(BarPress::Ignore, BarPress::BlockPage)
    }
}

impl Presses {
    pub(super) fn observe(&mut self, point: Point, placed: &[Placed]) -> HashSet<SharedString> {
        let mut by_key = HashMap::with_capacity(placed.len());
        for one in placed {
            by_key.entry(key(one)).and_modify(|target| *target = None).or_insert(Some(one));
        }
        if let Some(shown) = self.shown.get_mut(&point) {
            for (key, target) in shown {
                let live = by_key.get(key).copied().flatten();
                if !live.is_some_and(|one| target.owns(one)) {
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

    pub(super) fn replace(&mut self, point: Point, targets: HashMap<SharedString, Target>) {
        self.shown.insert(point, targets);
    }

    pub(in crate::plugins) fn visible_line(&mut self, kernel: &Kernel) -> Option<At> {
        let key = self.seen.as_ref()?;
        let target = self.shown.get_mut(&Point::Line)?.get_mut(key)?;
        target.current(kernel, key)?;
        Some(target.at.clone())
    }

    pub(in crate::plugins) fn expired_line(&mut self, kernel: &Kernel, key: &SharedString, revision: u64) -> Option<At> {
        let target = self.shown.get_mut(&Point::Line)?.get_mut(key)?;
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

    pub(in crate::plugins) fn bar_press(&self, point: Point, key: &SharedString) -> BarPress {
        let mut presses = self.presses.borrow_mut();
        let Some(target) = presses.shown.get_mut(&point).and_then(|shown| shown.get_mut(key)) else {
            return BarPress::Ignore;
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
            return BarPress::Ignore;
        }
        BarPress::Dispatch(target.at.clone(), target.action.clone())
    }
}
