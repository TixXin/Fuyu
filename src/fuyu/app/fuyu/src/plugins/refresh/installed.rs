use super::*;

pub(super) struct Shown {
    pub source: EntityId,
    pub owner: Arc<PluginState>,
    pub kernel: Option<Weak<Kernel>>,
    pub failed: bool,
}

impl Bridge {
    pub(in crate::plugins) fn record_page(
        &self, at: &At, source: EntityId, owner: Option<Arc<PluginState>>, failed: bool, desktop: Option<EntityId>,
    ) {
        self.installed_page(at, source, owner.clone(), failed, desktop);
        if at.surface.point != Point::Window && desktop.is_none() { return; }
        let Some(owner) = owner else { return };
        let kernel = self.kernel().as_ref().map(Arc::downgrade);
        let mut refresh = self.refresh.borrow_mut();
        if failed {
            refresh.shown.insert(at.clone(), Shown { source, owner, kernel, failed });
        } else if let Some(shown) = refresh.shown.get_mut(at) {
            shown.kernel = kernel;
        }
    }

    pub(in crate::plugins) fn replaced_page(&self, at: &At, source: EntityId, owner: &PluginState) -> bool {
        let refresh = self.refresh.borrow();
        let Some(shown) = refresh.shown.get(at).filter(|shown| shown.source == source) else { return false };
        shown.owner.same_package(owner) != Some(true)
            || !shown.kernel.as_ref().zip(self.kernel()).is_some_and(|(old, now)| old.ptr_eq(&Arc::downgrade(&now)))
    }

    pub(in crate::plugins) fn prepare_window_page(&self, at: &At, owner: &PluginState, cx: &mut App) {
        if at.surface.point == Point::Window && let Some(view) = self.element(at)
            && self.replaced_page(at, view.entity_id(), owner)
        {
            self.unbind(at, cx);
            self.views.borrow_mut().remove(at);
        }
    }
}
