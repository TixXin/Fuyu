use std::{collections::HashMap, rc::{Rc, Weak}};

use app_shell_core::{
    bar::items::Zone,
    place::{Edge, Notch, Rect, starts_drag},
};
use gpui::{
    AnyWindowHandle, App, Context, FocusHandle, MouseButton, MouseMoveEvent, Pixels, Point, SharedString,
    Subscription, WeakEntity, Window,
};

use super::{Face, Island, now, more::Rows, notices::{PauseFrame, QUIET}};
use crate::{TrailEntry, TrailId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Binding {
    id: TrailId,
    plugin: SharedString,
    page: Option<SharedString>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrailTarget {
    key: SharedString,
    binding: Binding,
}

impl TrailTarget {
    pub fn id(&self) -> &TrailId {
        &self.binding.id
    }

    pub fn key(&self) -> &SharedString {
        &self.key
    }

    pub fn plugin(&self) -> &SharedString {
        &self.binding.plugin
    }

    pub fn page(&self) -> Option<&SharedString> {
        self.binding.page.as_ref()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TrailRoute {
    Legacy,
    Bound(TrailTarget),
    Rejected,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Slot {
    Bar(Zone, usize),
    Column(usize),
    More(usize),
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Drawn {
    pub(crate) key: SharedString,
    pub(crate) plugin: SharedString,
    pub(crate) page: Option<SharedString>,
    pub(crate) slot: Slot,
    pub(crate) route: TrailRoute,
    pause: Option<PauseFrame>,
}

impl Drawn {
    pub(super) fn in_more(&self) -> bool {
        matches!(self.slot, Slot::More(_))
    }

    pub(crate) fn same_item(&self, entry: &TrailEntry) -> bool {
        self.key == entry.key && self.plugin == entry.plugin
    }

    pub(crate) fn local(&self) -> bool {
        self.key == QUIET && self.plugin == "fuyu" && self.page.is_none()
    }

    pub(super) fn manual_pause(&self) -> Option<bool> {
        self.pause.as_ref().map(|frame| frame.manual)
    }
}

#[derive(Clone, Default)]
pub(crate) struct Bindings {
    routes: Rc<HashMap<SharedString, TrailRoute>>,
    pause: Option<PauseFrame>,
}

impl Bindings {
    pub(super) fn same_data(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.routes, &other.routes) && self.pause == other.pause
    }

    fn route(&self, entry: &TrailEntry) -> TrailRoute {
        match self.routes.get(&entry.key) {
            Some(TrailRoute::Legacy) => TrailRoute::Legacy,
            Some(TrailRoute::Bound(target))
                if *target.plugin() == entry.plugin && target.page() == entry.page.as_ref() =>
            {
                TrailRoute::Bound(target.clone())
            }
            _ => TrailRoute::Rejected,
        }
    }

    pub(crate) fn drawn(&self, entry: &TrailEntry, slot: Slot) -> Drawn {
        let mut drawn = Drawn {
            key: entry.key.clone(),
            plugin: entry.plugin.clone(),
            page: entry.page.clone(),
            slot,
            route: self.route(entry),
            pause: None,
        };
        if drawn.local() {
            drawn.pause = self.pause.as_ref().map(|frame| frame.draw(slot));
        }
        drawn
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Press {
    Mouse,
    Enter,
    Space,
}

#[derive(PartialEq)]
struct Surface {
    window: AnyWindowHandle,
    scale: f32,
    area: Rect,
    edge: Option<Edge>,
    notch: Option<Notch>,
    face: Face,
}

struct Held {
    source: Press,
    start: Option<Point<Pixels>>,
    surface: Surface,
    target: Drawn,
    focus: Option<FocusHandle>,
    watch: Vec<Subscription>,
}

#[derive(Default)]
pub(crate) struct TrailInput {
    held: Option<Held>,
    pub(crate) mouse: bool,
    pub(super) more: Weak<Rows>,
    pub(super) more_focus: Option<super::more::ReturnFocus>,
}

impl Island {
    pub fn set_trail(&mut self, trail: Vec<TrailEntry>, cx: &mut Context<Self>) {
        self.replace_trail(trail.into_iter().map(|entry| (entry, None)), cx);
    }

    pub fn set_bound_trail(&mut self, entries: Vec<(TrailEntry, TrailId)>, cx: &mut Context<Self>) {
        self.replace_trail(entries.into_iter().map(|(entry, id)| (entry, Some(id))), cx);
    }

    fn replace_trail(
        &mut self,
        entries: impl ExactSizeIterator<Item = (TrailEntry, Option<TrailId>)>,
        cx: &mut Context<Self>,
    ) {
        let mut trail = Vec::with_capacity(entries.len());
        let mut routes = HashMap::with_capacity(entries.len());
        for (entry, id) in entries {
            if entry.key != QUIET {
                routes.entry(entry.key.clone())
                    .and_modify(|slot| *slot = TrailRoute::Rejected)
                    .or_insert_with(|| match id {
                        Some(id) => TrailRoute::Bound(TrailTarget {
                            key: entry.key.clone(),
                            binding: Binding {
                                id,
                                plugin: entry.plugin.clone(),
                                page: entry.page.clone(),
                            },
                        }),
                        None => TrailRoute::Legacy,
                    });
            }
            trail.push(entry);
        }
        let borrows = self.offer_trail(trail, now(cx));
        self.trail_bindings = Some(Bindings { routes: Rc::new(routes), pause: None });
        self.quiet_button(cx);
        self.recheck_trail();
        if borrows {
            self.turn_lines(cx);
            self.refresh_waits(cx);
        }
        cx.notify();
    }

    pub(super) fn trail_routes(&self) -> Bindings {
        if self.picture.is_some() {
            return Bindings::default();
        }
        let mut bindings = self.trail_bindings.clone().unwrap_or_default();
        bindings.pause = self.pause_frame();
        bindings
    }

    pub fn trail_target(&self, key: &str) -> Option<TrailTarget> {
        match self.trail_route(key) {
            TrailRoute::Bound(target) => Some(target),
            TrailRoute::Legacy | TrailRoute::Rejected => None,
        }
    }

    pub(crate) fn trail_route(&self, key: &str) -> TrailRoute {
        if self.picture.is_some() || key == QUIET {
            return TrailRoute::Rejected;
        }
        let mut current = self.trail.iter().filter(|entry| entry.key == key);
        let Some(entry) = current.next() else {
            return TrailRoute::Rejected;
        };
        if current.next().is_some() {
            return TrailRoute::Rejected;
        }
        self.trail_routes().route(entry)
    }

    fn trail_surface(&self, window: &Window) -> Surface {
        Surface {
            window: window.window_handle(),
            scale: window.scale_factor(),
            area: self.put.window(),
            edge: self.put.stage().attached_edge,
            notch: self.lines.notch(),
            face: self.face,
        }
    }

    fn trail_layer(&self, slot: Slot, window: &Window, cx: &App) -> bool {
        if self.picture.is_some()
            || self.window.get() != Some(window.window_handle())
            || self.relay == Some(window.window_handle())
            || self.is_hidden()
            || self.is_tucked()
            || self.put.is_dragging()
            || self.put.was_dragged()
            || self.resizing()
            || self.resize.menu
            || self.popups.is_open()
            || self.shown.asking.is_some()
            || self.said.is_some()
            || self.files.is_over()
            || self.away.carrying
            || cx.has_active_drag()
        {
            return false;
        }
        match slot {
            Slot::More(_) => self.settings.shows_more && self.accepts_more(window),
            _ => matches!(self.face, Face::Bar | Face::Peek)
                && self.wanted_face() == self.face
                && !self.flashing()
                && !self.covers_bar()
                && self.shows_column() == matches!(slot, Slot::Column(_)),
        }
    }

    fn matches_trail(&self, target: &Drawn) -> bool {
        if target.local() {
            return self.picture.is_none()
                && target.pause.is_some() && target.pause == self.pause_frame()
                && self.trail.iter().any(|entry| target.same_item(entry) && entry.page.is_none());
        }
        match (&target.route, self.trail_route(&target.key)) {
            (TrailRoute::Bound(held), TrailRoute::Bound(now)) => *held == now,
            (TrailRoute::Legacy, TrailRoute::Legacy) => self.trail.iter().any(|entry| {
                target.same_item(entry) && target.page == entry.page
            }),
            _ => false,
        }
    }

    pub(super) fn current_trail(&self, target: &Drawn, window: &Window, cx: &App) -> bool {
        self.trail_layer(target.slot, window, cx)
            && self.matches_trail(target)
            && self.trail_position(target)
            && (!target.local() || self.pause_visible(target.slot, window))
    }

    fn pause_visible(&self, slot: Slot, window: &Window) -> bool {
        !window.has_active_prompt()
            && self.painted(window).is_some_and(|frame| frame.bar || matches!(slot, Slot::More(_)))
    }

    fn press_target(&self, target: &Drawn, window: &Window, cx: &App) -> Option<Drawn> {
        if !self.current_trail(target, window, cx) {
            return None;
        }
        if target.local() {
            if let Slot::More(at) = target.slot {
                let rows = self.peek.item_spots.borrow().input.more.upgrade()?;
                return rows.target(at).cloned();
            }
            if !target.pause.as_ref()?.latest() {
                return None;
            }
        }
        Some(target.clone())
    }

    fn trail_position(&self, target: &Drawn) -> bool {
        let placement = self.settings.bar_items.iter().find(|p| p.id == target.key.as_ref());
        if placement.is_some_and(|p| p.hidden) {
            return false;
        }
        let spots = self.peek.item_spots.borrow();
        match target.slot {
            Slot::More(at) => spots.input.more.upgrade()
                .is_some_and(|rows| rows.target(at) == Some(target)),
            _ => spots.contains(target, placement),
        }
    }

    pub(crate) fn cancel_trail(&self) {
        let mut spots = self.peek.item_spots.borrow_mut();
        spots.input.held = None;
        spots.input.more_focus.take_if(|focus| focus.closing());
    }

    pub(super) fn recheck_trail(&self) {
        let mut spots = self.peek.item_spots.borrow_mut();
        if let Some(held) = &spots.input.held
            && !self.matches_trail(&held.target)
        {
            spots.input.held = None;
        }
    }

    pub(super) fn check_trail_layer(&self, window: &Window, cx: &App) {
        self.check_more_focus(window, cx);
        let cancel = self.peek.item_spots.borrow().input.held.as_ref().is_some_and(|held| {
            held.surface != self.trail_surface(window)
                || !self.trail_layer(held.target.slot, window, cx)
                || (held.target.local() && !self.pause_visible(held.target.slot, window))
                || !self.trail_position(&held.target)
        });
        if cancel {
            self.cancel_trail();
        }
    }

    pub(super) fn trail_moved(&self, event: &MouseMoveEvent) {
        let mut spots = self.peek.item_spots.borrow_mut();
        if let Some(start) = spots.input.held.as_ref().and_then(|held| held.start)
            && (event.pressed_button != Some(MouseButton::Left) || moved(start, event.position))
        {
            spots.input.held = None;
        }
    }

    fn matches_peek_press(&self, target: &Drawn, window: &Window) -> bool {
        if self.face != Face::Peek || !matches!(target.slot, Slot::Bar(..)) {
            return true;
        }
        let Some((owner, key)) = &self.peek.pressed_item else {
            return false;
        };
        *owner == window.window_handle()
            && key == &target.key
            && !matches!(&target.route, TrailRoute::Bound(bound) if !bound.id().interactive())
    }

    pub(crate) fn hold_trail(
        &self,
        target: &Drawn,
        source: Press,
        start: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_trail();
        if source == Press::Mouse {
            self.peek.item_spots.borrow_mut().input.mouse = true;
            if !self.matches_peek_press(target, window) {
                return;
            }
        }
        let Some(target) = self.press_target(target, window, cx) else { return };
        let mut watch = vec![
            cx.observe_window_activation(window, |island, window, _| {
                if !window.is_window_active() {
                    island.cancel_trail();
                }
            }),
            cx.observe_window_display(window, |island, _, _| island.cancel_trail()),
        ];
        if target.local() {
            watch.push(cx.observe_window_visibility(window, |island, visibility, _, _| {
                if !visibility.is_visible() {
                    island.cancel_trail();
                }
            }));
        }
        self.peek.item_spots.borrow_mut().input.held = Some(Held {
            source,
            start,
            surface: self.trail_surface(window),
            target,
            focus: None,
            watch,
        });
        if source != Press::Mouse {
            self.watch_trail_focus(window, cx);
        }
    }

    pub(super) fn watch_trail_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let mut spots = self.peek.item_spots.borrow_mut();
        if let Some(held) = &mut spots.input.held
            && held.surface.window == window.window_handle()
            && let Some(focus) = window.focused(cx)
        {
            held.watch.push(cx.on_blur(&focus, window, |island, _, _| island.cancel_trail()));
            held.focus = Some(focus);
        }
    }

    pub(crate) fn release_trail(
        &mut self,
        target: &Drawn,
        source: Press,
        end: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let held = self.peek.item_spots.borrow_mut().input.held.take();
        if let Some(held) = held
            && held.source == source
            && held.target == *target
            && held.surface == self.trail_surface(window)
            && (source != Press::Mouse || self.matches_peek_press(&held.target, window))
            && held.focus.as_ref().is_none_or(|focus| focus.is_focused(window))
            && !held.start.zip(end).is_some_and(|(start, end)| moved(start, end))
        {
            let keyboard = held.focus.as_ref().filter(|_| source != Press::Mouse);
            self.perform_trail(&held.target, keyboard, window, cx);
        }
    }

    pub(crate) fn trail_pressed(&mut self, drawn: &Drawn, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(target) = self.press_target(drawn, window, cx) {
            self.perform_trail(&target, None, window, cx);
        }
    }
}

pub(crate) fn accessible_press(
    island: WeakEntity<Island>,
    drawn: Drawn,
) -> impl Fn(Option<&gpui::accesskit::ActionData>, &mut Window, &mut App) {
    move |_, window, cx| {
        drop(island.update(cx, |island, cx| {
            island.cancel_trail();
            island.trail_pressed(&drawn, window, cx);
        }));
    }
}

fn moved(start: Point<Pixels>, end: Point<Pixels>) -> bool {
    let spot = |p: Point<Pixels>| (f64::from(p.x), f64::from(p.y));
    starts_drag(spot(start), spot(end))
}

#[cfg(test)]
mod tests {
    use app_kit::{Amount, time_text::Clock};
    use app_shell_core::arbiter::notices::Notices;
    use gpui::TestAppContext;

    use super::{Island, QUIET, TrailRoute};
    use crate::{
        Deed, TrailId, TrailReply,
        tests::{bench, trail},
    };

    #[gpui::test]
    fn only_the_same_continuous_binding_survives_display_updates(cx: &mut TestAppContext) {
        let mut bench = bench(cx);
        bench.ask(|island, _, cx| {
            let id = TrailId::new();
            let mut entry = trail("clock", None);
            entry.plugin = "timer".into();
            island.set_bound_trail(vec![(entry.clone(), id.clone())], cx);
            let held = island.trail_target("clock").unwrap();
            assert_eq!(held.id(), &id);
            assert_eq!(held.key(), &entry.key);
            assert_eq!(held.plugin(), &entry.plugin);
            assert_eq!(held.page(), None);
            assert_eq!(island.host.try_trail(&held, cx), TrailReply::Rejected);

            entry.name = "now".into();
            entry.text = "updated".into();
            entry.time = Some(Clock::Held(500));
            entry.progress = Some(Amount::Value(0.5));
            entry.rank = 4;
            let first = (trail("other", None), TrailId::new());
            island.set_bound_trail(vec![first, (entry.clone(), id)], cx);
            assert_eq!(island.trail_target("clock").as_ref(), Some(&held));

            island.set_bound_trail(vec![(entry.clone(), TrailId::new())], cx);
            let next = island.trail_target("clock").unwrap();
            assert_ne!(held, next);
            island.set_bound_trail(Vec::new(), cx);
            assert_eq!(island.trail_route("clock"), TrailRoute::Rejected);
            assert!(island.bar_originals().is_empty());
            island.set_bound_trail(vec![(entry, TrailId::default())], cx);
            let back = island.trail_target("clock").unwrap();
            assert_ne!(back, held);
            assert_ne!(back, next);
        });
        assert!(!bench.deeds().iter().any(|deed| matches!(deed, Deed::TrailPressed { .. })));
    }

    #[gpui::test]
    fn the_key_owner_and_page_must_still_match(cx: &mut TestAppContext) {
        let mut bench = bench(cx);
        bench.ask(|island, window, cx| {
            let id = TrailId::new();
            let mut entry = trail("item", Some("a"));
            island.set_bound_trail(vec![(entry.clone(), id.clone())], cx);
            let held = island.trail_target("item").unwrap();
            assert_eq!(held.page(), entry.page.as_ref());
            island.trail[0].plugin = "other".into();
            assert_eq!(island.trail_route("item"), TrailRoute::Rejected);
            island.trail[0].plugin = entry.plugin.clone();
            island.trail[0].page = None;
            assert_eq!(island.trail_target("item"), None);

            entry.page = Some("b".into());
            island.set_bound_trail(vec![(entry.clone(), id)], cx);
            assert_ne!(island.trail_target("item").unwrap(), held);
            island.plugin_stopped("item", window, cx);
            assert_eq!(island.trail_route("item"), TrailRoute::Rejected);

            let mut other = entry.clone();
            other.plugin = "other".into();
            let duplicates = vec![(entry.clone(), TrailId::new()), (other, TrailId::new())];
            island.set_bound_trail(duplicates, cx);
            assert_eq!(island.trail_route("item"), TrailRoute::Rejected);
            island.plugin_stopped("item", window, cx);
            assert_eq!(island.trail_route("item"), TrailRoute::Rejected);
            island.set_bound_trail(vec![(entry.clone(), TrailId::new())], cx);
            assert!(island.trail_target("item").is_some());
            island.set_trail(vec![entry], cx);
            assert_eq!(island.trail_route("item"), TrailRoute::Legacy);
            assert_eq!(island.trail_target("item"), None);
        });
    }

    #[gpui::test]
    fn quiet_buttons_and_pictures_never_bind_to_plugin_actions(cx: &mut TestAppContext) {
        let mut bench = bench(cx);
        bench.ask(|island, window, cx| {
            let settings = Notices { quiet_button: true, ..Notices::default() };
            island.configure_notices(settings, Default::default(), window, cx);
            let quiet = (trail(QUIET, None), TrailId::new());
            let item = (trail("clock", None), TrailId::new());
            island.set_bound_trail(vec![quiet, item], cx);
            assert_eq!(island.bar_originals().len(), 2);
            assert_eq!(island.trail_route(QUIET), TrailRoute::Rejected);
            assert!(island.trail_target("clock").is_some());
        });
        bench.cx.update(|_, cx| {
            let picture = Island::picture_of(&bench.island, cx);
            picture.update(cx, |island, cx| {
                assert_eq!(island.trail_route("clock"), TrailRoute::Rejected);
                island.set_bound_trail(vec![(trail("clock", None), TrailId::new())], cx);
                assert_eq!(island.trail_target("clock"), None);
            });
        });
    }
}
