use std::{cell::Cell, rc::{Rc, Weak}};

use app_kit::{DragOut, Theme};
use app_shell_core::{place::{Edge, Rect}, popup::{EdgeDrag, EdgeOwner}};
use app_shell_native::{Screen, cursor, left_button_down, screens};
use gpui::{AnyWindowHandle, Context, Task, Window};

use super::{Popup, look::rect};

pub(super) struct Resize {
    pub(super) owner: Rc<dyn Fn(bool) -> EdgeOwner>,
    chosen: Option<u32>,
    drag: Option<Drag>,
    pending: Option<Rc<Cell<Rect>>>,
}

struct Drag {
    pull: EdgeDrag,
    screen: Rc<Screen>,
    preview: u32,
    _watch: Task<()>,
}

impl Resize {
    pub(super) fn thickness(&self) -> Option<u32> {
        self.drag.as_ref().map(|drag| drag.preview).or(self.chosen)
    }

    fn queue(&mut self, frame: Rect) -> Option<Weak<Cell<Rect>>> {
        let latest = self.pending.get_or_insert_with(|| Rc::new(Cell::new(frame)));
        latest.set(frame);
        (Rc::weak_count(latest) == 0).then(|| Rc::downgrade(latest))
    }
}

impl Popup {
    pub fn resizable_edge(mut self, owner: impl Fn(bool) -> EdgeOwner + 'static) -> Self {
        if let Some(edge) = &mut self.edge {
            edge.resize = Some(Resize { owner: Rc::new(owner), chosen: None, drag: None, pending: None });
        }
        self
    }

    pub(super) fn edge_handle(&self) -> Option<Edge> {
        let edge = self.edge.as_ref()?;
        edge.resize.as_ref().map(|_| edge.current().side)
    }

    pub(super) fn edge_resize(&self) -> Option<&Resize> {
        self.edge.as_ref()?.resize.as_ref()
    }

    pub(super) fn dragging_edge(&self) -> bool {
        self.edge_resize().is_some_and(|resize| resize.drag.is_some())
    }

    pub(super) fn owns_edge_drag(&self, window: &Window) -> bool {
        self.dragging_edge() && self.window.map(AnyWindowHandle::from) == Some(window.window_handle())
    }

    pub(super) fn stop_edge_drag(&mut self) {
        if let Some(resize) = self.edge.as_mut().and_then(|edge| edge.resize.as_mut()) {
            resize.drag = None;
            resize.pending = None;
        }
    }

    pub(super) fn cancel_edge_drag(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.dragging_edge() {
            return false;
        }
        self.realign(cx);
        true
    }

    pub(super) fn put_edge(&mut self, cx: &mut Context<Self>) {
        let Some(resize) = self.edge.as_mut().and_then(|edge| edge.resize.as_mut()) else {
            return self.put(cx);
        };
        let (Some(panel), Some(frame)) = (&self.panel, self.at) else { return };
        let Some(queued) = resize.queue(frame) else { return };
        let owner = Rc::clone(&resize.owner);
        let preview = resize.drag.is_some();
        panel.soon(move |panel| {
            if let Some(latest) = queued.upgrade() && panel.alive()
                && (!preview || owner(false) == EdgeOwner::Active)
            {
                Self::fit_panel(panel, latest.get());
            }
        });
    }

    fn accepts_edge_drag(&self, confirm: bool, cx: &mut Context<Self>) -> bool {
        self.is_open() && self.window.is_some() && self.showing.is_none()
            && !self.through() && !self.edge_tucked()
            && !cx.has_active_drag() && !DragOut::is_on(cx)
            && self.panel.as_ref().is_none_or(|panel| panel.alive() && panel.visible())
            && self.edge_resize().is_some_and(|resize| (resize.owner)(confirm) == EdgeOwner::Active)
    }

    pub(super) fn press_edge(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        if self.window.map(AnyWindowHandle::from) != Some(window.window_handle())
            || self.dragging_edge()
            || !self.accepts_edge_drag(true, cx)
            || self.edge_layers().is_some_and(|layers| layers.is_open())
        {
            return false;
        }
        let Some(from) = cursor() else { return false };
        self.begin_edge_drag((from.x, from.y), &screens(), cx)
    }

    fn begin_edge_drag(&mut self, from: (i32, i32), screens: &[Screen], cx: &mut Context<Self>) -> bool {
        let Some(edge) = &mut self.edge else { return false };
        let Some(screen) = edge.target(screens) else { return false };
        let Some(work) = screen.area.overlap(&screen.work) else { return false };
        let bar = edge.current();
        let safe = edge.auto.is_some().then(|| rect(screen.area));
        let Some(pull) = EdgeDrag::new(bar, from, rect(work), screen.scale, safe) else { return false };
        let Some(resize) = &mut edge.resize else { return false };
        let interval = Theme::of(cx).motion.frame;
        let watch = cx.spawn(async move |popup, cx| {
            loop {
                cx.background_executor().timer(interval).await;
                let more = popup.update(cx, |popup, cx| {
                    popup.follow_edge(!left_button_down(), cx);
                    popup.dragging_edge()
                });
                if !more.unwrap_or(false) {
                    break;
                }
            }
        });
        resize.pending = None;
        resize.drag = Some(Drag { pull, screen: Rc::new(screen.clone()), preview: bar.thickness, _watch: watch });
        self.settling = None;
        self.edge_interaction();
        true
    }

    pub(super) fn follow_edge(&mut self, released: bool, cx: &mut Context<Self>) -> bool {
        if !self.dragging_edge() {
            return false;
        }
        let Some(at) = cursor().filter(|_| self.accepts_edge_drag(released, cx)) else {
            return self.cancel_edge_drag(cx);
        };
        if released {
            self.release_edge((at.x, at.y), &screens(), cx);
        } else {
            self.preview_edge((at.x, at.y), cx);
        }
        true
    }

    fn preview_edge(&mut self, at: (i32, i32), cx: &mut Context<Self>) {
        let Some(resize) = self.edge.as_mut().and_then(|edge| edge.resize.as_mut()) else { return };
        let Some(drag) = &mut resize.drag else { return };
        let next = drag.pull.thickness(at);
        if drag.preview == next {
            return;
        }
        drag.preview = next;
        let screen = Rc::clone(&drag.screen);
        self.aim_edge_on(&screen);
        self.put_edge(cx);
    }

    fn release_edge(&mut self, at: (i32, i32), screens: &[Screen], cx: &mut Context<Self>) {
        let Some(edge) = &mut self.edge else { return };
        let target = edge.target(screens);
        let Some(resize) = &mut edge.resize else { return };
        let Some(drag) = &resize.drag else { return };
        if target == Some(drag.screen.as_ref()) {
            resize.chosen = Some(drag.pull.thickness(at));
        }
        self.realign_among(screens, cx);
        if self.at.is_some() && (self.auto_hides() || self.frame() == self.at) {
            self.report(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use app_kit::{Spec, install};
    use app_shell_core::popup::{Anchor, EdgeBar, WindowStyle};
    use app_shell_native::Pixels;
    use gpui::{AnyElement, App, AppContext, Entity, IntoElement, TestAppContext, div, size};

    use super::*;
    use crate::{PopupDeed, PopupHost, PopupSpec, Stays, popup::Looked};

    #[derive(Default)]
    struct Host(Cell<Option<Rect>>);

    impl PopupHost for Host {
        fn content(&self, _: &mut Window, _: &mut App) -> AnyElement {
            div().into_any_element()
        }

        fn told(&self, _: PopupDeed, _: &mut Window, _: &mut App) {}

        fn changed(&self, frame: Rect, _: bool, _: &mut App) {
            self.0.set(Some(frame));
        }
    }

    fn screen() -> Screen {
        let area = Pixels::new(-1600, -100, 1500, 900);
        Screen { id: "left".into(), area, work: area, scale: 1.5, primary: true, notch: None }
    }

    fn instance(host: Rc<Host>, owner: Rc<Cell<EdgeOwner>>, auto: bool, cx: &mut TestAppContext) -> Entity<Popup> {
        let popup = cx.update(|cx| {
            let spec = PopupSpec {
                name: "bar".into(), size: size(40.0, 200.0), anchor: Anchor::Center,
                pinned: None, keep: None, stays: Stays::UntilClosed,
            };
            let bar = EdgeBar { side: Edge::Right, thickness: 40, length: Some(200) };
            cx.new(|cx| {
                let check = owner.clone();
                let popup = Popup::seeing(Rc::new(Looked::default), spec, host, cx)
                    .managed(WindowStyle::default(), false)
                    .on_edge(bar, false)
                    .resizable_edge(move |_| check.get());
                if auto { popup.auto_hide_edge(move |_| owner.get()) } else { popup }
            })
        });
        cx.update(|cx| popup.update(cx, Popup::open));
        cx.run_until_parked();
        popup
    }

    #[gpui::test]
    fn release_reports_the_final_size_only_to_this_instance_and_survives_hiding(cx: &mut TestAppContext) {
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let host = Rc::new(Host::default());
        let owner = Rc::new(Cell::new(EdgeOwner::Active));
        let first = instance(host.clone(), owner.clone(), true, cx);
        let second = instance(Rc::default(), owner.clone(), true, cx);
        let above = Pixels::new(-1600, -1000, 1500, 900);
        let screens = [
            screen(),
            Screen { id: "above".into(), area: above, work: above, scale: 1.0, primary: false, notch: None },
        ];
        let resized = Rect::new(-223, 200, 80, 200);
        cx.update(|cx| first.update(cx, |popup, cx| {
            assert!(popup.begin_edge_drag((-162, 300), &screens, cx));
            popup.preview_edge((-192, 300), cx);
            assert_eq!(popup.bounds().unwrap().width, 60);
            popup.settle_edge(cx);
            popup.release_edge((-222, -900), &screens, cx);
            assert!(!popup.dragging_edge());
            assert_eq!(popup.bounds(), Some(resized));
            popup.move_resize(Rect::new(0, 0, 300, 300), cx);
            assert_eq!(popup.bounds(), Some(resized));
        }));
        cx.run_until_parked();
        assert_eq!(host.0.get(), Some(resized));
        cx.update(|cx| second.update(cx, |popup, cx| {
            popup.realign_among(&screens, cx);
            assert_eq!(popup.bounds().unwrap().width, 40);
        }));
        cx.update(|cx| first.update(cx, |popup, cx| {
            let mut tiny = screen();
            tiny.work = Pixels::new(-160, -100, 60, 900);
            popup.realign_among(&[tiny], cx);
            assert_eq!(popup.bounds().unwrap().width, 38);
            popup.close(cx);
            popup.open(cx);
            popup.realign_among(&screens, cx);
            assert_eq!(popup.bounds(), Some(resized));
        }));
        cx.update(|cx| first.update(cx, Popup::close));
        drop(first);
        let fresh = instance(Rc::default(), owner, true, cx);
        cx.update(|cx| fresh.update(cx, |popup, cx| {
            popup.realign_among(&screens, cx);
            assert_eq!(popup.bounds().unwrap().width, 40);
        }));
    }

    #[gpui::test]
    fn a_cancelled_or_invalid_drag_cannot_resize_the_next_window(cx: &mut TestAppContext) {
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let owner = Rc::new(Cell::new(EdgeOwner::Active));
        let popup = instance(Rc::default(), owner.clone(), false, cx);
        let screens = [screen()];
        cx.update(|cx| popup.update(cx, |popup, cx| {
            let start = |popup: &mut Popup, cx: &mut Context<Popup>| {
                assert!(popup.begin_edge_drag((-159, 300), &screens, cx));
                popup.preview_edge((-219, 300), cx);
                assert_eq!(popup.at.unwrap().width, 120);
            };
            start(popup, cx);
            let frame = popup.at.unwrap();
            let resize = popup.edge.as_mut().unwrap().resize.as_mut().unwrap();
            let waiting = resize.queue(frame).unwrap();
            let latest = Rect::new(-250, 200, 150, 300);
            assert!(resize.queue(latest).is_none());
            assert_eq!(waiting.upgrade().unwrap().get(), latest);
            assert!(popup.cancel_edge_drag(cx));
            assert!(waiting.upgrade().is_none());
            assert!(popup.is_open());
            start(popup, cx);
            let mut changed = screen();
            changed.scale = 1.0;
            popup.release_edge((-700, 300), &[changed], cx);
            assert_eq!(popup.at.unwrap().width, 40);
            start(popup, cx);
            popup.release_edge((-700, 300), &[], cx);
            assert!(!popup.dragging_edge() && popup.at.is_none());
            for state in [EdgeOwner::Paused, EdgeOwner::Replaced] {
                start(popup, cx);
                owner.set(state);
                popup.follow_edge(true, cx);
                assert!(!popup.dragging_edge());
                owner.set(EdgeOwner::Active);
            }
            start(popup, cx);
            popup.close(cx);
            assert!(!popup.dragging_edge());
            popup.open(cx);
            assert!(!popup.follow_edge(true, cx));
            popup.realign_among(&screens, cx);
            assert_eq!(popup.at.unwrap().width, 60);
        }));
    }
}
