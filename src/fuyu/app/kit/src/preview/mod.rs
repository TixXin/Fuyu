use std::rc::Rc;

use gpui::{AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, InteractiveElement, IntoElement, LayoutId, ParentElement, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement, Style, Styled, Window, div, prelude::FluentBuilder, px, relative, size};

use crate::{control::{Draw, frame}, theme::{Radius, Theme, scope, unit}};

const UNIT: f32 = 16.0;

#[derive(IntoElement)]
pub struct Preview {
    id: ElementId,
    name: SharedString,
    wide: f32,
    tall: f32,
    most: f32,
    theme: Option<Rc<Theme>>,
    draw: Draw,
}

impl Preview {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, (wide, tall): (f32, f32), draw: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        Self { id: id.into(), name: name.into(), wide: wide.max(1.0), tall: tall.max(1.0), most: 1.0, theme: None, draw: Rc::new(draw) }
    }

    pub fn most(mut self, share: f32) -> Self {
        self.most = share.clamp(0.05, 1.0);
        self
    }

    pub fn theme(mut self, theme: Rc<Theme>) -> Self {
        self.theme = Some(theme);
        self
    }
}

impl RenderOnce for Preview {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let outer = Theme::of(cx);
        let ground = self.theme.is_some();
        let theme = self.theme.unwrap_or_else(|| Rc::clone(&outer));
        let small = Small { theme, draw: self.draw, wide: self.wide, tall: self.tall, ground };
        div()
            .id(self.id)
            .role(Role::Image)
            .aria_label(self.name)
            .relative()
            .w_full()
            .max_w(unit(self.wide * self.most))
            .mx_auto()
            .overflow_hidden()
            .rounded(outer.radius(Radius::Medium))
            .child(small)
            .child(div().absolute().top_0().left_0().size_full().occlude())
    }
}

struct Small {
    theme: Rc<Theme>,
    draw: Draw,
    wide: f32,
    tall: f32,
    ground: bool,
}

impl Element for Small {
    type RequestLayoutState = ();
    type PrepaintState = (Pixels, AnyElement);

    fn id(&self) -> Option<ElementId> {
        Some("small".into())
    }

    fn a11y_role(&self) -> Option<Role> {
        Some(Role::Group)
    }

    fn write_a11y_info(&self, node: &mut gpui::accesskit::Node) {
        node.set_hidden();
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.aspect_ratio = Some(self.wide / self.tall);
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, (): &mut (), window: &mut Window, cx: &mut App) -> Self::PrepaintState {
        let rem = px(f32::from(bounds.size.width) / self.wide * UNIT);
        let mut child = scope(Rc::clone(&self.theme), Drawn { draw: Rc::clone(&self.draw), theme: Rc::clone(&self.theme), ground: self.ground }).still().into_any_element();
        window.with_rem_size(Some(rem), |window| {
            let room = size(AvailableSpace::Definite(bounds.size.width), AvailableSpace::Definite(bounds.size.height));
            child.prepaint_as_root(bounds.origin, room, window, cx);
        });
        (rem, child)
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, (): &mut (), (rem, child): &mut Self::PrepaintState, window: &mut Window, cx: &mut App) {
        window.with_rem_size(Some(*rem), |window| child.paint(window, cx));
    }
}

#[derive(IntoElement)]
struct Drawn {
    draw: Draw,
    theme: Rc<Theme>,
    ground: bool,
}

impl RenderOnce for Drawn {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        frame(&self.theme).size_full().when(self.ground, |made| made.bg(self.theme.colors.base)).child((self.draw)(window, cx))
    }
}

#[cfg(test)]
mod tests;
