use std::{cell::Cell, rc::{Rc, Weak}, time::{Duration, Instant}};

use app_kit::{DragOut, PopupStack, Theme, input::{EditorFocus, editor_focus}};
use app_shell_core::{
    place::Rect,
    popup::{EdgeClaim, EdgeOwner, EdgeRegion, EdgeReveals, EdgeShare, EdgeWait, LOOK_AGAIN_MS, logical},
};
use app_shell_native::{Panel, cursor, left_button_down};
use gpui::{AppContext, Context};

use super::{Popup, pixels};

#[cfg(test)]
mod share;

pub(super) struct AutoHide {
    layout: Option<(EdgeRegion, f32)>,
    owner: Rc<dyn Fn(bool) -> EdgeOwner>,
    layers: PopupStack,
    wait: EdgeWait,
    share: Option<EdgeShare>,
    dwell: Option<EdgeClaim>,
    tucked: Rc<Cell<bool>>,
}

struct Change {
    tucked: Weak<Cell<bool>>,
    owner: Rc<dyn Fn(bool) -> EdgeOwner>,
    layers: PopupStack,
    region: EdgeRegion,
    claim: Option<EdgeClaim>,
    show: bool,
    explicit: bool,
}

impl Change {
    fn apply(self, at: Option<(i32, i32)>, pressed: bool, present: impl FnOnce(bool, Rect) -> bool) {
        let Some(tucked) = self.tucked.upgrade() else { return };
        if tucked.get() != self.show || (self.owner)(true) != EdgeOwner::Active {
            return;
        }
        if !self.explicit && (pressed || (!self.show && self.layers.is_open()) || !self.region.wants_change(self.show, at)) {
            return;
        }
        if let Some(claim) = self.claim && !at.is_some_and(|point| claim.contains(point)) {
            return;
        }
        tucked.set(!present(self.show, self.region.frame));
    }

    fn queue(self, panel: &Panel) {
        panel.soon(move |panel| {
            if !panel.alive() {
                return;
            }
            self.apply(pointer(), left_button_down(), |show, frame| {
                if show && panel.inside() != pixels(frame) {
                    Popup::fit_panel(panel, frame);
                    if panel.inside() != pixels(frame) {
                        return false;
                    }
                }
                panel.show(show);
                panel.visible()
            });
        });
    }
}

fn pointer() -> Option<(i32, i32)> {
    cursor().map(|point| (point.x, point.y))
}

impl AutoHide {
    fn new(owner: impl Fn(bool) -> EdgeOwner + 'static) -> Self {
        Self {
            layout: None,
            owner: Rc::new(owner),
            layers: PopupStack::default(),
            wait: EdgeWait::default(),
            share: None,
            dwell: None,
            tucked: Rc::default(),
        }
    }

    pub(super) fn layout(&mut self, target: Option<(&str, EdgeRegion, f32)>) {
        let layout = target.map(|(_, region, scale)| (region, scale));
        let changed = match (&self.share, target) {
            (Some(share), Some((screen, region, _))) => share.place(screen, region.trigger),
            (Some(share), None) => {
                share.leave();
                false
            }
            _ => false,
        };
        if changed || self.layout != layout {
            self.cancel();
            self.layout = layout;
        }
    }

    fn cancel(&mut self) {
        self.wait.cancel();
        self.dwell = None;
        if Rc::weak_count(&self.tucked) != 0 {
            self.tucked = Rc::new(Cell::new(self.tucked.get()));
        }
    }

    fn after_wait(&mut self, at: Option<(i32, i32)>, now: Instant, delay: Duration) -> Option<Change> {
        let tucked = self.tucked.get();
        if tucked && self.dwell.is_none() && Rc::weak_count(&self.tucked) != 0 {
            return None;
        }
        if tucked && self.dwell.as_ref().is_some_and(|claim| !claim.current()) {
            self.cancel();
        }
        let mut wanted = self.layout.is_some_and(|(region, _)| region.wants_change(tucked, at));
        if wanted && tucked && let Some(share) = &self.share {
            let claim = self.dwell.get_or_insert_with(|| share.claim());
            wanted = at.is_some_and(|point| claim.contains(point));
        }
        if !wanted {
            self.cancel();
            return None;
        }
        if Rc::weak_count(&self.tucked) != 0 || !self.wait.ready(wanted, now, delay) {
            return None;
        }
        self.change(false)
    }

    fn change(&self, explicit: bool) -> Option<Change> {
        let (region, _) = self.layout?;
        if Rc::weak_count(&self.tucked) != 0 || (explicit && !self.tucked.get()) {
            return None;
        }
        let show = self.tucked.get();
        let claim = if show && !explicit && self.share.is_some() {
            Some(self.dwell.clone()?)
        } else {
            None
        };
        Some(Change {
            tucked: Rc::downgrade(&self.tucked),
            owner: Rc::clone(&self.owner),
            layers: self.layers.clone(),
            region,
            claim,
            show,
            explicit,
        })
    }
}

impl Popup {
    pub fn auto_hide_edge(mut self, owner: impl Fn(bool) -> EdgeOwner + 'static) -> Self {
        if let Some(edge) = &mut self.edge {
            edge.auto = Some(AutoHide::new(owner));
        }
        self
    }

    pub fn share_edge_reveal(mut self, group: &Rc<EdgeReveals>) -> Self {
        if let Some(edge) = &mut self.edge {
            let side = edge.current().side;
            if let Some(auto) = &mut edge.auto {
                auto.share = Some(group.join(side));
            }
        }
        self
    }

    fn auto(&self) -> Option<&AutoHide> {
        self.edge.as_ref()?.auto.as_ref()
    }

    fn auto_mut(&mut self) -> Option<&mut AutoHide> {
        self.edge.as_mut()?.auto.as_mut()
    }

    pub(super) fn auto_hides(&self) -> bool {
        self.auto().is_some()
    }

    pub(crate) fn edge_owner(&self) -> Option<Rc<dyn Fn(bool) -> EdgeOwner>> {
        self.auto()
            .map(|auto| Rc::clone(&auto.owner))
            .or_else(|| self.edge_resize().map(|resize| Rc::clone(&resize.owner)))
    }

    pub fn edge_layers(&self) -> Option<PopupStack> {
        Some(self.auto()?.layers.clone())
    }

    pub fn edge_interaction(&mut self) {
        if let Some(auto) = self.auto_mut() && !auto.tucked.get() {
            auto.cancel();
        }
    }

    pub(super) fn edge_tucked(&self) -> bool {
        self.auto().is_some_and(|auto| auto.tucked.get())
    }

    pub(super) fn edge_bounds(&self) -> Option<Rect> {
        let (region, scale) = self.auto()?.layout?;
        Some(logical(region.frame, scale))
    }

    pub(super) fn stop_reveal(&mut self) {
        self.stop_edge_drag();
        let Some(auto) = self.auto_mut() else { return };
        auto.cancel();
        if let Some(share) = &auto.share {
            share.leave();
        }
        auto.tucked.set(false);
        auto.layers.clear();
        self.looking = None;
    }

    pub(super) fn restore_edge(&mut self, cx: &mut Context<Self>) {
        if !self.is_open() || self.dragging_edge() {
            return;
        }
        self.realign(cx);
        let Some(auto) = self.edge.as_mut().and_then(|edge| edge.auto.as_mut()) else { return };
        auto.cancel();
        if let Some(panel) = &self.panel && let Some(change) = auto.change(true) {
            change.queue(panel);
        }
    }

    pub(super) fn watch_edge(&mut self, cx: &mut Context<Self>) -> bool {
        if self.auto().is_none() || !self.is_open() || self.panel.is_none() {
            return false;
        }
        let interval = Duration::from_secs_f64(LOOK_AGAIN_MS / 1000.0);
        let recheck = Theme::of(cx).motion.settle;
        self.looking = Some(cx.spawn(async move |popup, cx| {
            let mut next = cx.background_executor().now() + recheck;
            loop {
                cx.background_executor().timer(interval).await;
                let at = cx.background_spawn(async { pointer() }).await;
                let now = cx.background_executor().now();
                let refresh = now >= next;
                if refresh {
                    next = now + recheck;
                }
                if !popup.update(cx, |popup, cx| popup.poll_edge(at, refresh, cx)).unwrap_or(false) {
                    break;
                }
            }
        }));
        true
    }

    fn editing(&self, cx: &mut Context<Self>) -> bool {
        let Some(window) = self.window else { return false };
        let front = self.in_front();
        window.update(cx, |_, window, cx| {
            match editor_focus(window, cx) {
                EditorFocus::Composing => true,
                EditorFocus::Floor | EditorFocus::Control => false,
                _ => front || window.is_window_active(),
            }
        }).unwrap_or(true)
    }

    fn poll_edge(&mut self, at: Option<(i32, i32)>, refresh: bool, cx: &mut Context<Self>) -> bool {
        let Some(auto) = self.auto() else { return false };
        if !self.is_open() || self.window.is_none() || !self.panel.as_ref().is_some_and(Panel::alive) {
            self.stop_reveal();
            return false;
        }
        match (auto.owner)(refresh) {
            EdgeOwner::Active => {}
            EdgeOwner::Paused => {
                self.cancel_edge_drag(cx);
                if let Some(auto) = self.auto_mut() {
                    auto.cancel();
                }
                return true;
            }
            EdgeOwner::Replaced => {
                self.close(cx);
                return false;
            }
        }
        if self.dragging_edge() {
            self.edge_interaction();
            return true;
        }
        let tucked = auto.tucked.get();
        if refresh && (tucked || auto.layout.is_none()) {
            self.refresh_region(cx);
        }
        let Some(auto) = self.auto() else { return false };
        let idle = (tucked || (!self.held_open && !auto.layers.is_open()))
            && !cx.has_active_drag() && !DragOut::is_on(cx) && !left_button_down();
        if !tucked && (!idle || !auto.layout.is_some_and(|(region, _)| region.wants_change(false, at))
            || self.editing(cx))
        {
            self.edge_interaction();
            return true;
        }
        let motion = Theme::of(cx).motion;
        let delay = if tucked { motion.fast } else { motion.hold };
        let now = cx.background_executor().now();
        let Some(auto) = self.auto_mut() else { return false };
        let Some(change) = auto.after_wait(at.filter(|_| idle), now, delay) else { return true };
        if tucked && !refresh {
            self.refresh_region(cx);
        }
        if let Some(panel) = &self.panel && change.tucked.strong_count() != 0 {
            change.queue(panel);
        }
        true
    }

    fn refresh_region(&mut self, cx: &mut Context<Self>) {
        let before = self.edge_bounds();
        self.aim_edge();
        if self.edge_bounds().is_some_and(|bounds| Some(bounds) != before) {
            if !self.edge_tucked() {
                self.put_edge(cx);
            }
            self.report(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use app_kit::{Spec, install};
    use app_shell_core::{place::Edge, popup::{Anchor, EdgeBar, EdgeDrag, WindowStyle}};
    use gpui::{AnyElement, App, IntoElement, TestAppContext, Window, div, size};

    use super::*;
    use crate::{PopupDeed, PopupHost, PopupSpec, Stays, popup::Looked};

    const BAR: EdgeRegion = EdgeRegion {
        frame: Rect::new(-600, 800, 300, 60),
        trigger: Rect::new(-600, 854, 300, 6),
    };
    const OUT: Option<(i32, i32)> = Some((30, 880));
    const EDGE: Option<(i32, i32)> = Some((-450, 859));

    #[test]
    fn queued_moves_recheck_the_pointer_and_keep_the_expanded_frame() {
        let mut auto = AutoHide::new(|_| EdgeOwner::Active);
        auto.layout(Some(("A", BAR, 1.5)));
        auto.change(false).unwrap().apply(EDGE, false, |_, _| panic!("pointer returned"));
        auto.change(false).unwrap().apply(OUT, true, |_, _| panic!("dragging"));
        let mut calls = Vec::new();
        let mut show = |visible, frame| {
            calls.push((visible, frame));
            visible
        };
        auto.change(false).unwrap().apply(OUT, false, &mut show);
        auto.change(false).unwrap().apply(OUT, false, |_, _| panic!("left after triggering"));
        auto.change(false).unwrap().apply(EDGE, false, &mut show);
        auto.change(false).unwrap().apply(OUT, false, &mut show);
        auto.change(true).unwrap().apply(OUT, false, &mut show);
        assert_eq!(calls, [(false, BAR.frame), (true, BAR.frame), (false, BAR.frame), (true, BAR.frame)]);
    }

    #[test]
    fn a_thinner_bar_rejects_a_pending_hide_and_only_wakes_inside_the_new_strip() {
        let screen = Rect::new(-1000, 0, 1000, 900);
        let bar = EdgeBar { side: Edge::Bottom, thickness: 40, length: Some(200) };
        let mut auto = AutoHide::new(|_| EdgeOwner::Active);
        let region = EdgeRegion::new(bar, screen, screen, 1.0).unwrap();
        auto.layout(Some(("A", region, 1.0)));
        let pending = auto.change(false).unwrap();
        let pull = EdgeDrag::new(bar, (-500, 858), screen, 1.0, Some(screen)).unwrap();
        let bar = EdgeBar { thickness: pull.thickness((-500, 896)), ..bar };
        let resized = EdgeRegion::new(bar, screen, screen, 1.0).unwrap();
        auto.layout(Some(("A", resized, 1.0)));
        pending.apply(OUT, false, |_, _| panic!("obsolete hide"));
        auto.change(false).unwrap().apply(OUT, false, |visible, _| visible);
        auto.change(false).unwrap().apply(Some((-500, 894)), false, |_, _| panic!("old trigger"));
        auto.change(false).unwrap().apply(Some((-500, 897)), false, |visible, frame| {
            assert_eq!(frame, Rect::new(-600, 896, 200, 2));
            visible
        });
        assert!(!auto.tucked.get());
    }

    #[test]
    fn cancelled_reveals_cannot_resurrect_a_window_or_run_on_the_next_display() {
        let owner = Rc::new(Cell::new(EdgeOwner::Active));
        let live = owner.clone();
        let mut auto = AutoHide::new(move |_| live.get());
        auto.layout(Some(("A", BAR, 1.5)));
        auto.change(false).unwrap().apply(OUT, false, |visible, _| visible);
        let old = auto.change(false).unwrap();
        auto.cancel();
        old.apply(EDGE, false, |_, _| panic!("hidden by the user"));
        let old = auto.change(false).unwrap();
        auto.layout(None);
        auto.layout(Some(("B", BAR, 1.0)));
        old.apply(EDGE, false, |_, _| panic!("changed display"));
        for state in [EdgeOwner::Paused, EdgeOwner::Replaced] {
            let old = auto.change(false).unwrap();
            owner.set(state);
            old.apply(EDGE, false, |_, _| panic!("owner changed"));
        }
        owner.set(EdgeOwner::Active);
        let old = auto.change(false).unwrap();
        drop(auto);
        old.apply(EDGE, false, |_, _| panic!("window removed"));
    }

    #[derive(Default)]
    pub(super) struct Host(RefCell<Vec<PopupDeed>>);

    impl PopupHost for Host {
        fn content(&self, _: &mut Window, _: &mut App) -> AnyElement {
            div().into_any_element()
        }

        fn told(&self, deed: PopupDeed, _: &mut Window, _: &mut App) {
            self.0.borrow_mut().push(deed);
        }
    }

    #[gpui::test]
    fn tucking_keeps_the_same_instance_and_does_not_repeat_the_open_receipt(cx: &mut TestAppContext) {
        let host = Rc::new(Host::default());
        let popup = cx.update(|cx| {
            install(Theme::new(&Spec::default()), cx);
            let spec = PopupSpec {
                name: "bar".into(), size: size(200.0, 40.0), anchor: Anchor::Center,
                pinned: None, keep: None, stays: Stays::UntilClosed,
            };
            let bar = EdgeBar { side: Edge::Bottom, thickness: 40, length: Some(200) };
            cx.new(|cx| Popup::seeing(Rc::new(Looked::default), spec, host.clone(), cx)
                .managed(WindowStyle::default(), false)
                .on_edge(bar, false)
                .auto_hide_edge(|_| EdgeOwner::Active))
        });
        cx.update(|cx| popup.update(cx, Popup::open));
        cx.run_until_parked();
        let window = cx.windows()[0];
        cx.update(|cx| popup.update(cx, |popup, cx| {
            let auto = popup.auto_mut().unwrap();
            auto.layout(Some(("A", BAR, 1.5)));
            auto.change(false).unwrap().apply(OUT, false, |visible, _| visible);
            popup.settle_edge(cx);
            assert!(popup.edge_tucked() && popup.is_open());
            assert_eq!(popup.bounds(), Some(Rect::new(-600, 800, 200, 40)));
            popup.auto().unwrap().change(false).unwrap().apply(EDGE, false, |visible, _| visible);
            assert!(!popup.edge_tucked());
            popup.auto().unwrap().change(false).unwrap().apply(OUT, false, |visible, _| visible);
            popup.press(cx);
            assert!(popup.is_open());
        }));
        cx.run_until_parked();
        assert_eq!(cx.windows(), [window]);
        assert_eq!(*host.0.borrow(), [PopupDeed::Seen(true)]);
        cx.update(|cx| popup.update(cx, Popup::close));
        cx.run_until_parked();
        assert_eq!(*host.0.borrow(), [PopupDeed::Seen(true), PopupDeed::Seen(false)]);
    }
}
