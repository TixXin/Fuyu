#[cfg(target_os = "macos")]
mod mac;
#[cfg(test)]
mod tests;

use gpui::{AnyElement, App, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId, IntoElement, LayoutId, Length, NativeView, Pixels, Position, Rems, Style, Window, fill, point, px, relative, size};

use crate::theme::{Look, Theme};

const STEPS: usize = 5;

pub(super) struct Clearing {
    radius: Rems,
    cover: Hsla,
    look: Look,
}

pub(super) fn clearing(radius: Rems, theme: &Theme) -> Clearing {
    Clearing { radius, cover: theme.colors.popup, look: theme.look }
}

fn parts(whole: Bounds<Pixels>, radius: Pixels) -> [Bounds<Pixels>; STEPS] {
    let radius = radius.min(whole.size.width / 2.0).min(whole.size.height / 2.0);
    std::array::from_fn(|step| {
        let angle = std::f32::consts::FRAC_PI_2 * step as f32 / (STEPS - 1) as f32;
        let (x, y) = (radius * (1.0 - angle.cos()), radius * (1.0 - angle.sin()));
        Bounds::new(whole.origin + point(x, y), size(whole.size.width - x * 2.0, whole.size.height - y * 2.0))
    })
}

#[cfg(target_os = "macos")]
fn made(look: Look, window: &mut Window, cx: &mut App) -> Vec<NativeView> {
    (0..STEPS).map(|_| mac::frost(look == Look::Dark, window, cx)).collect::<Option<_>>().unwrap_or_default()
}

#[cfg(not(target_os = "macos"))]
fn made(_: Look, _: &mut Window, _: &mut App) -> Vec<NativeView> {
    Vec::new()
}

impl Element for Clearing {
    type RequestLayoutState = ();
    type PrepaintState = Vec<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        Some("clearing".into())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let mut style = Style { position: Position::Absolute, ..Style::default() };
        let whole: Length = relative(1.0).into();
        style.size = gpui::Size { width: whole, height: whole };
        style.inset.left = px(0.0).into();
        style.inset.top = px(0.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(&mut self, id: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, (): &mut (), window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        let Some(id) = id else { return Vec::new() };
        let look = self.look;
        let views = window.with_element_state(id, |kept: Option<(Look, Vec<NativeView>)>, window| {
            let kept = kept.filter(|(before, _)| *before == look);
            let (look, views) = kept.unwrap_or_else(|| (look, made(look, window, cx)));
            (views.clone(), (look, views))
        });
        let radius = self.radius.to_pixels(window.rem_size());
        let parts = views.into_iter().zip(parts(bounds, radius));
        parts
            .map(|(view, part)| {
                let mut view = view.into_any_element();
                view.prepaint_as_root(part.origin, part.size.into(), window, cx);
                view
            })
            .collect()
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, (): &mut (), views: &mut Vec<AnyElement>, window: &mut Window, cx: &mut App) {
        if views.is_empty() {
            let radius = self.radius.to_pixels(window.rem_size());
            window.paint_quad(fill(bounds, self.cover).corner_radii(radius));
        }
        for view in views {
            view.paint(window, cx);
        }
    }
}
