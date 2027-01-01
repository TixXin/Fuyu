use super::{Before, Context, Done, FreshSettings, SharedString, UndoOf, Window};
use crate::fresh::open_apps::List;

impl FreshSettings {
    fn app_previous_entry(&self) -> Option<&Done> {
        let done = self.topics.done.as_ref()?;
        if done.undone || done.status_only() { self.topics.older.last() } else { Some(done) }
    }

    pub(super) fn apps_block_undo(&self) -> bool {
        let Some(next) = self.app_previous_entry() else { return false };
        let Some(Before::Apps(proof)) = &next.from else { return false };
        next.page != self.at
            || !List::from_key(&next.key).is_some_and(|list| self.apps_ready(list))
            || !self.known.gestures.as_deref().is_some_and(|snapshot| proof.check(snapshot).is_ok())
    }

    pub(super) fn undo_app_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(next) = self.app_previous_entry() else { return false };
        let Some(list) = List::from_key(&next.key) else { return false };
        if self.apps_block_undo() || !matches!(next.from, Some(Before::Apps(_))) { return true; }
        let top = self.topics.done.take().filter(|done| !done.undone && !done.status_only());
        let Some(mut done) = top.or_else(|| self.topics.older.pop()) else { return true };
        let Some(Before::Apps(proof)) = done.from.take() else { return true };
        self.undid(UndoOf::Topic);
        self.topics.done = self.topics.older.pop();
        self.undo_apps(list, proof, window, cx);
        true
    }

    pub(in crate::fresh) fn apps_undone(&mut self, key: SharedString, title: SharedString, cx: &mut Context<Self>) {
        self.remember(key, title, None, cx);
        if let Some(done) = &mut self.topics.done { done.undone = true; }
        self.next_undo_stamp();
    }
}
