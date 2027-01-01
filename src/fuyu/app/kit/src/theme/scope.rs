use std::{cell::{Cell, RefCell}, rc::Rc};

use gpui::{AnyElement, App, Bounds, Element, ElementId, EntityId, Global, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Point, Subscription, Window};

use super::{Spec, Theme};

type Close = Box<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone, Default)]
pub struct PopupStack(Rc<RefCell<Vec<Close>>>);

impl PopupStack {
    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    pub fn is_open(&self) -> bool {
        !self.0.borrow().is_empty()
    }

    pub fn dismiss(&self, window: &mut Window, cx: &mut App) -> bool {
        let close = self.0.borrow_mut().pop();
        if let Some(close) = close {
            close(window, cx);
            return true;
        }
        false
    }

    pub fn close_all(&self, window: &mut Window, cx: &mut App) {
        while self.dismiss(window, cx) {}
    }
}

pub(crate) fn popups(cx: &App) -> Option<PopupStack> {
    here(cx)?.popups
}

pub fn has_open_popup(cx: &App) -> bool {
    popups(cx).is_some_and(|stack| stack.is_open())
}

pub(crate) fn popup_layer<F: Fn(&mut Window, &mut App) + 'static>(cx: &App, close: F) -> impl Fn() -> bool + use<F> {
    let stack = popups(cx);
    let at = stack.as_ref().map(|stack| {
        let mut layers = stack.0.borrow_mut();
        layers.push(Box::new(close));
        layers.len()
    });
    move || stack.as_ref().is_none_or(|stack| Some(stack.0.borrow().len()) == at)
}

pub(crate) type Area = Rc<Cell<Bounds<Pixels>>>;

#[derive(Clone)]
struct Here {
    theme: Rc<Theme>,
    area: Option<Area>,
    layer: u32,
    shortcut_layer: Option<EntityId>,
    popups: Option<PopupStack>,
    still: bool,
    circles: bool,
    glass: bool,
    no_bars: bool,
}

struct Installed {
    app: Rc<Theme>,
    inner: Rc<RefCell<Vec<Here>>>,
    pressed: Rc<Cell<u32>>,
}

impl Global for Installed {}

pub(super) fn install(theme: Rc<Theme>, cx: &mut App) {
    let (inner, pressed) = cx.try_global::<Installed>().map(|installed| (Rc::clone(&installed.inner), Rc::clone(&installed.pressed))).unwrap_or_default();
    cx.set_global(Installed { app: theme, inner, pressed });
    cx.refresh_windows();
}

pub fn on_theme(cx: &mut App, hear: impl FnMut(&mut App) + 'static) -> Subscription {
    cx.observe_global::<Installed>(hear)
}

pub(super) fn current(cx: &App) -> Rc<Theme> {
    let Some(installed) = cx.try_global::<Installed>() else {
        return Rc::new(Theme::new(&Spec::default()));
    };
    installed.inner.borrow().last().map_or_else(|| Rc::clone(&installed.app), |here| Rc::clone(&here.theme))
}

pub(super) fn installed(cx: &App) -> Rc<Theme> {
    cx.try_global::<Installed>().map_or_else(|| Rc::new(Theme::new(&Spec::default())), |installed| Rc::clone(&installed.app))
}

fn here(cx: &App) -> Option<Here> {
    cx.try_global::<Installed>()?.inner.borrow().last().cloned()
}

pub(crate) fn area(window: &Window, cx: &App) -> Bounds<Pixels> {
    let whole = Bounds::new(Point::default(), window.viewport_size());
    here(cx).and_then(|here| here.area).map(|area| area.get().intersect(&whole)).filter(|area| !area.is_empty()).unwrap_or(whole)
}

pub(crate) fn layer(cx: &App) -> u32 {
    here(cx).map_or(0, |here| here.layer)
}

pub fn lively(cx: &App) -> bool {
    here(cx).is_none_or(|here| !here.still)
}

pub(crate) fn circles(cx: &App) -> bool {
    here(cx).is_some_and(|here| here.circles)
}

pub(crate) fn has_bars(cx: &App) -> bool {
    here(cx).is_none_or(|here| !here.no_bars)
}

pub fn glassy(cx: &App) -> bool {
    here(cx).is_some_and(|here| here.glass)
}

pub(crate) fn pressed_layer(cx: &App) -> Rc<Cell<u32>> {
    cx.try_global::<Installed>().map(|installed| Rc::clone(&installed.pressed)).unwrap_or_default()
}

pub fn scope(theme: Rc<Theme>, child: impl IntoElement) -> Scope {
    Scope { theme, area: None, popups: None, shortcut_layer: None, raised: false, still: false, circles: false, glass: false, no_bars: false, child: child.into_any_element() }
}

pub struct Scope {
    theme: Rc<Theme>,
    area: Option<Area>,
    raised: bool,
    shortcut_layer: Option<EntityId>,
    popups: Option<PopupStack>,
    still: bool,
    circles: bool,
    glass: bool,
    no_bars: bool,
    child: AnyElement,
}

impl Scope {
    pub(crate) fn shortcut_layer(mut self, id: EntityId) -> Self {
        self.shortcut_layer = Some(id);
        self
    }

    pub(crate) fn current_shortcut_layer(cx: &App) -> Option<EntityId> {
        here(cx)?.shortcut_layer
    }

    pub fn track_popups(mut self, popups: Option<PopupStack>) -> Self {
        self.popups = popups;
        self
    }

    pub fn circles(mut self) -> Self {
        self.circles = true;
        self
    }

    pub fn glass(mut self, on: bool) -> Self {
        self.glass = on;
        self
    }

    pub fn without_bars(mut self) -> Self {
        self.no_bars = true;
        self
    }

    pub(crate) fn inside(mut self, area: Area) -> Self {
        self.area = Some(area);
        self
    }

    pub(crate) fn raised(mut self) -> Self {
        self.raised = true;
        self
    }

    pub(crate) fn still(mut self) -> Self {
        self.still = true;
        self
    }

    fn within<R>(&mut self, cx: &mut App, work: impl FnOnce(&mut AnyElement, &mut App) -> R) -> R {
        if !cx.has_global::<Installed>() {
            install(Rc::clone(&self.theme), cx);
        }
        let inner = Rc::clone(&cx.global::<Installed>().inner);
        let outer = inner.borrow().last().cloned();
        let area = self.area.clone().or_else(|| outer.as_ref().and_then(|outer| outer.area.clone()));
        let still = self.still || outer.as_ref().is_some_and(|outer| outer.still);
        let circles = self.circles || !self.raised && outer.as_ref().is_some_and(|outer| outer.circles);
        let glass = self.glass || !self.raised && outer.as_ref().is_some_and(|outer| outer.glass);
        let no_bars = self.no_bars || !self.raised && outer.as_ref().is_some_and(|outer| outer.no_bars);
        let popups = self.popups.clone().or_else(|| outer.as_ref()?.popups.clone());
        let shortcut_layer = self.shortcut_layer.or_else(|| outer.as_ref()?.shortcut_layer);
        let layer = outer.map_or(0, |outer| outer.layer) + u32::from(self.raised);
        inner.borrow_mut().push(Here { theme: Rc::clone(&self.theme), area, layer, shortcut_layer, popups, still, circles, glass, no_bars });
        let made = work(&mut self.child, cx);
        inner.borrow_mut().pop();
        made
    }
}

impl Element for Scope {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (self.within(cx, |child, cx| child.request_layout(window, cx)), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, (): &mut (), window: &mut Window, cx: &mut App) {
        self.within(cx, |child, cx| {
            child.prepaint(window, cx);
        });
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, (): &mut (), (): &mut (), window: &mut Window, cx: &mut App) {
        if let Some(id) = self.shortcut_layer {
            crate::shortcut::show_layer(id, window, cx);
        }
        self.within(cx, |child, cx| child.paint(window, cx));
    }
}
