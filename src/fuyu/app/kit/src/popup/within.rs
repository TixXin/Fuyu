use gpui::{AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, ParentElement, Pixels, Point, Position, Size, Style, Window, point, px};

type Spot = Box<dyn Fn(Size<Pixels>) -> Point<Pixels>>;

pub(crate) struct Within {
    spot: Spot,
    children: Vec<AnyElement>,
}

pub(super) const GAP: f32 = 4.0;

pub(crate) fn placed(spot: impl Fn(Size<Pixels>) -> Point<Pixels> + 'static) -> Within {
    Within { spot: Box::new(spot), children: Vec::new() }
}

pub(crate) fn within(target: Bounds<Pixels>, area: Bounds<Pixels>, below: bool) -> Within {
    placed(move |size| place(target, area, below, size))
}

pub(super) fn available(area: Bounds<Pixels>) -> Size<Pixels> {
    let inside = |side: Pixels| side - px(super::EDGE * 2.0).min(side / 2.0);
    Size { width: inside(area.size.width), height: inside(area.size.height) }
}

pub(super) fn place(target: Bounds<Pixels>, area: Bounds<Pixels>, below: bool, size: Size<Pixels>) -> Point<Pixels> {
    let x = px(super::EDGE).min((area.size.width - size.width).max(px(0.0)));
    let y = px(super::EDGE).min((area.size.height - size.height).max(px(0.0)));
    let mut at = point(target.left(), if below { target.bottom() + px(GAP) } else { target.top() - px(GAP) - size.height });
    if at.x + size.width > area.right() {
        at.x = area.right() - x - size.width;
    }
    if at.x < area.left() {
        at.x = area.left() + x;
    }
    if at.y + size.height > area.bottom() {
        at.y = area.bottom() - y - size.height;
    }
    if at.y < area.top() {
        at.y = area.top() + y;
    }
    at
}

impl ParentElement for Within {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Element for Within {
    type RequestLayoutState = Vec<LayoutId>;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, Vec<LayoutId>) {
        let children: Vec<_> = self.children.iter_mut().map(|child| child.request_layout(window, cx)).collect();
        let style = Style { position: Position::Absolute, display: gpui::Display::Flex, ..Style::default() };
        (window.request_layout(style, children.iter().copied(), cx), children)
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, children: &mut Vec<LayoutId>, window: &mut Window, cx: &mut App) {
        let Some(taken) = children.iter().map(|id| window.layout_bounds(*id)).reduce(|all, one| all.union(&one)) else {
            return;
        };
        let moved = (self.spot)(taken.size) - bounds.origin;
        window.with_element_offset(point(moved.x.round(), moved.y.round()), |window| {
            for child in &mut self.children {
                child.prepaint(window, cx);
            }
        });
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut Vec<LayoutId>, (): &mut (), window: &mut Window, cx: &mut App) {
        for child in &mut self.children {
            child.paint(window, cx);
        }
    }
}
