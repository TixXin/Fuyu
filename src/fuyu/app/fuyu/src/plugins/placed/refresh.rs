use std::{
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
    sync::{Arc, Weak},
};

use app_kernel::{Kernel, Placed, PluginState, PluginStates};
use app_shell_ui::Island;
use fuyu_api::Point;
use gpui::{Context, SharedString, WeakEntity};

use super::{At, Bridge, Fallback, PlacedItems, Reply, presses::{key, trail_owner}, read};

#[cfg(test)]
mod tests;

const DECODERS: usize = 4;

type Show<T> = fn(&Bridge, PlacedItems<T>, &mut Island, &mut Context<Island>);

struct Source {
    placed: Placed,
    owner: PluginState,
}

impl Source {
    fn matches(&self, one: &Placed) -> bool {
        self.placed.plugin == one.plugin
            && self.placed.surface == one.surface
            && self.placed.revision == one.revision
            && Arc::ptr_eq(&self.placed.content, &one.content)
    }
}

#[derive(Default)]
pub(super) struct Refresh {
    kernel: Weak<Kernel>,
    island: Option<WeakEntity<Island>>,
    pub(super) order: Vec<SharedString>,
    current: HashMap<SharedString, Rc<Source>>,
    waiting: VecDeque<SharedString>,
    running: HashMap<SharedString, Rc<Source>>,
    repaint: bool,
    reordered: bool,
}

impl Refresh {
    pub(super) fn uses(&self, kernel: &Arc<Kernel>) -> bool {
        self.kernel.ptr_eq(&Arc::downgrade(kernel))
    }

    pub(super) fn clear(&mut self) {
        self.reordered = true;
        self.current.clear();
        self.order.clear();
        self.waiting.clear();
    }

    pub(super) fn stop(&mut self, plugin: &str) {
        self.current.retain(|_, source| source.placed.plugin.as_ref() != plugin);
        self.order.retain(|key| self.current.contains_key(key));
        self.waiting.retain(|key| self.current.contains_key(key));
    }

    pub(super) fn observe(&mut self, placed: Vec<Placed>, states: &PluginStates) {
        let mut before = std::mem::take(&mut self.current);
        let order = std::mem::take(&mut self.order);
        for one in placed {
            let Some(owner) = trail_owner(states, &one.plugin) else { continue };
            let key = key(&one);
            let source = before.remove(&key)
                .filter(|source| source.matches(&one) && source.owner.same_package(owner) == Some(true))
                .unwrap_or_else(|| Rc::new(Source { placed: one, owner: owner.clone() }));
            self.order.push(key.clone());
            self.current.insert(key, source);
        }
        self.reordered |= order != self.order;
        self.waiting.retain(|key| self.current.contains_key(key));
    }

    pub(super) fn owner(&self, one: &Placed) -> Option<&PluginState> {
        self.current.get(&key(one)).filter(|source| source.matches(one)).map(|source| &source.owner)
    }

    pub(super) fn request(&mut self, needs: impl Fn(&SharedString) -> bool) {
        let queued: HashSet<_> = self.waiting.iter().cloned().collect();
        for key in &self.order {
            if needs(key) && !queued.contains(key)
                && !self.running.get(key).is_some_and(|job| Rc::ptr_eq(job, &self.current[key]))
            {
                self.waiting.push_back(key.clone());
            }
        }
    }

    fn start(&mut self) -> Option<Rc<Source>> {
        if self.running.len() >= DECODERS {
            return None;
        }
        let index = self.waiting.iter().position(|key| !self.running.contains_key(key))?;
        let key = self.waiting.remove(index)?;
        let job = self.current.get(&key)?.clone();
        self.running.insert(key, job.clone());
        Some(job)
    }

    fn accepts(&self, job: &Rc<Source>) -> bool {
        self.current.get(&key(&job.placed)).is_some_and(|now| Rc::ptr_eq(now, job))
    }

    fn complete(&mut self, job: &Rc<Source>) -> bool {
        let key = key(&job.placed);
        if !self.running.get(&key).is_some_and(|active| Rc::ptr_eq(active, job)) {
            return false;
        }
        self.running.remove(&key);
        true
    }
}

impl Bridge {
    pub(super) fn read_trails<T: Reply + Fallback + Send + 'static>(
        &self,
        show: Show<T>,
        at: Option<&At>,
        cx: &mut Context<Island>,
    ) {
        let Some(kernel) = self.kernel() else { return };
        let mut presses = self.presses.borrow_mut();
        if !presses.refresh.uses(&kernel)
            || presses.refresh.island.as_ref().and_then(WeakEntity::upgrade).is_none_or(|island| island.entity_id() != cx.entity_id())
        {
            presses.reset_trails();
            presses.refresh.kernel = Arc::downgrade(&kernel);
            presses.refresh.island = Some(cx.weak_entity());
        }
        presses.observe_trails(kernel.placed(Point::Collapsed), &kernel.plugin_states());
        presses.request_trails(at);
        drop(presses);
        self.repaint_trails(show, cx);
        self.decode_trails(show, cx);
    }

    pub(super) fn repaint_trails<T: Reply + Fallback + Send + 'static>(&self, show: Show<T>, cx: &mut Context<Island>) {
        let mut presses = self.presses.borrow_mut();
        if presses.refresh.repaint || (presses.retired.is_empty() && !presses.refresh.reordered) {
            return;
        }
        presses.refresh.repaint = true;
        let me = self.me.clone();
        cx.spawn(async move |_, cx| {
            let Some(bridge) = me.upgrade() else { return };
            let island = {
                let mut presses = bridge.presses.borrow_mut();
                presses.refresh.repaint = false;
                presses.refresh.island.clone()
            };
            if let Some(island) = island {
                drop(island.update(cx, |island, cx| bridge.finish_trail(show, None, island, cx)));
            }
        }).detach();
    }

    fn decode_trails<T: Reply + Fallback + Send + 'static>(&self, show: Show<T>, cx: &mut Context<Island>) {
        while let Some(job) = self.presses.borrow_mut().refresh.start() {
            let placed = job.placed.clone();
            let decoded = cx.background_executor().spawn(async move { read::<T>(&placed) });
            let me = self.me.clone();
            cx.spawn(async move |_, cx| {
                let result = decoded.await;
                let Some(bridge) = me.upgrade() else { return };
                let (island, current) = {
                    let mut presses = bridge.presses.borrow_mut();
                    if !presses.refresh.complete(&job)
                        || bridge.kernel().is_none_or(|kernel| !presses.refresh.uses(&kernel))
                    {
                        return;
                    }
                    (presses.refresh.island.clone(), presses.refresh.accepts(&job))
                };
                if let Some(island) = island {
                    drop(island.update(cx, |island, cx| {
                        if current {
                            bridge.finish_trail(show, Some((job, result)), island, cx);
                        } else {
                            bridge.decode_trails(show, cx);
                        }
                    }));
                }
            }).detach();
        }
    }

    fn finish_trail<T: Reply + Fallback + Send + 'static>(
        &self,
        show: Show<T>,
        result: Option<(Rc<Source>, Option<T>)>,
        island: &mut Island,
        cx: &mut Context<Island>,
    ) {
        let Some(kernel) = self.kernel() else { return };
        let mut presses = self.presses.borrow_mut();
        if !presses.refresh.uses(&kernel) {
            return;
        }
        presses.observe_trails(kernel.placed(Point::Collapsed), &kernel.plugin_states());
        let redraw = std::mem::take(&mut presses.refresh.reordered) || !presses.retired.is_empty();
        let mut failed = self.failed.borrow_mut();
        for at in presses.retired.drain(..) {
            failed.remove(&at);
            self.pictures.forget(&at, cx);
        }
        let mut updates = Vec::new();
        if let Some((job, value)) = result && presses.refresh.accepts(&job) {
            let one = job.placed.clone();
            let at = At { plugin: one.plugin.clone(), surface: one.surface.clone() };
            let trail = match value {
                Some(trail) => {
                    failed.remove(&at);
                    trail
                }
                None => {
                    if failed.insert(at) {
                        log::warn!("plugins: invalid view at {}", Point::Collapsed.name());
                    }
                    T::missing(self.chinese.get())
                }
            };
            updates.push((one, trail));
        }
        drop(failed);
        drop(presses);
        if redraw || !updates.is_empty() {
            show(self, updates, island, cx);
        }
        self.decode_trails(show, cx);
    }
}
