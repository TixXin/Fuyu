use std::panic::Location;

use gpui::{AppContext, Context, WeakEntity, Window};

pub(super) trait TryUpdate<T> {
    #[track_caller]
    fn try_update<C: AppContext, R>(&self, cx: &mut C, work: impl FnOnce(&mut T, &mut Context<T>) -> R) -> Option<R>;

    #[track_caller]
    fn try_update_in<C: AppContext, R>(&self, cx: &mut C, work: impl FnOnce(&mut T, &mut Window, &mut Context<T>) -> R) -> Option<R>;
}

impl<T: 'static> TryUpdate<T> for WeakEntity<T> {
    fn try_update<C: AppContext, R>(&self, cx: &mut C, work: impl FnOnce(&mut T, &mut Context<T>) -> R) -> Option<R> {
        let from = Location::caller();
        self.update(cx, work).inspect_err(|why| missed(self, why, from)).ok()
    }

    fn try_update_in<C: AppContext, R>(&self, cx: &mut C, work: impl FnOnce(&mut T, &mut Window, &mut Context<T>) -> R) -> Option<R> {
        let from = Location::caller();
        self.update_in(cx, work).inspect_err(|why| missed(self, why, from)).ok()
    }
}

fn missed<T: 'static>(entity: &WeakEntity<T>, why: &dyn std::fmt::Display, from: &Location<'_>) {
    if entity.upgrade().is_none() {
        log::trace!("{from}: skipped an update, the view is closed");
    } else {
        log::warn!("{from}: lost an update while the view is still open: {why}");
    }
}
