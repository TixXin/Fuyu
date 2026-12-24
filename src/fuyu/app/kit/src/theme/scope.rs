use std::{cell::RefCell, rc::Rc};

use gpui::{AnyElement, App, Bounds, Element, ElementId, Global, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Window};

use super::{Spec, Theme};

struct Installed {
    app: Rc<Theme>,
    inner: Rc<RefCell<Vec<Rc<Theme>>>>,
}

impl Global for Installed {}

pub(super) fn install(theme: Rc<Theme>, cx: &mut App) {
    let inner = cx.try_global::<Installed>().map(|installed| Rc::clone(&installed.inner)).unwrap_or_default();
    cx.set_global(Installed { app: theme, inner });
    cx.refresh_windows();
}

pub(super) fn current(cx: &App) -> Rc<Theme> {
    let Some(installed) = cx.try_global::<Installed>() else {
        return Rc::new(Theme::new(&Spec::default()));
    };
    installed.inner.borrow().last().cloned().unwrap_or_else(|| Rc::clone(&installed.app))
}

pub fn scope(theme: Rc<Theme>, child: impl IntoElement) -> Scope {
    Scope { theme, child: child.into_any_element() }
}

pub struct Scope {
    theme: Rc<Theme>,
    child: AnyElement,
}

impl Scope {
    fn within<R>(&mut self, cx: &mut App, work: impl FnOnce(&mut AnyElement, &mut App) -> R) -> R {
        if !cx.has_global::<Installed>() {
            install(Rc::clone(&self.theme), cx);
        }
        let inner = Rc::clone(&cx.global::<Installed>().inner);
        inner.borrow_mut().push(Rc::clone(&self.theme));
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
        self.within(cx, |child, cx| child.paint(window, cx));
    }
}
