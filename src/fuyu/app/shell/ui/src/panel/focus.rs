use app_kit::input::{EditorFocus, editor_focus};
use gpui::{
    App, Context, Div, EntityId, FocusHandle, HitboxBehavior, InteractiveElement, MouseButton, ScrollHandle,
    SharedString, Subscription, WeakEntity, WeakFocusHandle, Window,
};

use super::{Card, Island, Panel, Standing, protect};

struct PageFocus {
    area: FocusHandle,
    pending: Option<Pending>,
    _activation: Subscription,
}

struct Pending {
    target: WeakFocusHandle,
    control: Option<WeakFocusHandle>,
    paged: bool,
}

impl Pending {
    fn can_return(&self) -> bool {
        self.control.is_none() || self.paged
    }

    fn follows(&mut self, window: &Window, cx: &App) -> bool {
        let Some(current) = window.focused(cx) else { return false };
        match editor_focus(window, cx) {
            EditorFocus::Floor if self.can_return() => {
                self.control = None;
                self.paged = false;
                true
            }
            EditorFocus::Control => {
                let first = self.control.get_or_insert_with(|| current.downgrade());
                first == &current
            }
            _ => false,
        }
    }
}

impl PageFocus {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            area: cx.focus_handle(),
            pending: None,
            _activation: cx.observe_window_activation(window, |state, _, _| state.pending = None),
        }
    }

    fn pause(&mut self, card: &Card<'_>, window: &Window, cx: &mut Context<Self>) {
        let Some(target) = window.focused(cx) else { return };
        self.pending = Some(Pending {
            target: target.downgrade(),
            control: None,
            paged: false,
        });
        let banner = &card.notice.banner;
        let (plugin, id) = (banner.plugin.clone(), banner.id.clone());
        let (revision, serial) = (banner.revision, card.scroll.serial);
        cx.defer_in(window, move |state, window, cx| {
            if window.focused(cx).is_none() || editor_focus(window, cx) != EditorFocus::Floor {
                state.pending = None;
                return;
            }
            cx.defer_in(window, move |state, window, cx| {
                let measured = window.root::<Island>().flatten().is_some_and(|root| {
                    root.read(cx).matches_banner(&plugin, &id, revision, serial)
                });
                if !measured {
                    state.pending = None;
                }
            });
        });
    }

    fn watch_reading(panel: Div, state: WeakEntity<Self>, scroll: ScrollHandle) -> Div {
        let released = move |window: &mut Window, cx: &mut App| {
            let Some(button) = window.focused(cx) else { return };
            if editor_focus(window, cx) != EditorFocus::Control {
                return;
            }
            let top = scroll.offset().y;
            let (state, scroll) = (state.clone(), scroll.clone());
            window.defer(cx, move |window, cx| {
                if scroll.offset().y < top && button.is_focused(window) {
                    drop(state.update(cx, |state, cx| {
                        if let Some(pending) = &mut state.pending && pending.follows(window, cx) {
                            pending.paged = true;
                        }
                    }));
                }
            });
        };
        let mouse = released.clone();
        panel
            .capture_any_mouse_up(move |event, window, cx| {
                if event.button == MouseButton::Left {
                    mouse(window, cx);
                }
            })
            .capture_key_up(move |event, window, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    released(window, cx);
                }
            })
    }

    fn restore(&mut self, owner: EntityId, page: &SharedString, window: &mut Window, cx: &mut App) {
        let Some(mut pending) = self.pending.take() else { return };
        let Some(root) = window.root::<Island>().flatten() else { return };
        let island = root.read(cx);
        if root.entity_id() != owner
            || !island.is_open()
            || island.is_hidden()
            || island.active_page() != Some(page)
            || island.scroll.children_count() == 0
            || (!window.is_window_active() && (island.has_panel() || island.relay.is_some()))
            || window.has_active_prompt()
            || !pending.follows(window, cx)
            || !pending.can_return()
        {
            return;
        }
        if let Some(target) = pending.target.upgrade()
            && target.is_rendered(window)
            && self.area.contains(&target, window)
        {
            window.focus(&target, cx);
        }
    }
}

impl Panel<'_> {
    pub(super) fn page_focus(
        &self,
        panel: Div,
        alone: bool,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) -> (Div, FocusHandle) {
        let owner = cx.entity_id();
        let (plugin, key) = self.active
            .map(|page| (page.plugin.clone(), page.key.clone()))
            .unwrap_or_default();
        let state = window.with_id(("page-focus", owner), |window| {
            window.with_id(plugin, |window| window.use_keyed_state(key.clone(), cx, PageFocus::new))
        });
        let area = state.read(cx).area.clone();
        let protect = protect(cx.weak_entity(), |rows| &rows[1..]);
        let panel = state.update(cx, |state, cx| {
            if self.scroll.children_count() == 0
                || self.active.is_none_or(|page| page.standing != Standing::Ready)
                || self.card.as_ref().is_some_and(|card| card.asking.is_some())
            {
                state.pending = None;
                return panel;
            }
            if alone && area.contains_focused(window, cx) && let Some(card) = &self.card {
                state.pause(card, window, cx);
            } else if let Some(pending) = &mut state.pending && !pending.follows(window, cx) {
                state.pending = None;
            }
            let Some(pending) = &state.pending else { return panel };
            if !alone && !pending.can_return() {
                state.pending = None;
            } else if alone && let Some(card) = self.card.as_ref().filter(|card| card.has_more) {
                return PageFocus::watch_reading(panel, cx.weak_entity(), card.scroll.handle.clone());
            }
            panel
        });
        if state.read(cx).pending.is_none() {
            return (panel.on_children_prepainted(protect), area);
        }
        let state = state.downgrade();
        let panel = panel.on_children_prepainted(move |rows, window, cx| {
            if let Some(content) = rows.last() {
                let visible = content.intersect(&window.content_mask().bounds);
                let layer = window.insert_hitbox(visible, HitboxBehavior::Normal);
                let (state, key) = (state.clone(), key.clone());
                window.defer(cx, move |window, cx| {
                    drop(state.update(cx, |state, cx| {
                        if !layer.is_hovered_at(visible.center(), window) {
                            state.pending = None;
                        } else if !alone {
                            state.restore(owner, &key, window, cx);
                        }
                    }));
                });
            }
            protect(rows, window, cx);
        });
        (panel, area)
    }
}
