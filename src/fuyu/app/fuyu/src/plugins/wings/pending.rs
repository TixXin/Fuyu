use std::{path::PathBuf, rc::Rc};

use app_shell_ui::Standing;
use gpui::{AnyElement, AnyWindowHandle, App, Context, Entity, EntityId, Pixels, SharedString, Size, Window};

use super::{Beside, Bridge, PageEntry, SideWing, WingDeed, WingEdge, WingHost, Wings};

mod input;
mod visit;
use visit::Waiting;

pub(super) struct Request {
    pub(super) page: SharedString,
    pub(super) keyboard: bool,
}

pub(super) struct Selection {
    instance: EntityId,
    waiting: Option<Waiting>,
    reported: Option<(SharedString, AnyWindowHandle)>,
    last_lost: Option<AnyWindowHandle>,
}

fn active(wing: &SideWing) -> Option<&PageEntry> {
    wing.active().filter(|page| wing.is_open() && wing.has(&page.key))
}

impl Selection {
    fn new(instance: EntityId) -> Self {
        Self { instance, waiting: None, reported: None, last_lost: None }
    }

    fn check(&mut self, wing: &SideWing) {
        if let Some(waiting) = &self.waiting
            && (waiting.expired()
                || active(wing).is_none_or(|page| page.key != waiting.page || page.standing == Standing::Stuck))
        {
            self.waiting = None;
        }
    }

    fn keep_last_page(&self, wing: &SideWing, saved: Option<&str>, incoming: &mut Option<String>) {
        let Some(page) = active(wing) else { return };
        let key = page.key.as_str();
        if incoming.as_deref() == Some(key) {
            return;
        }
        let confirmed = saved == Some(key) && self.reported.as_ref().is_some_and(|(seen, _)| *seen == page.key);
        if self.waiting.as_ref().is_some_and(|wait| !wait.expired() && wait.page == key) || confirmed {
            *incoming = Some(key.to_owned());
        }
    }

    fn arrive(&mut self, page: &SharedString, window: AnyWindowHandle) -> bool {
        if self.last_lost == Some(window) {
            return false;
        }
        self.reported = Some((page.clone(), window));
        if self.waiting.as_ref().is_some_and(|wait| wait.page == *page) {
            self.waiting = None;
        }
        true
    }
}

impl Wings {
    fn selection<T>(&self, edge: WingEdge, instance: EntityId, update: impl FnOnce(&mut Selection) -> T) -> T {
        let mut selections = self.selections.borrow_mut();
        let choice = selections.entry(edge).or_insert_with(|| Selection::new(instance));
        if choice.instance != instance {
            *choice = Selection::new(instance);
        }
        update(choice)
    }

    pub(super) fn request(&self, edge: WingEdge, wing: &Entity<SideWing>, page: &str, by_user: bool, cx: &App) -> Option<Request> {
        self.selection(edge, wing.entity_id(), |choice| {
            choice.check(wing.read(cx));
            if !by_user && choice.waiting.as_ref().is_some_and(|wait| wait.page != page) {
                return None;
            }
            let page = SharedString::from(page.to_owned());
            if by_user {
                let arrived = choice.reported.as_ref().is_some_and(|(key, _)| *key == page);
                choice.waiting = (!arrived).then(|| Waiting::ordinary(page.clone()));
            }
            Some(Request { page, keyboard: by_user })
        })
    }

    pub(super) fn recheck(&self, edge: WingEdge, instance: EntityId, wing: &SideWing) {
        if let Some(choice) = self.selections.borrow_mut().get_mut(&edge)
            && choice.instance == instance
        {
            choice.check(wing);
        }
    }

    pub(super) fn forget_report(&self, page: &str, window: AnyWindowHandle, lost: bool) {
        for choice in self.selections.borrow_mut().values_mut() {
            if choice.reported.as_ref().is_some_and(|(key, handle)| key.as_str() == page && *handle == window) {
                choice.reported = None;
                if lost {
                    choice.last_lost = Some(window);
                }
            }
        }
    }
}

struct Attached {
    host: Beside,
    edge: WingEdge,
    instance: EntityId,
}

impl Bridge {
    pub(in crate::plugins) fn wing_host(
        &self,
        edge: WingEdge,
        cx: &mut Context<SideWing>,
    ) -> Rc<dyn WingHost> {
        let bridge = self.me.clone();
        let entity = cx.entity();
        cx.observe(&entity, move |wing, _, cx| {
            if let Some(bridge) = bridge.upgrade() {
                bridge.check_tray_visit(edge, wing, None, cx);
                bridge.wings.recheck(edge, cx.entity_id(), wing);
            }
        }).detach();
        Rc::new(Attached { host: Beside(self.me.clone()), edge, instance: cx.entity_id() })
    }
}

impl Attached {
    fn current(&self) -> Option<(Rc<Bridge>, Entity<SideWing>)> {
        let bridge = self.host.0.upgrade()?;
        let wing = bridge.wings.sides.borrow().get(&self.edge)?.clone();
        (wing.entity_id() == self.instance).then_some((bridge, wing))
    }
}

impl WingHost for Attached {
    fn seen(&self, page: &SharedString, size: Option<Size<Pixels>>, window: &mut Window, cx: &mut App) {
        if size.is_some() {
            let Some((bridge, wing)) = self.current() else { return };
            let handle = window.window_handle();
            if !wing.update(cx, |wing, cx| bridge.check_tray_visit(self.edge, wing, Some((page, handle)), cx)) {
                return;
            }
            if active(wing.read(cx)).is_none_or(|entry| entry.key != *page || entry.standing != Standing::Ready) {
                return;
            }
            if !bridge.wings.selection(self.edge, self.instance, |choice| choice.arrive(page, handle)) {
                return;
            }
        }
        self.host.seen(page, size, window, cx);
    }

    fn window_lost(&self, page: &SharedString, window: AnyWindowHandle, cx: &mut App) {
        self.host.window_lost(page, window, cx);
    }

    fn told(&self, edge: WingEdge, mut deed: WingDeed, cx: &mut App) {
        if let WingDeed::Changed(settings) = &mut deed {
            let Some((bridge, wing)) = self.current() else { return };
            if self.edge != edge {
                return;
            }
            if let Some(choice) = bridge.wings.selections.borrow().get(&edge)
                && choice.instance == self.instance
            {
                let saved = bridge.wings.settings.borrow();
                choice.keep_last_page(wing.read(cx), saved.side(edge).last_page.as_deref(), &mut settings.side_mut(edge).last_page);
            }
        }
        self.host.told(edge, deed, cx);
    }

    fn page(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.host.page(page, size, window, cx)
    }

    fn page_retry(&self, page: &PageEntry, cx: &App) -> app_shell_ui::RetryOffer {
        if self.current().is_none() {
            return app_shell_ui::RetryOffer::Unavailable;
        }
        self.host.page_retry(page, cx)
    }

    fn escape(&self, page: &SharedString, cx: &mut App) -> bool {
        self.accepts_input(page) && self.host.escape(page, cx)
    }

    fn takes_files(&self, page: &SharedString, cx: &App) -> bool {
        self.accepts_input(page) && self.host.takes_files(page, cx)
    }

    fn files_dropped(&self, page: &SharedString, paths: Vec<PathBuf>, cx: &mut App) {
        if self.accepts_input(page) {
            self.host.files_dropped(page, paths, cx);
        }
    }
}

#[cfg(test)]
mod tests;
