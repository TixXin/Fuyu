use app_kit::{Radius, Size, Theme, Tone, icon::Icon, unit};
use app_shell_core::tray::{Part, parts};
use gpui::{
    AnyElement, AppContext, Context, Div, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, Role, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Window, canvas, div, px, transparent_black,
};

use super::{Card, TrayCard, words::Word};
use crate::letters::lettered;

pub(super) const FRAME: f32 = 2.0;

struct Name(SharedString);

impl Render for Name {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        lettered(&theme)
            .text_size(theme.text_size(Size::S))
            .line_height(theme.line_height(Size::S))
            .max_w(unit(280.0))
            .px(theme.space(Size::M))
            .py(theme.space(Size::Xs))
            .rounded(theme.radius(Radius::Small))
            .bg(theme.colors.popup)
            .border_1()
            .border_color(theme.colors.line)
            .child(self.0.clone())
    }
}

pub(super) fn tipped(made: Stateful<Div>, says: SharedString, theme: &Theme) -> Stateful<Div> {
    made.tooltip_show_delay(theme.motion.tooltip)
        .tooltip(move |_, cx| cx.new(|_| Name(says.clone())).into())
}

pub(super) fn icon(source: impl Into<app_kit::icon::IconSource>, tone: Tone) -> Icon {
    Icon::new(source).size(Size::M).paint(tone)
}

impl TrayCard {
    pub(super) fn tap(
        &mut self,
        id: impl Into<SharedString>,
        name: SharedString,
        role: Role,
        theme: &Theme,
        press: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = id.into();
        let handle = self.walk.handle(&id, cx);
        let (hover, focus, over) = (
            theme.colors.hover,
            theme.colors.focus,
            theme.colors.edge_over,
        );
        div()
            .id(id.clone())
            .role(role)
            .aria_label(name)
            .track_focus(&handle)
            .relative()
            .flex()
            .items_center()
            .min_w_0()
            .rounded(theme.radius(Radius::Medium))
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .hover(move |style| style.bg(hover).border_color(over))
            .focus_visible(move |style| style.border_color(focus))
            .child(self.walk.mark(id, handle))
            .on_click(cx.listener(move |card, _, _, cx| {
                cx.stop_propagation();
                press(card, cx);
            }))
    }

    pub(super) fn draw(
        &mut self,
        mut cards: Vec<(Card, Option<AnyElement>)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Theme::of(cx);
        self.walk.redraw();
        let style = self.settings.style;
        let mut made = Vec::new();
        for part in parts(style, self.state.contents(cards.len())) {
            made.push(match part {
                Part::Head => self.head(&theme, cx),
                Part::Main => self.main(style, &theme, cx),
                Part::Pages => self.pages(&theme, cx),
                Part::Switches => self.switches(&theme, cx),
                Part::Cards => self.cards(std::mem::take(&mut cards), &theme, cx),
                Part::Calm => Self::calm(&theme),
                Part::Commands => self.commands(style, &theme, cx),
                Part::Rows => self.rows(&theme, cx),
                Part::Foot => self.foot(style, &theme, cx),
            });
        }
        let popup = self.popup.downgrade();
        let measure = canvas(
            move |bounds, _, cx| {
                let height = f32::from(bounds.size.height).ceil() + FRAME;
                cx.defer(move |cx| drop(popup.update(cx, |popup, cx| popup.fit(height, cx))));
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        lettered(&theme)
            .id("tray")
            .role(Role::Group)
            .aria_label(Word::Card.shared(theme.lang))
            .track_focus(&self.walk.root)
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.walk.scroll)
            .on_key_down(cx.listener(|card, event: &KeyDownEvent, window, cx| {
                if card.walk.step(&event.keystroke, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .relative()
                    .min_h(px(0.0))
                    .p(theme.space(Size::L))
                    .flex()
                    .flex_col()
                    .gap(unit(10.0))
                    .child(measure)
                    .children(made),
            )
            .into_any_element()
    }
}
