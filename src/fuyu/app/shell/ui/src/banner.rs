use app_kit::{
    Radius, Size, Theme, Tone,
    badge::Keys,
    button::{Button, ButtonStyle},
    icon::Icon,
    unit,
};
use app_shell_core::{
    arbiter::banner::Button as Answer,
    place::{Notch, starts_drag},
};
use gpui::{
    AnyElement, BoxShadow, ClickEvent, Context, DefiniteLength, Div, FontWeight, Hsla,
    InteractiveElement, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement,
    Pixels, Point, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window,
    accesskit::Live, canvas, div, prelude::FluentBuilder, px,
};

use crate::{
    host::{Host, Notice},
    island::{Island, now},
    letters::lettered,
    words::{Word, more_banners},
};

pub const WIDTH: f64 = 420.0;
const UNDER_NOTCH: f32 = 8.0;

pub(crate) fn below_notch(notch: Option<Notch>) -> Option<DefiniteLength> {
    notch.map(|notch| px(notch.height as f32 + UNDER_NOTCH).into())
}

fn edged(edge: Hsla) -> Vec<BoxShadow> {
    let line = BoxShadow::new(px(0.0), px(0.0), edge);
    vec![line.spread_radius(px(1.0)).inset()]
}

#[derive(Default)]
struct CardPress {
    from: Option<Point<Pixels>>,
    moved: bool,
}

fn dragged(from: Point<Pixels>, to: Point<Pixels>) -> bool {
    let spot = |at: Point<Pixels>| (f64::from(f32::from(at.x)), f64::from(f32::from(at.y)));
    starts_drag(spot(from), spot(to))
}

#[derive(Default)]
pub(crate) struct CardScroll {
    pub handle: ScrollHandle,
    pub serial: u64,
    pub shown_at: Option<f64>,
    pub read_at: Option<f64>,
}

impl CardScroll {
    pub fn ready_at(&self, button: &Answer) -> Option<f64> {
        let start = if button.after_reading { self.read_at } else { self.shown_at };
        Some(start? + f64::from(button.delay_ms))
    }

    pub fn is_ready(&self, button: &Answer, at: f64) -> bool {
        self.ready_at(button).is_some_and(|until| at >= until)
    }
}

pub struct Card<'a> {
    pub notice: &'a Notice,
    pub more: usize,
    pub width: f32,
    pub inside_panel: bool,
    pub notch: Option<Notch>,
    pub tallest: f32,
    pub scroll: &'a CardScroll,
    pub has_more: bool,
    pub is_read: bool,
    pub asking: Option<&'a Answer>,
    pub can_open: bool,
}

impl Card<'_> {
    fn reading(
        &self,
        body: Option<Div>,
        view: Option<AnyElement>,
        theme: &Theme,
        cx: &mut Context<Island>,
    ) -> Div {
        let banner = &self.notice.banner;
        let serial = self.scroll.serial;
        let more = self.has_more.then(|| {
            let island = cx.entity().downgrade();
            let (plugin, id, revision) = (banner.plugin.clone(), banner.id.clone(), banner.revision);
            let down = Button::new("more-below", Word::MoreBelow.text(theme.lang))
                .icon("chevron-down")
                .size(Size::S)
                .on_press(move |_, cx| {
                    drop(island.update(cx, |island, cx| {
                        if island.matches_banner(&plugin, &id, revision, serial) {
                            island.page_card(cx);
                        }
                    }));
                });
            div()
                .absolute()
                .bottom_0()
                .w_full()
                .flex()
                .justify_center()
                .child(
                    div()
                        .id("next-page")
                        .rounded(theme.radius(Radius::Medium))
                        .bg(theme.colors.base)
                        .cursor_default()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(down),
                )
        });
        div()
            .relative()
            .w_full()
            .child(
                div()
                    .id("text")
                    .w_full()
                    .max_h(px(self.tallest))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll.handle)
                    .flex()
                    .flex_col()
                    .gap(unit(2.0))
                    .children(body)
                    .children(view.map(|view| {
                        div()
                            .id("view")
                            .w_full()
                            .flex_none()
                            .mt(unit(6.0))
                            .cursor_default()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(view)
                    })),
            )
            .children(more)
    }

    pub fn draw(
        &self,
        host: &dyn Host,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) -> AnyElement {
        let banner = &self.notice.banner;
        let revision = banner.revision;
        let serial = self.scroll.serial;
        let at = now(cx);
        let tone = self.notice.tone;
        let words = if banner.body.is_empty() {
            SharedString::from(banner.title.clone())
        } else {
            SharedString::from(format!("{} {}", banner.title, banner.body))
        };
        let (plugin, id) = (banner.plugin.clone(), banner.id.clone());
        let key = format!("{plugin:?} {id:?} {revision} {serial}");
        let island = cx.entity().downgrade();
        let measure = canvas(
            |_, _, _| (),
            move |bounds, (), _, cx| {
                let height = f64::from(f32::from(bounds.size.height));
                cx.defer(move |cx| {
                    drop(island.update(cx, |island, cx| island.look_at_card(serial, height, cx)));
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let close = {
            let island = cx.entity().downgrade();
            let (plugin, id) = (plugin.clone(), id.clone());
            let button = Button::icon_only("dismiss", "x", Word::Dismiss.text(theme.lang))
                .size(Size::S)
                .on_press(move |window, cx| {
                    drop(island.update(cx, |island, cx| {
                        if island.matches_banner(&plugin, &id, revision, serial) {
                            island.dismiss(&plugin, &id, window, cx);
                        }
                    }));
                });
            div()
                .id("close")
                .flex_none()
                .cursor_default()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(button)
        };
        let one_is_primary = banner.buttons.iter().any(|button| button.primary);
        let buttons: Vec<Button> = banner
            .buttons
            .iter()
            .enumerate()
            .map(|(index, button)| {
                let island = cx.entity().downgrade();
                let (plugin, id) = (plugin.clone(), id.clone());
                let action = button.action.clone();
                let first = !one_is_primary && index == 0 && !button.danger;
                let locked = button.disabled || (button.after_reading && !self.is_read)
                    || !self.scroll.is_ready(button, at);
                let asking = self.asking == Some(button);
                let style = if button.primary || first {
                    ButtonStyle::Primary
                } else {
                    ButtonStyle::Plain
                };
                let tone = if button.danger || asking {
                    Tone::Danger
                } else {
                    Tone::Plain
                };
                let name = SharedString::from(format!("answer {key} {action} {locked}"));
                let label = if asking { &button.confirm } else { &button.label };
                let offered = button.clone();
                Button::new((name, index), label.clone())
                    .busy(button.busy)
                    .style(style)
                    .tone(tone)
                    .shortcut(Keys::system_wide(&button.shortcut).shown())
                    .disabled(locked)
                    .size(Size::S)
                    .on_press(move |window, cx| {
                        drop(island.update(cx, |island, cx| {
                            if island.matches_banner(&plugin, &id, revision, serial) {
                                island.press_answer(&offered, window, cx);
                            }
                        }));
                    })
            })
            .collect();
        let view = banner
            .has_view
            .then(|| host.banner(&plugin, &id, window, cx));
        let title = div()
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::SEMIBOLD)
            .child(banner.title.clone());
        let body = (!banner.body.is_empty()).then(|| {
            div()
                .w_full()
                .flex_none()
                .text_size(theme.text_size(Size::S))
                .line_height(theme.line_height(Size::S))
                .text_color(theme.colors.dim)
                .line_clamp(3)
                .child(banner.body.clone())
        });
        let has_text = body.is_some() || view.is_some();
        let reading = self.reading(body, view, theme, cx);
        let more = (self.more > 0).then(|| {
            div()
                .flex_none()
                .text_size(theme.text_size(Size::Xs))
                .text_color(theme.colors.faint)
                .child(more_banners(self.more, theme.lang))
        });
        let has_foot = !buttons.is_empty() || more.is_some();
        let foot = has_foot.then(|| {
            let buttons = (!buttons.is_empty()).then(|| {
                div()
                    .id("buttons")
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(theme.space(Size::M))
                    .cursor_default()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .children(buttons)
            });
            div()
                .w_full()
                .mt(unit(6.0))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(theme.space(Size::M))
                .children(buttons)
                .child(div().flex_1())
                .children(more)
        });
        let icon = self.notice.icon.clone().map(|icon| {
            let paint = if tone == Tone::Plain {
                Tone::Accent
            } else {
                tone
            };
            div()
                .flex_none()
                .size(unit(32.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme.radius(Radius::Medium))
                .bg(theme.wash(paint))
                .child(Icon::new(icon).size(Size::M).paint(paint))
        });
        let one_line = !has_text && foot.is_none();
        let live = if banner.stays() {
            Live::Assertive
        } else {
            Live::Polite
        };
        let role = if self.can_open {
            Role::Button
        } else if banner.stays() {
            Role::Alert
        } else {
            Role::Status
        };
        lettered(theme)
            .id(SharedString::from(format!("banner {key}")))
            .role(role)
            .aria_label(words)
            .a11y_synthetic_children(move |tree| tree.parent_node().set_live(live))
            .w(px(self.width))
            .flex()
            .map(|made| {
                if one_line {
                    made.items_center()
                } else {
                    made.items_start()
                }
            })
            .gap(theme.space(Size::L))
            .when(self.inside_panel, |made| {
                made.p(theme.space(Size::L))
                    .rounded(theme.radius(Radius::Large))
                    .bg(theme.colors.card)
                    .shadow(edged(theme.colors.edge))
            })
            .when(!self.inside_panel, |made| {
                let (above, below) = if one_line { (10.0, 10.0) } else { (12.0, 16.0) };
                let above = below_notch(self.notch).unwrap_or_else(|| unit(above).into());
                made.px(unit(18.0)).pt(above).pb(unit(below))
            })
            .when(self.can_open, |made| {
                let focus = theme.colors.focus;
                let press = window.use_keyed_state(
                    SharedString::from(format!("press {key}")),
                    cx,
                    |_, _| CardPress::default(),
                );
                let (down, moving, up) = (press.clone(), press.clone(), press.clone());
                made.tab_index(0)
                    .rounded(theme.radius(Radius::Large))
                    .focus_visible(move |style| style.shadow(edged(focus)))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, move |event, _, cx| {
                        down.update(cx, |press, _| {
                            *press = CardPress {
                                from: Some(event.position),
                                moved: false,
                            };
                        });
                    })
                    .on_mouse_move(move |event: &MouseMoveEvent, _, cx| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            moving.update(cx, |press, _| {
                                if press.from.is_some_and(|from| dragged(from, event.position)) {
                                    press.moved = true;
                                }
                            });
                        }
                    })
                    .on_mouse_up(MouseButton::Left, move |event: &MouseUpEvent, _, cx| {
                        up.update(cx, |press, _| {
                            if press.from.is_some_and(|from| dragged(from, event.position)) {
                                press.moved = true;
                            }
                        });
                    })
                    .on_click(cx.listener(move |island, click: &ClickEvent, window, cx| {
                        let moved = !click.is_keyboard()
                            && press.update(cx, |press, _| std::mem::take(press).moved);
                        if moved || island.was_dragged(click) {
                            return;
                        }
                        cx.stop_propagation();
                        if island.matches_banner(&plugin, &id, revision, serial) {
                            island.open_banner(&plugin, &id, window, cx);
                        }
                    }))
            })
            .children(icon)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(unit(2.0))
                    .child(title)
                    .when(has_text, |made| made.child(reading))
                    .children(foot),
            )
            .child(close)
            .child(measure)
            .into_any_element()
    }
}
