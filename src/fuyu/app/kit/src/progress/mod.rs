mod shape;

use gpui::{AnimationExt, App, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString, SpringAnimation, StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder, relative};

use crate::{control::{Lettered, Outlined}, live::Amount, theme::{Paint, Size, Theme, Tone, unit}};

const THIN: f32 = 8.0;
const RAIL: f32 = 1.5;

pub use shape::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProgressStyle {
    #[default]
    Bar,
    Ring,
    Cells(u8),
}

#[derive(IntoElement)]
pub struct Progress {
    id: gpui::ElementId,
    name: SharedString,
    amount: Amount,
    style: ProgressStyle,
    paint: Paint,
    steps: Vec<(f64, Tone)>,
    size: Size,
    arcs: Vec<Arc>,
    range: Option<(f64, f64)>,
    center: Option<gpui::AnyElement>,
}

pub fn tone_at(value: f64, steps: &[(f64, Tone)]) -> Option<Tone> {
    steps.iter().filter(|(from, _)| value >= *from).max_by(|one, two| one.0.total_cmp(&two.0)).map(|(_, tone)| *tone)
}

pub fn cells_on(value: f64, cells: u8) -> u8 {
    if !value.is_finite() || value <= 0.0 || cells == 0 {
        return 0;
    }
    ((value * f64::from(cells)).round() as u8).clamp(1, cells)
}

impl Progress {
    pub fn new(id: impl Into<gpui::ElementId>, name: impl Into<SharedString>, amount: Amount) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            amount,
            style: ProgressStyle::Bar,
            paint: Paint::Tone(Tone::Accent),
            steps: Vec::new(),
            size: Size::M,
            arcs: Vec::new(),
            range: None,
            center: None,
        }
    }

    pub fn style(mut self, style: ProgressStyle) -> Self {
        self.style = style;
        self
    }

    pub fn paint(mut self, paint: impl Into<Paint>) -> Self {
        self.paint = paint.into();
        self
    }

    pub fn steps(mut self, steps: impl IntoIterator<Item = (f64, Tone)>) -> Self {
        self.steps = steps.into_iter().collect();
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn arcs(mut self, arcs: impl IntoIterator<Item = Arc>) -> Self {
        self.arcs = arcs.into_iter().collect();
        self
    }

    pub fn range(mut self, from: f64, to: f64) -> Self {
        self.range = Some((from, to));
        self
    }

    pub fn center(mut self, center: impl IntoElement) -> Self {
        self.center = Some(center.into_any_element());
        self
    }

    fn bar(&self, value: Option<f64>, color: gpui::Hsla, still: bool, theme: &Theme) -> gpui::AnyElement {
        let height = match self.size {
            Size::None | Size::Xs => 3.0,
            Size::S => 4.0,
            Size::M => 6.0,
            Size::L => 8.0,
            Size::Xl => 12.0,
        };
        let height = if theme.contrast { f32::max(height, THIN) } else { height };
        let track = |part: gpui::AnyElement| div().relative().w_full().h(unit(height)).rounded_full().overflow_hidden().bg(theme.colors.track).child(part).outlined(theme.colors.edge);
        let part = div().absolute().top_0().h_full().rounded_full().bg(color);
        if let Some((from, to)) = self.range {
            let (from, to) = (crate::live::share(from.min(to)) as f32, crate::live::share(from.max(to)) as f32);
            let wide = height + 4.0;
            let mark = value.map(|value| div().absolute().top_0().size(unit(wide)).left(relative(value as f32)).ml(unit(-wide / 2.0)).rounded_full().border(unit(2.0)).border_color(theme.colors.base).bg(theme.colors.text));
            return div().relative().w_full().h(unit(wide)).flex().items_center().child(track(part.left(relative(from)).w(relative(to - from)).into_any_element())).children(mark).into_any_element();
        }
        match value {
            None if still => track(part.left(relative(0.35)).w(relative(0.3)).into_any_element()).into_any_element(),
            None => track(part.w(relative(0.3)).with_animation("unknown", theme.motion.sweep(), |part, at| part.left(relative(-0.3 + 1.3 * at))).into_any_element()).into_any_element(),
            Some(value) if matches!(self.amount, Amount::Span { .. }) => track(part.left_0().w(relative(value as f32)).into_any_element()).into_any_element(),
            Some(value) => track(part.left_0().with_spring("fill", SpringAnimation::new(theme.motion.glide()).to(value as f32), |part, at| part.w(relative(at.clamp(0.0, 1.0)))).into_any_element()).into_any_element(),
        }
    }

    fn cells(&self, cells: u8, value: Option<f64>, color: gpui::Hsla, still: bool, theme: &Theme) -> gpui::AnyElement {
        let cells = cells.clamp(1, 60);
        let on = value.map_or(0, |value| cells_on(value, cells));
        let height = match self.size {
            Size::None | Size::Xs => 6.0,
            Size::S => 8.0,
            Size::M => 10.0,
            Size::L => 14.0,
            Size::Xl => 18.0,
        };
        let row = div().w_full().flex().gap(unit(if cells > 24 { 1.0 } else { 2.0 })).children((0..cells).map(|cell| {
            div().flex_1().min_w_0().h(unit(height)).rounded(unit(2.0)).bg(if cell < on { color } else { theme.colors.track }).when(cell >= on, |made| made.outlined(theme.colors.edge))
        }));
        if value.is_none() && still {
            row.opacity(0.65).into_any_element()
        } else if value.is_none() {
            row.with_animation("unknown", theme.motion.pulse(), |row, at| row.opacity(0.4 + 0.6 * at)).into_any_element()
        } else {
            row.into_any_element()
        }
    }

    fn ring(&mut self, value: Option<f64>, color: gpui::Hsla, still: bool, theme: &Theme) -> gpui::AnyElement {
        let (side, thick, letters) = match self.size {
            Size::None | Size::Xs => (16.0, 2.5, Size::Xs),
            Size::S => (24.0, 3.0, Size::Xs),
            Size::M => (40.0, 4.0, Size::Xs),
            Size::L => (72.0, 6.0, Size::L),
            Size::Xl => (128.0, 9.0, Size::Xl),
        };
        let (track, thin) = if theme.contrast { (theme.colors.edge, true) } else { (theme.colors.track, false) };
        let many: Vec<_> = self.arcs.iter().map(|arc| (crate::live::share(arc.share) as f32, theme.paint(arc.paint))).collect();
        let draw = move |at: f32, turn: f32, many: Vec<(f32, gpui::Hsla)>| {
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| {
                    let width = thick / side * f32::from(bounds.size.width);
                    let rail = if thin { RAIL } else { width };
                    if many.is_empty() {
                        shape::arc(window, bounds, 0.0, 1.0, rail, track);
                        shape::arc(window, bounds, turn, at, width, color);
                    } else {
                        shape::arcs(window, bounds, &many, width, (rail, track));
                    }
                },
            )
            .absolute()
            .size_full()
        };
        let whole = div().relative().flex_none().size(unit(side));
        let whole = match value {
            _ if !many.is_empty() => whole.child(draw(0.0, 0.0, many)),
            None if still => whole.child(draw(0.28, 0.0, Vec::new())),
            None => whole.child(div().absolute().size_full().with_animation("unknown", theme.motion.turn(), move |holder, at| holder.child(draw(0.28, at, Vec::new())))),
            Some(value) if matches!(self.amount, Amount::Span { .. }) => whole.child(draw(value as f32, 0.0, many)),
            Some(value) => whole.child(div().absolute().size_full().with_spring("fill", SpringAnimation::new(theme.motion.glide()).to(value as f32), move |holder, at| holder.child(draw(at.clamp(0.0, 1.0), 0.0, Vec::new())))),
        };
        whole
            .when_some(self.center.take(), |whole, center| {
                whole.child(div().absolute().size_full().flex().items_center().justify_center().sized(theme, letters).font_weight(FontWeight::SEMIBOLD).child(center))
            })
            .into_any_element()
    }
}

impl RenderOnce for Progress {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let value = self.amount.read((self.id.clone(), "wake"), window, cx);
        let color = theme.paint(value.and_then(|value| tone_at(value, &self.steps)).map_or(self.paint, Paint::Tone));
        let ring = self.style == ProgressStyle::Ring;
        let still = cx.reduce_motion() || !crate::theme::lively(cx);
        let drawing = match self.style {
            ProgressStyle::Bar => self.bar(value, color, still, &theme),
            ProgressStyle::Ring => self.ring(value, color, still, &theme),
            ProgressStyle::Cells(cells) => self.cells(cells, value, color, still, &theme),
        };
        div()
            .id(self.id)
            .role(Role::ProgressIndicator)
            .aria_label(self.name)
            .when_some(value, |made, value| made.aria_numeric_value((value * 100.0).round()).aria_min_numeric_value(0.0).aria_max_numeric_value(100.0))
            .map(|made| if ring { made.flex_none() } else { made.w_full().min_w_0() })
            .child(drawing)
    }
}

#[cfg(test)]
mod tests;
