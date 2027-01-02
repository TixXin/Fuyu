use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

use app_kernel::OpenTarget;
use app_shell_core::{place::Rect, taskbar::State};
use app_shell_ui::{Popup, PopupDeed, PopupHost, Stays, taskbar::{Strip, StripHost}};
use fuyu_api::Failure;
use fuyu_contracts_island::{TaskbarWindow, WindowInfo};
use gpui::{AnyElement, AnyWindowHandle, App, Entity, IntoElement, ParentElement, Styled, Window, div};

use super::{Answer, At, Bridge, bounds, edge, native::{NativePage, Trouble}, reconcile, unsupported, web};

#[derive(Clone)]
pub(super) enum Native {
    Popup(Entity<Popup>),
    Strip(Entity<Strip>),
    Page(Rc<NativePage>),
}

#[derive(Clone)]
pub(in crate::plugins) struct Held {
    pub(super) native: Native,
    pub(super) host: Rc<Inside>,
}

impl Held {
    pub(super) fn popup(&self) -> Option<Entity<Popup>> {
        match &self.native {
            Native::Popup(popup) => Some(popup.clone()),
            Native::Strip(_) | Native::Page(_) => None,
        }
    }
}

pub(super) struct Inside {
    pub(super) me: Weak<Self>,
    pub(super) bridge: Weak<Bridge>,
    pub(super) at: At,
    pub(super) edge: Option<edge::Dock>,
    pub(super) taskbar: Option<TaskbarWindow>,
    pub(super) window: Cell<Option<AnyWindowHandle>>,
    pub(super) stays: Stays,
    pub(super) parent: Option<At>,
    pub(super) info: RefCell<WindowInfo>,
    pub(super) hidden: Cell<bool>,
    pub(super) quiet: Cell<bool>,
    pub(super) ready: Cell<bool>,
    pub(super) auto_opened: Cell<bool>,
    pub(super) opening: RefCell<Option<OpenTarget>>,
    pub(super) pending: RefCell<Vec<Answer<()>>>,
    pub(super) page: RefCell<Option<web::PageFile>>,
    pub(super) page_owner: RefCell<Option<std::sync::Weak<fuyu_api::Manifest>>>,
    pub(super) getting_seq: Cell<u64>,
    pub(super) getting: RefCell<Option<super::native::Getting>>,
    pub(super) pane: RefCell<Option<Entity<web::WebPane>>>,
    pub(super) readers: RefCell<Option<web::Readers>>,
    pub(super) trouble: Cell<Option<Trouble>>,
}

impl Inside {
    fn trouble_answer(&self) -> Option<Failure> {
        match self.trouble.get()? {
            Trouble::Misfit(_) => Some(unsupported()),
            Trouble::Fell { .. } => Some(Failure::new("failed", "the page did not open")),
            Trouble::NoProgram => match &*self.getting.borrow() {
                Some(super::native::Getting::Now { .. } | super::native::Getting::Opening) => None,
                Some(super::native::Getting::Stopped) => Some(Failure::new(Failure::CANCELLED, "the page program download was cancelled")),
                Some(super::native::Getting::Failed(_)) | None => Some(Failure::new(Failure::NOT_READY, "the page program is not ready")),
            },
        }
    }

    pub(super) fn answer_when_shown(&self, send: Answer<()>) {
        if self.info.borrow().closed {
            _ = send.send(Err(reconcile::closed()));
        } else if let Some(error) = self.trouble_answer() {
            _ = send.send(Err(error));
        } else if self.info.borrow().visible && self.trouble.get().is_none() {
            _ = send.send(Ok(()));
        } else {
            self.pending.borrow_mut().push(send);
        }
    }

    pub(super) fn answered(&self, result: Result<(), Failure>) {
        if self.info.borrow().closed && let Some(dock) = &self.edge {
            dock.stop();
        }
        for send in self.pending.take() {
            _ = send.send(result.clone());
        }
    }

    pub(super) fn fail(&self, error: Failure, cx: &mut App) {
        let Some(bridge) = self.callback(cx) else { return };
        self.reject(&bridge, error, cx);
    }

    pub(super) fn reject(&self, bridge: &Bridge, error: Failure, cx: &mut App) {
        self.opening.take();
        self.answered(Err(error.clone()));
        bridge.refused(&self.at, error);
        bridge.remove_window(&self.at, cx);
    }

    pub(super) fn seen(&self, bridge: &Bridge, own: Option<AnyWindowHandle>, cx: &mut App) {
        self.window.set(own);
        self.shown(bridge, own.is_some(), cx);
    }

    pub(super) fn shown(&self, bridge: &Bridge, seen: bool, cx: &mut App) {
        if seen {
            self.opening.take();
        }
        let changed = self.info.borrow().visible != seen;
        self.info.borrow_mut().visible = seen;
        if changed {
            bridge.surface_seen(&self.at, seen, cx);
            if !seen {
                if let Some(pane) = self.pane.take() {
                    pane.update(cx, |pane, _| pane.shut());
                }
                self.readers.take();
                bridge.views.borrow_mut().remove(&self.at);
                bridge.rooms.borrow_mut().remove(&self.at);
            }
            self.publish(bridge);
        }
        if seen {
            self.auto_opened.set(false);
            self.ready.set(true);
            if self.trouble.get().is_none() {
                self.answered(Ok(()));
            }
        }
    }

    pub(super) fn publish(&self, bridge: &Bridge) {
        bridge.places.changes.send(&self.at.plugin, &self.info.borrow());
    }

    pub(super) fn frame(&self, bridge: &Bridge, frame: Rect, through: bool, cx: &mut App) {
        let now = bounds(frame);
        let mut info = self.info.borrow_mut();
        if info.bounds == now && info.click_through == through {
            return;
        }
        info.bounds = now;
        info.click_through = through;
        drop(info);
        if self.ready.get() {
            self.publish(bridge);
        }
        bridge.follow_previews(&self.at, cx);
    }
}

impl StripHost for Inside {
    fn content(&self, _: &mut Window, _: &mut App) -> AnyElement {
        let inside = self.bridge().and_then(|bridge| bridge.element(&self.at));
        div().size_full().overflow_hidden().children(inside).into_any_element()
    }

    fn placed(&self, state: State, shown: Option<(AnyWindowHandle, Rect)>, cx: &mut App) {
        let Some(bridge) = self.callback(cx) else { return };
        if let Some((window, frame)) = shown.filter(|_| !self.hidden.get()) {
            self.frame(&bridge, frame, false, cx);
            bridge.measured(&self.at, (frame.width as u32, frame.height as u32), cx);
            self.seen(&bridge, Some(window), cx);
            drop(window.update(cx, |_, window, _| window.refresh()));
        } else if !self.ready.get() && !self.hidden.get() {
            let why = super::taskbar::refusal(state, bridge.taskbar_supported());
            if self.auto_opened.get() && matches!(state, State::NoBar | State::BarHidden | State::Covered) {
                self.answered(Err(why));
                self.seen(&bridge, None, cx);
                return;
            }
            self.reject(&bridge, why, cx);
        } else {
            let why = if self.hidden.get() {
                Failure::new(Failure::CANCELLED, "window hidden")
            } else {
                super::taskbar::refusal(state, bridge.taskbar_supported())
            };
            self.answered(Err(why));
            self.seen(&bridge, None, cx);
        }
    }

    fn failed(&self, cx: &mut App) {
        self.fail(unsupported(), cx);
    }
}

impl PopupHost for Inside {
    fn content(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        if let Some(trouble) = self.trouble.get() {
            return self.explain(trouble, cx);
        }
        let page = self.page.borrow().clone();
        match page {
            Some(page) => self.web_content(&page, window, cx),
            None => self.popup_content(cx),
        }
    }

    fn escape(&self, _: &mut App) -> bool {
        self.bridge().is_some_and(|bridge| bridge.takes_escape(&self.at))
    }

    fn told(&self, deed: PopupDeed, window: &mut Window, cx: &mut App) {
        let Some(bridge) = self.callback(cx) else { return };
        if let Some(page) = bridge.page_at(&self.at) {
            if deed == PopupDeed::Seen(false) && page.cover_closed(cx) {
                self.close_covered(&bridge, &page, cx);
            }
            return;
        }
        match deed {
            PopupDeed::Pinned(place) if self.stays != Stays::UntilClosed => bridge.put_down(&self.at, place, cx),
            PopupDeed::Pinned(_) => {}
            PopupDeed::Seen(true) if !self.hidden.get() && self.confirm_popup(&bridge, cx) => {
                self.seen(&bridge, Some(window.window_handle()), cx);
            }
            PopupDeed::Seen(true) => {}
            PopupDeed::Seen(false) => {
                if bridge.popup(&self.at).is_some_and(|popup| popup.read(cx).is_open()) {
                    return;
                }
                if self.hidden.get() {
                    self.seen(&bridge, None, cx);
                } else {
                    bridge.remove_window(&self.at, cx);
                }
            }
        }
        window.refresh();
    }

    fn changed(&self, frame: Rect, through: bool, cx: &mut App) {
        if !self.hidden.get() && let Some(bridge) = self.bridge().filter(|bridge| !bridge.runs_page(&self.at)) {
            self.frame(&bridge, frame, through, cx);
            if bridge.is_edge(&self.at, cx) {
                bridge.measured(&self.at, (frame.width as u32, frame.height as u32), cx);
            }
        }
    }

    fn failed(&self, cx: &mut App) {
        if self.bridge().is_some_and(|bridge| bridge.page_at(&self.at).is_none_or(|page| page.has_cover())) {
            self.fail(unsupported(), cx);
        }
    }
}
