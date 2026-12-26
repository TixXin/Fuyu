use gpui::{AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Window};

pub struct Smaller {
    share: f32,
    child: AnyElement,
}

pub fn smaller(share: f32, child: impl IntoElement) -> Smaller {
    Smaller { share, child: child.into_any_element() }
}

impl Element for Smaller {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let rem = window.rem_size() * self.share;
        (window.with_rem_size(Some(rem), |window| self.child.request_layout(window, cx)), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, (): &mut (), window: &mut Window, cx: &mut App) {
        let rem = window.rem_size() * self.share;
        window.with_rem_size(Some(rem), |window| self.child.prepaint(window, cx));
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, (): &mut (), (): &mut (), window: &mut Window, cx: &mut App) {
        let rem = window.rem_size() * self.share;
        window.with_rem_size(Some(rem), |window| self.child.paint(window, cx));
    }
}
