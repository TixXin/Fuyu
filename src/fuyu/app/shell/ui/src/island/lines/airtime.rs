use app_shell_core::bar::line::Line;
use gpui::{
    AnyElement, AnyWindowHandle, Context, EntityId, IntoElement, SharedString, Styled, Subscription,
    WeakEntity, Window, canvas,
};

use super::{Face, Island, LineEntry};

#[derive(Clone, PartialEq)]
pub(super) struct Showing {
    pub(super) key: SharedString,
    plugin: SharedString,
    revision: u64,
    window: AnyWindowHandle,
    mount: EntityId,
}

impl Showing {
    pub(super) fn matches(&self, line: &Line) -> bool {
        self.key == line.key.as_str()
            && self.plugin == line.plugin.as_str()
            && self.revision == line.revision
    }

    fn same(&self, entry: &LineEntry) -> bool {
        self.plugin == entry.plugin && self.key == entry.key && self.revision == entry.revision
    }
}

struct Mount {
    visible: bool,
    _visibility: Subscription,
}

impl Mount {
    fn new(owner: WeakEntity<Island>, native: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let id = cx.entity_id();
        let released = owner.clone();
        cx.on_release(move |_, cx| {
            cx.defer(move |cx| {
                drop(released.update(cx, |island, cx| island.stop_airtime(id, cx)));
            });
        }).detach();
        let visibility = cx.observe_window_visibility(window, move |mount, visible, window, cx| {
            mount.visible = visible.is_visible();
            let owner = owner.clone();
            window.defer(cx, move |window, cx| {
                drop(owner.update(cx, |island, cx| {
                    if island.window.get() != Some(window.window_handle()) {
                        return;
                    }
                    if visible.is_visible() {
                        cx.notify();
                    } else {
                        island.stop_airtime(id, cx);
                    }
                }));
            });
        });
        Self {
            visible: !native || window.is_visible(),
            _visibility: visibility,
        }
    }
}

impl Island {
    fn stop_airtime(&mut self, id: EntityId, cx: &mut Context<Self>) {
        if self.lines.airtime.as_ref().is_some_and(|shown| shown.mount == id) {
            self.lines.airtime = None;
            self.turn_lines(cx);
        }
    }

    fn can_show_line(&self, window: AnyWindowHandle) -> bool {
        self.picture.is_none()
            && !self.is_hidden()
            && self.window.get() == Some(window)
            && self.relay != Some(window)
            && !self.waiting_for_mount()
            && self.face == Face::Bar
            && self.wanted_face() == Face::Bar
            && !self.shows_column()
            && !self.flashing()
            && self.lines.preview.is_none()
            && !self.lines.retired
            && self.lines.opacity as f32 > 0.0
            && (self.lines.notch.is_some() || self.plan.line > 0.0)
    }

    pub(super) fn still_showing(&self, shown: &Showing) -> bool {
        self.can_show_line(shown.window)
            && self.seat().map_or(self.relay.is_none(), |seat| seat.panel.alive() && seat.panel.visible())
            && self.lines.drawn.as_ref().is_some_and(|entry| shown.same(entry))
            && self.lines.front().is_some_and(|front| shown.same(front))
            && self.live.borrow().line_mount == Some(shown.mount)
    }

    pub(super) fn airtime_marker(
        &self,
        entry: &LineEntry,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let here = window.window_handle();
        let front = self.lines.front()?;
        if !self.can_show_line(here) || !app_kit::lively(cx)
            || entry.key.starts_with("notice ")
            || front.key != entry.key || front.plugin != entry.plugin || front.revision != entry.revision
        {
            return None;
        }
        let key = entry.key.clone();
        let plugin = entry.plugin.clone();
        let revision = entry.revision;
        let live = self.live.clone();
        let native = self.has_panel();
        let owner = cx.weak_entity();
        let previous = self.lines.airtime.clone();
        Some(canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let clip = window.content_mask().bounds.intersect(&window.fully_visible_bounds());
                if window.window_handle() != here || !app_kit::lively(cx) || !live.borrow().bar
                    || bounds.intersect(&clip).is_empty()
                {
                    return;
                }
                let mount = window.use_keyed_state(("line-airtime", revision), cx, |window, cx| {
                    Mount::new(owner.clone(), native, window, cx)
                });
                if !mount.read(cx).visible {
                    return;
                }
                let shown = Showing { key, plugin, revision, window: here, mount: mount.entity_id() };
                live.borrow_mut().line_mount = Some(shown.mount);
                if previous.as_ref() == Some(&shown) {
                    return;
                }
                window.defer(cx, move |window, cx| {
                    drop(owner.update(cx, |island, cx| {
                        if island.lines.airtime.as_ref() == Some(&shown)
                            || !island.still_showing(&shown)
                            || island.has_panel() && !window.is_visible()
                            || !island.painted(window).is_some_and(|frame| frame.bar)
                        {
                            return;
                        }
                        island.lines.airtime = Some(shown);
                        island.turn_lines(cx);
                    }));
                });
            },
        ).absolute().top_0().left_0().size_full().into_any_element())
    }
}
