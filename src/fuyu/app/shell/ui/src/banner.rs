mod intent;
mod keys;
mod labels;
mod layout;
mod receipt;
mod spoken;

pub(crate) use keys::{AnswerKey, local_keys};
pub(crate) use labels::{actions, for_display};

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

pub(crate) use intent::answer_words;
use intent::{Hovered, Reason, close_name};
use layout::Layout;
use app_kit::{
    Radius, Size, Theme, Tip, Tone,
    button::{Button, ButtonStyle},
    icon::Icon,
    unit,
};
use app_shell_core::{
    arbiter::banner::{Banner, Button as Answer},
    place::{Notch, starts_drag},
};
use gpui::{
    AnyElement, BoxShadow, ClickEvent, Context, DefiniteLength, Div, FontWeight, Hsla,
    InteractiveElement, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement,
    Pixels, Point, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window,
    accesskit::Live, canvas, div, prelude::FluentBuilder, px,
};

use crate::{
    host::{AnswerOutcome, Host, Notice},
    island::Island,
    letters::lettered,
    words::{Word, more_banners},
};

pub const WIDTH: f64 = 420.0;
const UNDER_NOTCH: f32 = 8.0;

pub(crate) fn below_notch(notch: Option<Notch>) -> Option<DefiniteLength> {
    notch.map(|notch| px(notch.height as f32 + UNDER_NOTCH).into())
}

fn answer_button(
    id: impl Into<gpui::ElementId>,
    button: &Answer,
    label: &str,
    key: Option<&AnswerKey>,
) -> Button {
    let answer = Button::new(id, label.to_owned()).busy(button.busy).size(Size::S);
    match key {
        Some(key) => key.apply(answer),
        None => answer,
    }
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
    pub keys: Vec<AnswerKey>,
    pub query: Option<crate::AnswerRequest>,
    pub shown_at: Option<Instant>,
    pub read_at: Option<Instant>,
}

impl CardScroll {
    pub fn ready_at(&self, button: &Answer) -> Option<Instant> {
        let start = if button.after_reading { self.read_at } else { self.shown_at };
        start?.checked_add(Duration::from_millis(button.delay_ms.into()))
    }

    pub fn is_ready(&self, button: &Answer, at: Instant) -> bool {
        self.ready_at(button).is_some_and(|until| at >= until)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct AnswerSlot {
    pub plugin: String,
    pub id: String,
    revision: u64,
    serial: u64,
    index: usize,
    pub button: Answer,
}

impl AnswerSlot {
    pub fn new(banner: &Banner, serial: u64, index: usize, button: &Answer) -> Self {
        Self {
            plugin: banner.plugin.clone(),
            id: banner.id.clone(),
            revision: banner.revision,
            serial,
            index,
            button: button.clone(),
        }
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn matches(&self, banner: &Banner, serial: u64) -> bool {
        self.serial == serial && self.revision == banner.revision
            && banner.is(&self.plugin, &self.id)
            && banner.buttons.get(self.index) == Some(&self.button)
    }
}

#[derive(Clone, Copy)]
pub struct Card<'a> {
    pub notice: &'a Notice,
    pub more: usize,
    pub width: f32,
    pub inside_panel: bool,
    pub notch: Option<Notch>,
    pub scroll: &'a CardScroll,
    pub has_more: bool,
    pub is_read: bool,
    pub asking: Option<&'a Rc<AnswerSlot>>,
    pub can_open: bool,
    pub answered: Option<Option<AnswerOutcome>>,
}

impl Card<'_> {
    fn is_answered(&self) -> bool {
        !matches!(self.answered, None | Some(Some(AnswerOutcome::NotQueued)))
    }

    fn next_page(&self, theme: &Theme, icon_only: bool, cx: &mut Context<Island>) -> AnyElement {
        let banner = &self.notice.banner;
        let serial = self.scroll.serial;
        let island = cx.entity().downgrade();
        let (plugin, id, revision) = (banner.plugin.clone(), banner.id.clone(), banner.revision);
        let label = Word::MoreBelow.text(theme.lang);
        let down = if icon_only {
            Button::icon_only("more-below", "chevron-down", label).style(ButtonStyle::Plain)
        } else {
            Button::new("more-below", label).icon("chevron-down")
        };
        let down = down.size(Size::Xs).on_press(move |_, cx| {
            drop(island.update(cx, |island, cx| {
                if island.matches_banner(&plugin, &id, revision, serial) {
                    island.page_card(cx);
                }
            }));
        });
        div()
            .id("next-page")
            .flex_none()
            .cursor_default()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(down)
            .into_any_element()
    }

    fn reading(
        &self,
        layout: &Layout,
        body: Option<Div>,
        view: Option<AnyElement>,
        foot: Option<Div>,
    ) -> AnyElement {
        div()
            .id("text")
            .w_full()
            .flex_none()
            .max_h(px(layout.reader))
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
                    .mt(unit(if layout.compact { 2.0 } else { 6.0 }))
                    .cursor_default()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(view)
            }))
            .children(foot)
            .into_any_element()
    }

    fn draw(
        &self,
        layout: &Layout,
        host: Option<&dyn Host>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) -> AnyElement {
        let banner = &self.notice.banner;
        let revision = banner.revision;
        let serial = self.scroll.serial;
        let at = cx.background_executor().now();
        let tone = self.notice.tone;
        let words = if banner.body.is_empty() {
            SharedString::from(banner.title.clone())
        } else {
            SharedString::from(format!("{} {}", banner.title, banner.body))
        };
        let (plugin, id) = (banner.plugin.clone(), banner.id.clone());
        let key = format!("{plugin:?} {id:?} {revision} {serial}");
        let island = cx.entity().downgrade();
        let line = theme.line_height(Size::M);
        let scroll_buttons = layout.scroll_buttons;
        let measure = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let clip = window.content_mask().bounds;
                let line = f64::from(f32::from(line.to_pixels(window.rem_size())));
                let height = f64::from(f32::from(bounds.size.height));
                cx.defer(move |cx| {
                    drop(island.update(cx, |island, cx| {
                        island.look_at_card(serial, height, clip, line, scroll_buttons, cx)
                    }));
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let action = layout.close_action.clone();
        let close_label = &layout.close_name;
        let guidance = window.use_keyed_state(
            SharedString::from(format!("guidance {key}")),
            cx,
            |_, cx| (cx.focus_handle(), None::<Hovered>),
        );
        let (close_focus, hovered) = guidance.read(cx).clone();
        let keyboard = window.last_input_was_keyboard();
        let show_close = if keyboard {
            close_focus.contains_focused(window, cx)
        } else {
            layout.close_detail.is_some() && hovered == Some(Hovered::Close)
        };
        let track = |target| {
            let guidance = guidance.clone();
            move |inside: &bool, _: &mut Window, cx: &mut gpui::App| {
                guidance.update(cx, |(_, hovered), cx| {
                    if *inside || *hovered == Some(target) {
                        *hovered = inside.then_some(target);
                        cx.notify();
                    }
                });
            }
        };
        let close = {
            let island = cx.entity().downgrade();
            let (plugin, id) = (plugin.clone(), id.clone());
            let answers = action.is_some();
            let name = SharedString::from(format!("dismiss {key} {action:?}"));
            let button = Button::icon_only(name, "x", close_label.clone()).size(Size::S);
            let button = if layout.close_detail.is_some() { button.without_tooltip() } else { button };
            let button = button.on_press(move |window, cx| {
                drop(island.update(cx, |island, cx| {
                    if !island.matches_banner(&plugin, &id, revision, serial) {
                        return;
                    }
                    match &action {
                        Some(action) => island.answer(&plugin, &id, action, window, cx),
                        None => island.dismiss(&plugin, &id, window, cx),
                    }
                }));
            });
            div()
                .id("close")
                .track_focus(&close_focus)
                .on_hover(track(Hovered::Close))
                .flex_none()
                .cursor_default()
                .when(answers, |close| close.capture_any_mouse_down(|event, _, cx| {
                    if event.button == MouseButton::Left && event.click_count > 1 {
                        cx.stop_propagation();
                    }
                }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(button)
        };
        let one_is_primary = banner.buttons.iter().any(|button| button.primary);
        let mut hints = Vec::new();
        let mut preview = None;
        let buttons: Vec<AnyElement> = banner
            .buttons
            .iter()
            .enumerate()
            .map(|(index, button)| {
                let offered = AnswerSlot::new(banner, serial, index, button);
                let action = button.action.clone();
                let first = !one_is_primary && index == 0 && !button.danger;
                let locked = self.is_answered() || button.disabled || (button.after_reading && !self.is_read)
                    || !self.scroll.is_ready(button, at);
                let question = self.asking.cloned();
                let asking = question.as_deref() == Some(&offered);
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
                let choice = &layout.answers[index];
                let focus = choice.preview.as_ref().map(|detail| {
                    let id = SharedString::from(format!("answer detail {key} {index}"));
                    let state = window.use_keyed_state(id, cx, |_, cx| cx.focus_handle());
                    let focus = state.read(cx).clone();
                    if keyboard && self.asking.is_none() && focus.contains_focused(window, cx) {
                        preview = Some(detail);
                    }
                    focus
                });
                let label = if asking && !choice.question_above { &button.confirm } else { &choice.label };
                let shortcut = self.scroll.keys.get(index);
                let answer = answer_button((name, index), button, label, shortcut)
                    .wide(choice.width.is_some())
                    .style(style)
                    .tone(tone)
                    .disabled(locked);
                let reason = self.reason(button, at, asking)
                    .or_else(|| shortcut.and_then(AnswerKey::reason));
                if let Some(reason) = reason {
                    hints.push((index, reason));
                }
                let spoken = spoken::answer(&layout.answers, &banner.buttons, index, asking, reason, theme.lang);
                let original = if asking { &button.confirm } else { &choice.name };
                let separate_tip = spoken.name.as_ref() != original.as_str() || spoken.description.is_some();
                let answer = answer.name(spoken.name)
                    .when_some(spoken.description, Button::explain)
                    .when(separate_tip, Button::without_tooltip);
                div()
                    .id(("answer-hint", index))
                    .flex()
                    .flex_none()
                    .max_w_full()
                    .when_some(focus.as_ref(), |item, focus| item.track_focus(focus))
                    .when_some(choice.width, |item, width| item.w(px(width)))
                    .when_some(spoken.group, |item, hint| {
                        item.role(Role::Group).aria_description(hint)
                    })
                    .when(separate_tip && original != label && app_kit::lively(cx), |item| {
                        item.tip(original.clone().into(), &Theme::of(cx))
                    })
                    .on_hover(track(Hovered::Answer(index)))
                    .map(|item| Island::bind_answer(item, answer, offered, question, cx))
                    .into_any_element()
            })
            .collect();
        let caption = if show_close {
            Some(match &layout.close_detail {
                Some(detail) => detail.draw(theme),
                None => Layout::caption("", close_label.clone(), theme),
            })
        } else if self.is_answered() {
            None
        } else if let Some(detail) = preview.filter(|_| hints.iter().all(|(_, why)| why.is_shortcut())) {
            Some(detail.draw(theme))
        } else {
            let hovered = match hovered {
                Some(Hovered::Answer(index)) if !keyboard => Some(index),
                _ => None,
            };
            self.hint(&hints, hovered).map(|(index, reason)| {
                let choice = index.map(|index| &layout.answers[index]);
                if reason == Reason::Confirm
                    && let Some(detail) = choice.and_then(|choice| choice.confirmation.as_ref())
                {
                    return detail.draw(theme);
                }
                if reason.is_shortcut() {
                    if hovered == index && let Some(detail) = choice.and_then(|choice| choice.preview.as_ref()) {
                        return detail.draw(theme);
                    }
                    return Layout::caption("", reason.text(theme.lang).into(), theme);
                }
                let label = choice.map_or("", |choice| choice.label.as_str());
                let brief = layout.icon_hint && hovered.is_none()
                    && matches!(reason, Reason::Read | Reason::AtEnd);
                Layout::caption(if brief { "" } else { label }, reason.text(theme.lang).into(), theme)
            })
        };
        let icon_hint = layout.icon_hint || (caption.is_some() && layout.icon_with_caption);
        let has_text = banner.has_view || !banner.body.is_empty();
        let title = div()
            .when(layout.compact, |title| title.text_size(theme.text_size(Size::S)))
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::SEMIBOLD)
            .child(banner.title.clone());
        let title = div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(theme.space(if layout.compact { Size::Xs } else { Size::M }))
            .when(has_text || layout.scroll_buttons, |row| row.h(theme.control_height(Size::Xs)))
            .when(layout.tall, |row| row.h(theme.line_height(Size::Xs) * 2.0))
            .child(title)
            .when(self.has_more, |row| row.child(self.next_page(theme, icon_hint, cx)))
            .children(caption);
        let body = (!banner.body.is_empty()).then(|| {
            div()
                .w_full()
                .flex_none()
                .text_size(theme.text_size(Size::S))
                .line_height(theme.line_height(Size::S))
                .text_color(theme.colors.dim)
                .child(banner.body.clone())
        });
        let more = (self.more > 0).then(|| {
            div()
                .flex_none()
                .text_size(theme.text_size(Size::Xs))
                .text_color(theme.colors.faint)
                .child(more_banners(self.more, theme.lang))
        });
        let has_foot = !buttons.is_empty() || more.is_some();
        let gap = theme.space(if layout.compact { Size::Xs } else { Size::M });
        let mut foot = has_foot.then(|| {
            let buttons = (!buttons.is_empty()).then(|| {
                div()
                    .id("buttons")
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(gap)
                    .min_w_0()
                    .cursor_default()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .children(buttons)
            });
            div()
                .w_full()
                .flex_none()
                .mt(unit(if layout.compact { 2.0 } else { 6.0 }))
                .flex()
                .flex_wrap()
                .items_center()
                .gap(gap)
                .justify_between()
                .children(buttons)
                .children(more)
        });
        let reading = (has_text || layout.scroll_buttons).then(|| {
            let inside = if layout.scroll_buttons { foot.take() } else { None };
            if let Some(host) = host {
                let view = banner.has_view.then(|| host.banner(&plugin, &id, window, cx));
                self.reading(layout, body, view, inside)
            } else {
                div().flex_none().h(px(layout.reader)).into_any_element()
            }
        });
        let icon = self.notice.icon.clone().map(|icon| {
            let paint = if tone == Tone::Plain {
                Tone::Accent
            } else {
                tone
            };
            div()
                .flex_none()
                .size(if layout.compact { theme.control_height(Size::Xs) } else { unit(32.0) })
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme.radius(Radius::Medium))
                .bg(theme.wash(paint))
                .child(Icon::new(icon).size(Size::M).paint(paint))
        });
        let one_line = !has_text && !has_foot;
        let column = div().min_w_0().flex().flex_col().gap(unit(2.0));
        let receipt = self.receipt(theme, cx);
        let content = if layout.compact {
            let header = div()
                .w_full()
                .flex()
                .items_center()
                .gap(theme.space(Size::Xs))
                .children(icon)
                .child(title.flex_1())
                .child(close);
            column.w_full().child(header).children(receipt).children(reading).children(foot)
        } else {
            div()
                .w_full()
                .flex()
                .map(|made| if one_line { made.items_center() } else { made.items_start() })
                .gap(theme.space(Size::L))
                .children(icon)
                .child(column.flex_1().child(title.w_full()).children(receipt).children(reading).children(foot))
                .child(close)
        };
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
            .flex_none()
            .on_scroll(cx.listener(|island, event, window, cx| {
                cx.stop_propagation();
                island.card_scrolled(event, window, cx);
            }))
            .when(self.inside_panel, |made| {
                made.px(theme.space(if layout.compact { Size::M } else { Size::L }))
                    .py(theme.space(if layout.compact { Size::Xs } else { Size::L }))
                    .rounded(theme.radius(Radius::Large))
                    .bg(theme.colors.card)
                    .shadow(edged(theme.colors.edge))
            })
            .when(!self.inside_panel, |made| {
                let (above, below) = if one_line { (10.0, 10.0) } else { (12.0, 16.0) };
                let above = below_notch(self.notch).unwrap_or_else(|| unit(above).into());
                let side = if layout.compact { 12.0 } else { 18.0 };
                made.px(unit(side)).pt(above).pb(unit(below))
            })
            .when(self.can_open, |made| {
                let focus = theme.colors.focus;
                let press = window.use_keyed_state(
                    SharedString::from(format!("press {key}")),
                    cx,
                    |_, _| CardPress::default(),
                );
                let (down, moving, up) = (press.clone(), press.clone(), press.clone());
                let (a11y_island, a11y_plugin, a11y_id) = (cx.weak_entity(), plugin.clone(), id.clone());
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
                    .on_a11y_action(
                        gpui::accesskit::Action::Click,
                        move |_, window, cx| {
                            drop(a11y_island.update(cx, |island, cx| {
                                island.open_banner_from_reader(
                                    &a11y_plugin,
                                    &a11y_id,
                                    revision,
                                    serial,
                                    window,
                                    cx,
                                );
                            }));
                        },
                    )
            })
            .child(content)
            .child(measure)
            .into_any_element()
    }
}
