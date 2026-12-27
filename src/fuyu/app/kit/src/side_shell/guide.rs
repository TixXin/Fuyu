use gpui::{IntoElement, ParentElement, Styled, div, prelude::FluentBuilder, relative};

use super::{SideShell, Strip, Theme, unit};

pub(super) fn landing(right: bool, theme: &Theme) -> impl IntoElement + use<> {
    let edge = theme.colors.focus;
    let width = if theme.contrast { 4.0 } else { 3.0 };
    let rail = div()
        .absolute()
        .top(unit(Strip::HEIGHT))
        .bottom(unit(6.0))
        .map(|made| if right { made.right(unit(3.0)) } else { made.left(unit(3.0)) })
        .w(relative(0.5))
        .max_w(unit(SideShell::SIDE - 6.0))
        .rounded(unit(10.0))
        .bg(edge.opacity(if theme.contrast { 0.0 } else { 0.08 }));
    let line = div()
        .absolute()
        .top(unit(4.0))
        .bottom(unit(4.0))
        .map(|made| if right { made.right_0() } else { made.left_0() })
        .w(unit(width))
        .rounded_full()
        .bg(edge);
    rail.child(line)
}
