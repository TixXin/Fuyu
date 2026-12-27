mod focus;

use app_kit::{
    Radius, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    empty::{Empty, EmptyKind},
    icon::Icon,
    lively, unit,
};
use app_shell_core::place::Notch;
use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, Context, FocusHandle, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Pixels, RenderOnce, Role, ScrollHandle, SharedString, SpringAnimation,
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
const TOP: f32 = 4.0;
const HEADER: f32 = 34.0;
const GAP: f32 = 14.0;
const ABOVE_FOOTER: f32 = 2.0;
const BELOW_FOOTER: f32 = 6.0;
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
    pub beside: Option<[&'a PageEntry; 2]>,
    pub hovered: bool,
    pub pulse: Option<Pulse>,
    pub turned: bool,
    pub scroll: &'a ScrollHandle,
    pub notch: Option<Notch>,
    pub share: f32,
    pub scale: f32,
}

fn protect(
    island: gpui::WeakEntity<Island>,
    select: fn(&[Bounds<Pixels>]) -> &[Bounds<Pixels>],
) -> impl Fn(Vec<Bounds<Pixels>>, &mut Window, &mut App) {
    move |areas, _, cx| {
        drop(island.update(cx, |island, _| island.panel_controls(select(&areas))));
    }
}

impl Island {
    pub fn has_panel(&self) -> bool {
        self.seat().is_some()
    }
}

impl Panel<'_> {
    fn below_header(&self, rem: gpui::Pixels) -> f32 {
        let header = self.notch.map_or_else(
            || TOP * self.share + f32::from(unit(HEADER).to_pixels(rem)),
            |notch| (notch.height as f32).max(LOWEST_HEADER),
        );
        (self.height - header).max(0.0)
    }

    pub fn draw(
        mut self,
        host: &dyn Host,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) -> AnyElement {
        let header = self.header(theme, window, cx);
        let rem = window.rem_size() * self.scale;
        let height = self.below_header(rem);
        let row = f32::from(theme.control_height(Size::M).to_pixels(rem));
        let is_tight = self.card.is_some() && height < 6.0 * row;
        let (gap, bottom) = if is_tight {
            (
                f32::from(theme.space(Size::S).to_pixels(rem)),
                f32::from(theme.space(Size::M).to_pixels(rem)),
            )
        } else {
            let footer = f32::from(theme.control_height(Size::S).to_pixels(rem));
            (GAP * self.share, footer + (ABOVE_FOOTER + BELOW_FOOTER) * self.share)
        };
        let available = (height - gap - bottom).max(0.0);
        let floor = row + f32::from(theme.space(Size::L).to_pixels(rem));
        let card = self.card.as_ref().map(|card| {
            let reserve = gap + floor;
            let (room, reserve) = if self.active.is_none() {
                ((available - reserve).max(0.0), 0.0)
            } else {
                (available, reserve)
            };
            window.with_rem_size(Some(rem), |window| {
                card.place(room, reserve, host, theme, window, cx)
            })
        });
        let left = available - card.as_ref().map_or(0.0, |card| card.height + gap);
        let alone = self.active.is_some() && card.is_some() && left < floor - 1.0;
        let (panel, focus) = self.page_focus(lettered(theme), alone, window, cx);
        let body = (!alone).then(|| self.body(host, theme, left, &focus, window, cx));
        let footer = (!is_tight).then(|| self.footer(theme, cx));
        panel
            .relative()
            .w(px(self.width))
            .h(px(self.height))
            .px(px(SIDE * self.share))
            .when(self.notch.is_none(), |made| made.pt(px(TOP * self.share)))
            .pb(px(bottom))
            .flex()
            .flex_col()
            .gap(px(gap))
            .child(header)
            .children(card.map(|card| card.element))
            .children(body)
            .children(footer)
            .into_any_element()
    }

    fn footer(&self, theme: &Theme, cx: &mut Context<Island>) -> impl IntoElement + use<> {
        let island = cx.weak_entity();
        let asking = island.clone();
        let ask = move |_: &mut Window, cx: &mut App| {
            drop(asking.update(cx, |island, cx| island.ask_settings(cx)));
        };
        let asking = island.clone();
        let ask_fresh = move |_: &mut Window, cx: &mut App| {
            drop(asking.update(cx, |island, cx| island.ask_fresh_settings(cx)));
        };
        div()
            .absolute()
            .right(px(SIDE * self.share))
            .bottom(px(BELOW_FOOTER * self.share))
            .flex()
            .items_center()
            .gap(unit(2.0))
            .on_children_prepainted(protect(island, |row| row))
            .child(
                Button::icon_only("fresh-settings", "sliders-horizontal", Word::FreshSettings.text(theme.lang))
                    .size(Size::S)
                    .on_press(ask_fresh),
            )
            .child(
                Button::icon_only("settings", "settings", Word::Settings.text(theme.lang))
                    .size(Size::S)
                    .on_press(ask),
            )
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
            .tab_index(0).tab_stop(lively(cx))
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
                    measured.update(cx, |room, _| *room = now);
                    let measured = measured.clone();
                    cx.defer(move |cx| measured.update(cx, |_, cx| cx.notify()));
                }
            },
            |_, (), _, _| {},
        );
        let room = *room.read(cx);
        let island = cx.entity().downgrade();
        let folding = island.clone();
        let fold = Button::icon_only("fold", "chevron-up", Word::Fold.text(theme.lang))
            .size(Size::S)
            .on_press(move |window, cx| {
                drop(folding.update(cx, |island, cx| island.fold(window, cx)));
            });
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
            .on_children_prepainted(protect(island.clone(), |pages| &pages[1..2]))
            .child(blank("blank", cx));
        let row = div().w_full().flex().flex_none().items_center().child(pages)
            .on_scroll(cx.listener(|island, event, window, cx| {
                island.page_wheel(event, true, window, cx);
            }));
        let buttons = |made: gpui::Div| {
            let made = made.on_children_prepainted(protect(island.clone(), |row| &row[1..]));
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
                Button::icon_only("tuck", "arrow-up-to-line", Word::Tuck.text(theme.lang))
                    .size(Size::S)
                    .on_press(move |window, cx| {
                        drop(island.update(cx, |island, cx| island.tuck_away(window, cx)));
                    }),
            )
            .child(fold)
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
        height: f32,
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) -> AnyElement {
        let Some(page) = self.active else {
            return VacantPanel { island: cx.entity(), height }.into_any_element();
        };
        let initial = size(
            px(self.width - 2.0 * SIDE * self.share),
            px(height.max(0.0)),
        );
        let bounds = window.use_keyed_state(
            SharedString::from(format!("page-room-{}", page.key)), cx, move |_, _| (initial, initial),
        );
        let (wanted, measured) = *bounds.read(cx);
        let room = if wanted == initial { measured } else { initial };
        let measure = canvas(move |area, _, cx| {
            if *bounds.read(cx) != (initial, area.size) && area.size.height > px(0.0) {
                bounds.update(cx, |known, _| *known = (initial, area.size));
                if room != area.size {
                    cx.defer(move |cx| bounds.update(cx, |_, cx| cx.notify()));
                }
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
            .track_focus(focus)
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
            .on_children_prepainted(protect(cx.weak_entity(), |body| &body[2..]))
            .into_any_element()
    }
}

#[derive(IntoElement)]
struct VacantPanel {
    island: gpui::Entity<Island>,
    height: f32,
}

impl RenderOnce for VacantPanel {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let lang = theme.lang;
        let (title, hint) = self.island.read(cx).empty_pages();
        let action = (title == Word::PagesHidden).then(|| {
            let island = self.island.downgrade();
            Button::new("show-pages", Word::OpenSettings.text(lang))
                .style(ButtonStyle::Primary)
                .on_press(move |_, cx| {
                    drop(island.update(cx, |island, cx| island.ask_settings(cx)));
                })
        });
        let row = f32::from(theme.control_height(Size::M).to_pixels(window.rem_size()));
        if self.height < 4.0 * row {
            let text = match hint {
                Some(Word::OtherPagesHidden) => {
                    format!("{} · {}", title.text(lang), Word::OtherPagesHidden.text(lang)).into()
                }
                _ => title.shared(lang),
            };
            return div()
                .w_full()
                .flex_1()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .gap(theme.space(Size::L))
                .child(div().id("no-pages").role(Role::Status).aria_label(text.clone()).child(text))
                .children(action);
        }
        let mut empty = Empty::new("no-pages", EmptyKind::Nothing, title.text(lang));
        if let Some(hint) = hint {
            empty = empty.hint(hint.text(lang));
        }
        if let Some(action) = action {
            empty = empty.action(action);
        }
        centered(empty).flex_1().min_h_0()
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
