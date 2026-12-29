use std::{cell::RefCell, rc::{Rc, Weak}};

use app_kit::input::{EditorFocus, editor_focus};
use app_shell_core::place::{Edge, Notch};
use gpui::{AnyWindowHandle, App, Context, FocusHandle, Subscription, WeakFocusHandle, Window};

use super::{Face, Island};
use crate::island::live::Painted;

pub(in crate::island) struct ReturnFocus {
    trigger: WeakFocusHandle,
    leaving: Option<WeakFocusHandle>,
    window: AnyWindowHandle,
    live: Weak<RefCell<Painted>>,
    edge: Option<Edge>,
    notch: Option<Notch>,
    _watch: [Subscription; 3],
}

impl ReturnFocus {
    pub(super) fn new(island: &Island, window: &mut Window, cx: &Context<Island>) -> Option<Self> {
        let trigger = window.focused(cx)?;
        if !window.is_window_active()
            || !trigger.tab_stop
            || !trigger.is_rendered(window)
            || !island.painted(window)?.bar
            || !matches!(island.face, Face::Bar | Face::Peek)
            || island.plan.more.is_empty()
        {
            return None;
        }
        Some(Self {
            trigger: trigger.downgrade(),
            leaving: None,
            window: window.window_handle(),
            live: Rc::downgrade(&island.live),
            edge: island.put.stage().attached_edge,
            notch: island.lines.notch(),
            _watch: [
                cx.observe_window_activation(window, |island, _, _| island.forget_more_focus()),
                cx.observe_window_display(window, |island, _, _| island.forget_more_focus()),
                cx.observe_window_visibility(window, |island, visibility, _, _| {
                    if !visibility.is_visible() {
                        island.forget_more_focus();
                    }
                }),
            ],
        })
    }

    pub(in crate::island) fn closing(&self) -> bool {
        self.leaving.is_some()
    }

    fn current(&self, island: &Island, window: &Window, cx: &App) -> bool {
        if !window.is_window_active()
            || !window.is_visible()
            || window.window_handle() != self.window
            || island.window.get() != Some(self.window)
            || island.relay == Some(self.window)
            || !self.live.ptr_eq(&Rc::downgrade(&island.live))
            || self.edge != island.put.stage().attached_edge
            || self.notch != island.lines.notch()
            || !island.can_list_more()
            || !island.settings.shows_more
            || island.plan.more.is_empty()
            || island.popups.is_open()
            || island.resize.menu
            || island.shown.asking.is_some()
            || island.said.is_some()
            || island.flashing()
            || window.has_active_prompt()
        {
            return false;
        }
        let Some(leaving) = &self.leaving else { return island.listing };
        !island.listing && island.wanted_face() == Face::Bar
            && window.focused(cx).is_some_and(|current| {
                leaving == &current || editor_focus(window, cx) == EditorFocus::Floor
            })
    }
}

impl Island {
    fn forget_more_focus(&self) {
        self.peek.item_spots.borrow_mut().input.more_focus = None;
    }

    pub(in crate::island) fn check_more_focus(&self, window: &Window, cx: &App) {
        if self.peek.item_spots.borrow().input.more_focus.as_ref()
            .is_some_and(|focus| !focus.current(self, window, cx))
        {
            self.forget_more_focus();
        }
    }

    pub(in crate::island) fn close_more(
        &mut self,
        from: Option<&FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(focus) = &mut self.peek.item_spots.borrow_mut().input.more_focus {
            focus.leaving = from.map(FocusHandle::downgrade);
        }
        self.listing = false;
        self.changed(window, cx);
    }

    pub(super) fn follow_more_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let spots = self.peek.item_spots.borrow();
        let Some(leaving) = spots.input.more_focus.as_ref().and_then(|focus| focus.leaving.clone()) else {
            return;
        };
        cx.defer_in(window, move |island, window, cx| {
            let spots = island.peek.item_spots.borrow();
            let Some(focus) = spots.input.more_focus.as_ref().filter(|focus| focus.leaving.as_ref() == Some(&leaving)) else {
                return;
            };
            let current = island.face == Face::Bar && focus.current(island, window, cx);
            let bar = island.painted(window).map(|frame| frame.bar);
            if current && bar == Some(false) {
                return;
            }
            let trigger = focus.trigger.upgrade();
            drop(spots);
            island.forget_more_focus();
            if current && bar == Some(true)
                && let Some(trigger) = trigger
                && trigger.tab_stop
                && trigger.is_rendered(window)
            {
                window.focus(&trigger, cx);
            }
        });
    }
}
