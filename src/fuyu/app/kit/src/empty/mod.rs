use gpui::{AnimationExt, App, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, relative};

use crate::{button::Button, control::Lettered, icon::{Icon, IconSource}, theme::{Radius, Size, Theme, Tone, unit}, words::Word};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EmptyKind {
    #[default]
    Nothing,
    NoMatch,
    Loading,
    Failed,
    Denied,
}

impl EmptyKind {
    pub const ALL: [Self; 5] = [Self::Nothing, Self::NoMatch, Self::Loading, Self::Failed, Self::Denied];

    const fn picture(self) -> &'static str {
        match self {
            Self::Nothing => "inbox",
            Self::NoMatch => "search-x",
            Self::Loading => "loader-circle",
            Self::Failed => "triangle-alert",
            Self::Denied => "lock",
        }
    }
}

#[derive(IntoElement)]
pub struct Empty {
    id: gpui::ElementId,
    kind: EmptyKind,
    title: SharedString,
    hint: SharedString,
    action: Option<Button>,
    icon: SharedString,
    rows: usize,
    carded: bool,
}

impl Empty {
    pub fn new(id: impl Into<gpui::ElementId>, kind: EmptyKind, title: impl Into<SharedString>) -> Self {
        Self { id: id.into(), kind, title: title.into(), hint: SharedString::default(), action: None, icon: SharedString::default(), rows: 0, carded: false }
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = hint.into();
        self
    }

    pub fn action(mut self, action: Button) -> Self {
        self.action = Some(action);
        self
    }

    pub fn icon(mut self, icon: impl Into<SharedString>) -> Self {
        self.icon = icon.into();
        self
    }

    pub fn rows(mut self, rows: usize) -> Self {
        self.rows = rows;
        self
    }

    pub fn carded(mut self) -> Self {
        self.carded = true;
        self
    }
}

pub(crate) fn bone(theme: &Theme, width: f32, height: f32) -> gpui::Div {
    div().w(relative(width)).h(unit(height)).rounded(theme.radius(Radius::Small)).bg(theme.colors.hover)
}

impl RenderOnce for Empty {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let loading = self.kind == EmptyKind::Loading;
        let title = if self.title.is_empty() {
            match self.kind {
                EmptyKind::Loading => Word::Loading.shared(theme.lang),
                EmptyKind::NoMatch => Word::NoMatch.shared(theme.lang),
                _ => SharedString::default(),
            }
        } else {
            self.title
        };
        let whole = div()
            .id(self.id)
            .role(if self.kind == EmptyKind::Failed { Role::Alert } else { Role::Status })
            .aria_label(title.clone())
            .when(!self.hint.is_empty(), |made| made.aria_description(self.hint.clone()))
            .w_full();
        if loading && self.rows > 0 {
            let carded = self.carded;
            let gap = theme.space(if carded { Size::S } else { Size::L });
            let bones = div().w_full().flex().flex_col().gap(gap).children((0..self.rows).map(|row| {
                let lines = div().flex_1().min_w_0().flex().flex_col().gap(theme.space(Size::S)).child(bone(&theme, [0.62, 0.48, 0.70][row % 3], 11.0)).child(bone(&theme, [0.38, 0.56, 0.44][row % 3], 9.0));
                if !carded {
                    return lines.flex_none().w_full();
                }
                let control = div().flex_none().w(unit(44.0)).h(unit(22.0)).rounded(theme.radius(Radius::Small)).bg(theme.colors.hover);
                div().w_full().flex().items_center().gap(theme.space(Size::L)).p(theme.space(Size::L)).rounded(theme.radius(Radius::Large)).bg(theme.colors.card).child(lines).child(control)
            }));
            let still = cx.reduce_motion() || !crate::theme::lively(cx);
            if still {
                return whole.when(!carded, |made| made.p(theme.space(Size::M))).child(bones.opacity(0.75));
            }
            let breathing = bones.with_animation("bones", theme.motion.pulse(), |made, at| made.opacity(0.45 + 0.55 * at));
            let late = div().w_full().child(breathing).with_animation("late", theme.motion.late(), |made, at| made.opacity(at));
            return whole.when(!carded, |made| made.p(theme.space(Size::M))).child(late);
        }
        let tone = match self.kind {
            EmptyKind::Failed => Tone::Danger,
            EmptyKind::Denied => Tone::Warn,
            _ => Tone::Dim,
        };
        whole
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(theme.space(Size::S))
            .px(theme.space(Size::Xl))
            .py(unit(24.0))
            .text_center()
            .child(div().mb(theme.space(Size::Xs)).child(Icon::new(if self.icon.is_empty() { IconSource::from(self.kind.picture()) } else { IconSource::Name(self.icon) }).size(Size::Xl).paint(tone).spin(loading)))
            .when(!title.is_empty(), |made| made.child(div().max_w_full().font_weight(FontWeight::MEDIUM).child(title)))
            .when(!self.hint.is_empty(), |made| made.child(div().max_w(unit(320.0)).sized(&theme, Size::S).text_color(theme.colors.dim).child(self.hint)))
            .when_some(self.action, |made, action| made.child(div().mt(theme.space(Size::S)).child(action)))
    }
}

#[cfg(test)]
mod tests;
