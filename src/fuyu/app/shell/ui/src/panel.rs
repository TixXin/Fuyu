use app_kit::{
    Radius, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    empty::{Empty, EmptyKind},
    icon::Icon,
    unit,
};
use app_shell_core::place::Notch;
use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Role, ScrollHandle, SharedString, SpringAnimation,
    StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder, px, relative,
    size, transparent_black,
};

use crate::{
    banner::Card,
    host::{Deed, Host, PageEntry, Standing},
    island::Island,
    letters::lettered,
    tabs::tabs,
    words::{Word, turn_to},
};

pub const SIDE: f32 = 20.0;
const TOP: f32 = 10.0;
const HEADER: f32 = 34.0;
const GAP: f32 = 14.0;
const ARROW: gpui::Size<f32> = size(16.0, 56.0);
const FAINT: f32 = 0.28;
const NUDGE: f32 = 4.0;
const BESIDE_NOTCH: f32 = 8.0;
const LOWEST_HEADER: f32 = 28.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pulse {
    pub forward: bool,
    pub number: u32,
    pub lit: bool,
}

pub struct Panel<'a> {
    pub width: f32,
    pub height: f32,
    pub pages: Vec<&'a PageEntry>,
    pub active: Option<&'a PageEntry>,
    pub card: Option<Card<'a>>,
    pub headers: Vec<AnyElement>,
    pub shows_fold: bool,
    pub beside: Option<[&'a PageEntry; 2]>,
    pub hovered: bool,
    pub pulse: Option<Pulse>,
    pub turned: bool,
    pub scroll: &'a ScrollHandle,
    pub notch: Option<Notch>,
    pub share: f32,
}

impl Island {
    pub fn has_panel(&self) -> bool {
        self.seat().is_some()
    }
}

impl Panel<'_> {
    fn above_page(&self) -> f32 {
        let header = self.notch.map_or(TOP + HEADER, |notch| {
            (notch.height as f32).max(LOWEST_HEADER)
        });
        (header + GAP) * self.share
    }

    pub fn draw(
        mut self,
        host: &dyn Host,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) -> AnyElement {
        let header = self.header(theme, window, cx);
        let card = self
            .card
            .as_ref()
            .map(|card| card.draw(host, theme, window, cx));
        let body = self.body(host, theme, window, cx);
        lettered(theme)
            .w(px(self.width))
            .h(px(self.height))
            .px(px(SIDE * self.share))
            .when(self.notch.is_none(), |made| made.pt(px(TOP * self.share)))
            .pb(px(SIDE * self.share))
            .flex()
            .flex_col()
            .gap(px(GAP * self.share))
            .child(header)
            .children(card)
            .child(body)
            .into_any_element()
    }

    fn arrow(&self, forward: bool, theme: &Theme, cx: &mut Context<Island>) -> Option<AnyElement> {
        let page = self.beside?[usize::from(forward)];
        let (id, icon) = if forward {
            ("next", "chevron-right")
        } else {
            ("previous", "chevron-left")
        };
        let pulse = self.pulse.filter(|pulse| pulse.forward == forward);
        let shown = match (pulse, self.hovered) {
            (Some(Pulse { lit: true, .. }), _) => 1.0,
            (_, true) => FAINT,
            _ => 0.0,
        };
        let sign = Icon::new(icon).size(Size::S).paint(Tone::Plain);
        let sign = match pulse {
            Some(pulse) => {
                let away = if forward { NUDGE } else { -NUDGE };
                div()
                    .relative()
                    .child(sign)
                    .with_animation(
                        ("nudge", pulse.number as usize),
                        Animation::new(theme.motion.medium).with_easing(gpui::ease_out_quint()),
                        move |sign, share| sign.left(px(away * (1.0 - share))),
                    )
                    .into_any_element()
            }
            None => sign.into_any_element(),
        };
        let (hover, focus, over) = (
            theme.colors.hover,
            theme.colors.focus,
            theme.colors.edge_over,
        );
        let arrow = div()
            .id(id)
            .role(Role::Button)
            .aria_label(turn_to(forward, &page.title, theme.lang))
            .tab_index(0)
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |style| style.opacity(1.0).border_color(focus))
            .absolute()
            .top(relative(0.5))
            .mt(px(-ARROW.height / 2.0))
            .w(px(ARROW.width))
            .h(px(ARROW.height))
            .map(|made| {
                if forward {
                    made.right(px(-SIDE))
                } else {
                    made.left(px(-SIDE))
                }
            })
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius(Radius::Medium))
            .cursor_pointer()
            .hover(move |style| style.opacity(1.0).bg(hover).border_color(over))
            .child(sign)
            .on_click(cx.listener(move |island, _, window, cx| {
                cx.stop_propagation();
                island.step(forward, window, cx);
            }));
        let fade = SpringAnimation::new(theme.motion.glide()).to(shown);
        let faded = arrow.with_spring(("shown", usize::from(forward)), fade, |arrow, shown| {
            arrow.opacity(shown.clamp(0.0, 1.0))
        });
        Some(faded.into_any_element())
    }

    fn header(
        &mut self,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) -> AnyElement {
        let room = window.use_keyed_state("tabs-room", cx, |_, _| f32::INFINITY);
        let measured = room.clone();
        let measure = canvas(
            move |bounds, window, cx| {
                let one = unit(1.0).to_pixels(window.rem_size());
                let now = (bounds.size.width / one).floor();
                if *measured.read(cx) != now {
                    measured.update(cx, |room, cx| {
                        *room = now;
                        cx.notify();
                    });
                }
            },
            |_, (), _, _| {},
        );
        let room = *room.read(cx);
        let island = cx.entity().downgrade();
        let fold = self.shows_fold.then(|| {
            let island = island.clone();
            Button::icon_only("fold", "chevron-up", Word::Fold.text(theme.lang))
                .size(Size::S)
                .on_press(move |window, cx| {
                    drop(island.update(cx, |island, cx| island.fold(window, cx)));
                })
        });
        let asking = island.clone();
        let ask = move |_: &mut Window, cx: &mut App| {
            drop(asking.update(cx, |island, cx| island.ask_settings(cx)));
        };
        let asking = island.clone();
        let ask_fresh = move |_: &mut Window, cx: &mut App| {
            drop(asking.update(cx, |island, cx| island.ask_fresh_settings(cx)));
        };
        let half = || {
            div()
                .relative()
                .h_full()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
        };
        let pages = half()
            .child(measure.absolute().size_full())
            .child(tabs(&self.pages, self.active, room, theme, cx))
            .child(blank("blank", cx));
        let row = div().w_full().flex().flex_none().items_center().child(pages)
            .on_scroll(cx.listener(|island, event, window, cx| {
                island.page_wheel(event, true, window, cx);
            }));
        let buttons = |made: gpui::Div| {
            made.children(self.headers.drain(..).map(|made| {
                div()
                    .max_h(unit(HEADER))
                    .flex()
                    .flex_none()
                    .items_center()
                    .overflow_hidden()
                    .child(made)
            }))
            .child(
                Button::icon_only(
                    "fresh-settings",
                    "sliders-horizontal",
                    Word::FreshSettings.text(theme.lang),
                )
                .size(Size::S)
                .on_press(ask_fresh),
            )
            .child(
                Button::icon_only("settings", "settings", Word::Settings.text(theme.lang))
                    .size(Size::S)
                    .on_press(ask),
            )
            .child(
                Button::icon_only("tuck", "arrow-up-to-line", Word::Tuck.text(theme.lang))
                    .size(Size::S)
                    .on_press(move |window, cx| {
                        drop(island.update(cx, |island, cx| island.tuck_away(window, cx)));
                    }),
            )
            .children(fold)
        };
        match self.notch {
            Some(notch) => {
                let camera = notch.width as f32 + 2.0 * BESIDE_NOTCH;
                let rest = half().gap(unit(2.0)).child(blank("blank-beside", cx));
                row.h(px(notch.height as f32))
                    .min_h(px(LOWEST_HEADER))
                    .child(div().flex_none().w(px(camera)))
                    .child(buttons(rest))
            }
            None => buttons(row.h(unit(HEADER)).gap(unit(2.0))),
        }
        .into_any_element()
    }

    fn body(
        &self,
        host: &dyn Host,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) -> AnyElement {
        let Some(page) = self.active else {
            let empty = Empty::new(
                "no-pages",
                EmptyKind::Nothing,
                Word::NoPages.text(theme.lang),
            )
            .hint(Word::NoPagesHint.text(theme.lang));
            return centered(empty).into_any_element();
        };
        let initial = size(
            px(self.width - 2.0 * SIDE * self.share),
            px(self.height - self.above_page() - SIDE * self.share),
        );
        let bounds = window.use_keyed_state(SharedString::from(format!("page-room-{}", page.key)), cx, move |_, _| initial);
        let room = *bounds.read(cx);
        let measure = canvas(move |area, _, cx| {
            if *bounds.read(cx) != area.size {
                bounds.update(cx, |room, cx| {
                    *room = area.size;
                    cx.notify();
                });
            }
        }, |_, (), _, _| {}).absolute().size_full();
        let inside = match page.standing {
            Standing::Ready => host.page(page, room, window, cx),
            Standing::Starting => centered(Empty::new(
                "starting",
                EmptyKind::Loading,
                Word::Starting.text(theme.lang),
            ))
            .into_any_element(),
            Standing::Stuck => {
                let (island, plugin) = (cx.entity().downgrade(), page.plugin.clone());
                let retry = Button::new("retry", Word::Retry.text(theme.lang))
                    .style(ButtonStyle::Primary)
                    .on_press(move |_, cx| {
                        let deed = Deed::Retry {
                            plugin: plugin.clone(),
                        };
                        drop(island.update(cx, |island, cx| island.tell(deed, cx)));
                    });
                centered(
                    Empty::new("stuck", EmptyKind::Failed, Word::Stuck.text(theme.lang))
                        .hint(Word::StuckHint.text(theme.lang))
                        .action(retry),
                )
                .into_any_element()
            }
        };
        let page_id = SharedString::from(format!("page-{}", page.key));
        let scroller = div()
            .id(page_id)
            .role(Role::TabPanel)
            .aria_label(page.title.clone())
            .size_full()
            .overflow_y_scroll()
            .track_scroll(self.scroll)
            .child(inside);
        let shown = if self.turned {
            let turn = SharedString::from(format!("turn-{}", page.key));
            scroller
                .with_animation(turn, theme.motion.enter(), |page, share| {
                    page.opacity(share)
                })
                .into_any_element()
        } else {
            scroller.into_any_element()
        };
        div()
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .child(measure)
            .child(shown)
            .children(self.arrow(false, theme, cx))
            .children(self.arrow(true, theme, cx))
            .into_any_element()
    }
}

fn blank(id: &'static str, cx: &mut Context<Island>) -> impl IntoElement + use<> {
    div()
        .id(id)
        .h_full()
        .flex_1()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|island, event, window, cx| island.header_down(event, window, cx)),
        )
        .on_click(cx.listener(|island, _, window, cx| island.header_clicked(window, cx)))
}

fn centered(inside: impl IntoElement) -> gpui::Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(inside)
}
