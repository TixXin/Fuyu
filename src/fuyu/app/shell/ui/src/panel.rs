mod focus;

use std::{cell::Cell, rc::Rc};

use app_kit::{
    Reached, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    empty::{Empty, EmptyKind},
    glass::Glassed,
    icon::Icon,
    lively, scope, unit,
};
use app_shell_core::{pages::nearby::Near, place::Notch};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, Context, FocusHandle, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Pixels, RenderOnce, Role, ScrollHandle, SharedString, SpringAnimation,
    StatefulInteractiveElement, Styled, Window, canvas, div, prelude::FluentBuilder, px, relative,
    size, transparent_black,
};

use crate::{
    banner::Card,
    host::{Deed, Host, PageEntry, RetryOffer, Standing},
    island::{Island, UpdateCue},
    letters::lettered,
    tabs::tabs,
    words::{Word, turn_to},
};

const INSETS: (f32, f32) = (6.0, 14.0);
const GAP: f32 = 14.0;
pub(crate) const BETWEEN: f32 = 6.0;
const CAPSULE: gpui::Size<f32> = size(18.0, 40.0);
const ARROW_GAP: f32 = 4.0;
const NEARBY: f32 = 0.6;
const NUDGE: f32 = 4.0;
const BESIDE_NOTCH: f32 = 8.0;
const HALF_HANDLE: f32 = 48.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pulse {
    pub forward: bool,
    pub number: u32,
    pub lit: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActionPlace {
    ByControls,
    ByTabs,
    BelowCamera,
}

pub(crate) struct HeaderRow {
    pub items: Vec<AnyElement>,
    pub tabs: f32,
    pub place: ActionPlace,
}

pub(crate) fn header_inset(radius: f32, circle: f32, scale: f32) -> f32 {
    (radius - circle / 2.0).clamp(INSETS.0 * scale, INSETS.1 * scale)
}

pub(crate) fn camera_width(notch: Notch) -> f32 {
    notch.width as f32 + 2.0 * BESIDE_NOTCH
}

pub struct Panel<'a> {
    pub width: f32,
    pub height: f32,
    pub pages: Vec<&'a PageEntry>,
    pub active: Option<&'a PageEntry>,
    pub card: Option<Card<'a>>,
    pub headers: HeaderRow,
    pub beside: Option<[&'a PageEntry; 2]>,
    pub near: Option<Near>,
    pub pulse: Option<Pulse>,
    pub turned: bool,
    pub scroll: &'a ScrollHandle,
    pub notch: Option<Notch>,
    pub share: f32,
    pub scale: f32,
    pub radius: f32,
    pub locked: bool,
    pub update_cue: Option<&'a UpdateCue>,
    pub glass: bool,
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
    pub(crate) fn inset(&self, theme: &Theme, rem: Pixels) -> f32 {
        let circle = f32::from(theme.control_height(Size::M).to_pixels(rem));
        let radius = self.radius.min(self.height / 2.0).min(self.width / 2.0);
        header_inset(radius, circle, self.scale)
    }

    fn header_height(&self, theme: &Theme, rem: Pixels) -> f32 {
        let circle = f32::from(theme.control_height(Size::M).to_pixels(rem));
        let least = self.notch.map_or(0.0, |notch| notch.height as f32);
        let controls = self.inset(theme, rem) + circle;
        if self.headers.place == ActionPlace::BelowCamera { least + controls } else { controls.max(least) }
    }

    pub fn draw(
        mut self,
        host: &dyn Host,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) -> (AnyElement, bool) {
        let rem = window.rem_size() * self.scale;
        let inset = self.inset(theme, rem);
        let above = self.header_height(theme, rem);
        let header = self.header(theme, (above, inset), cx);
        let height = (self.height - above).max(0.0);
        let row = f32::from(theme.control_height(Size::M).to_pixels(rem));
        let must_read = self.card.as_ref().is_some_and(|card| card.notice.banner.buttons.iter().any(|button| button.after_reading));
        let is_tight = self.card.is_some() && height < 6.0 * row;
        let foot = self.active.filter(|page| page.standing == Standing::Ready).and_then(|page| host.page_foot(page, window, cx));
        let clear = if foot.is_some() { f32::from(theme.space(Size::S).to_pixels(rem)) } else { 0.0 };
        let (gap, bottom) = if is_tight {
            (
                f32::from(theme.space(Size::S).to_pixels(rem)),
                f32::from(theme.space(Size::M).to_pixels(rem)),
            )
        } else if must_read {
            (GAP * self.share, inset + f32::from(theme.space(Size::Xl).to_pixels(rem)))
        } else {
            (GAP * self.share, inset + row + clear)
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
        let body = (!alone).then(|| self.body(host, theme, (left, inset), &focus, window, cx));
        let has_footer = !is_tight && !must_read;
        let foot = foot.filter(|_| has_footer && !alone).map(|foot| self.foot(foot, inset, row, cx));
        let footer = has_footer.then(|| footer(theme, self.locked, self.update_cue, inset, cx));
        let drawn = panel
            .relative()
            .w(px(self.width))
            .h(px(self.height))
            .px(px(inset))
            .pb(px(bottom))
            .flex()
            .flex_col()
            .gap(px(gap))
            .child(header)
            .children(card.map(|card| {
                div()
                    .flex_none()
                    .on_drop(|_: &gpui::ExternalPaths, _, _| {})
                    .child(card.element)
            }))
            .children(body)
            .children(foot)
            .children(footer)
            .into_any_element();
        (drawn, !alone)
    }

    fn foot(&self, foot: AnyElement, inset: f32, tall: f32, cx: &mut Context<Island>) -> AnyElement {
        let most = (self.width / 2.0 - inset - HALF_HANDLE * self.scale).max(0.0);
        div()
            .absolute()
            .left(px(inset))
            .bottom(px(inset))
            .h(px(tall))
            .max_w(px(most))
            .flex()
            .items_center()
            .on_children_prepainted(protect(cx.weak_entity(), |row| row))
            .child(foot)
            .into_any_element()
    }

    fn arrow(&self, forward: bool, side: f32, theme: &Theme, cx: &mut Context<Island>) -> Option<AnyElement> {
        let page = self.beside?[usize::from(forward)];
        let (id, icon) = if forward {
            ("next", "chevron-right")
        } else {
            ("previous", "chevron-left")
        };
        let pulse = self.pulse.filter(|pulse| pulse.forward == forward);
        let near = self.near.filter(|near| near.forward == forward);
        let shown = match (pulse, near) {
            (Some(Pulse { lit: true, .. }), _) | (_, Some(Near { over: true, .. })) => 1.0,
            (_, Some(_)) => NEARBY,
            _ => 0.0,
        };
        let sign = Icon::new(icon).size(Size::Xs).paint(Tone::Plain);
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
        let scale = self.scale * self.share;
        let width = CAPSULE.width * scale;
        let height = CAPSULE.height * scale;
        let offset = ARROW_GAP * scale - side;
        let glass = self.glass && !theme.contrast;
        let (hover, focus, edge, over) = (
            theme.colors.press,
            theme.colors.focus,
            if theme.contrast { theme.colors.edge } else { theme.colors.line },
            if theme.contrast { theme.colors.edge_over } else { theme.colors.line_strong },
        );
        let arrow = div()
            .id(id)
            .role(Role::Button)
            .aria_label(turn_to(forward, &page.title, theme.lang))
            .tab_index(0).tab_stop(lively(cx))
            .absolute()
            .top(relative(0.5))
            .mt(px(-height / 2.0))
            .w(px(width))
            .h(px(height))
            .map(|made| {
                if forward {
                    made.right(px(offset))
                } else {
                    made.left(px(offset))
                }
            })
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .cursor_pointer()
            .map(|made| {
                if glass {
                    made.border_color(transparent_black())
                        .glassed(theme, app_kit::glass::pane(theme))
                } else {
                    made.bg(theme.colors.surface)
                        .border_color(edge)
                        .hover(move |style| style.bg(hover).border_color(over))
                }
            })
            .focus_visible(move |style| style.opacity(1.0).border_color(focus))
            .child(sign)
            .on_activate(cx.listener(move |island, _, window, cx| {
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
        (height, inset): (f32, f32),
        cx: &mut Context<Island>,
    ) -> AnyElement {
        let circle = theme.control_height(Size::M);
        let room = self.headers.tabs;
        let top = if self.headers.place == ActionPlace::BelowCamera {
            inset + self.notch.map_or(0.0, |notch| notch.height as f32)
        } else {
            inset
        };
        let island = cx.entity().downgrade();
        let folding = island.clone();
        let fold = Button::icon_only("fold", "chevron-up", Word::Fold.text(theme.lang))
            .on_press(move |window, cx| {
                drop(folding.update(cx, |island, cx| island.fold(window, cx)));
            });
        let half = || {
            div()
                .relative()
                .h(circle)
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
        };
        let owner = self.active.map_or("", |page| page.key.as_ref());
        let controls = |id: &str| {
            circles(protect(island.clone(), |row| row))
                .id(SharedString::from(format!("header-{id}-{owner}")))
        };
        let mut pages = half()
            .child(tabs(&self.pages, self.active, room, theme, self.glass, cx))
            .on_children_prepainted(protect(island.clone(), |pages| &pages[..1]))
            .child(blank("blank", cx));
        if self.headers.place == ActionPlace::ByTabs {
            let actions = controls("left").children(self.headers.items.drain(..));
            pages = pages.child(scope(Theme::of(cx), actions).circles());
        }
        let row = div()
            .w(px(self.width - 2.0 * inset))
            .h(px(height))
            .pt(px(top))
            .flex()
            .flex_none()
            .items_start()
            .child(pages)
            .on_scroll(cx.listener(|island, event, window, cx| {
                island.page_wheel(event, true, window, cx);
            }));
        let buttons = controls("actions")
            .children(self.headers.items.drain(..))
            .child(
                Button::icon_only("tuck", "arrow-up-to-line", Word::Tuck.text(theme.lang))
                    .on_press(move |window, cx| {
                        drop(island.update(cx, |island, cx| island.tuck_away(window, cx)));
                    }),
            )
            .child(fold);
        let buttons = scope(Theme::of(cx), buttons).circles();
        match self.notch.filter(|_| self.headers.place != ActionPlace::BelowCamera) {
            Some(notch) => {
                let camera = camera_width(notch);
                row.child(div().flex_none().w(px(camera)))
                    .child(half().child(blank("blank-beside", cx)).child(buttons))
            }
            None => row.child(buttons),
        }
        .into_any_element()
    }

    fn body(
        &self,
        host: &dyn Host,
        theme: &Theme,
        (height, inset): (f32, f32),
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) -> AnyElement {
        let Some(page) = self.active else {
            return VacantPanel { island: cx.entity(), height }.into_any_element();
        };
        let initial = size(
            px(self.width - 2.0 * inset),
            px(height.max(0.0)),
        );
        let bounds = window.use_keyed_state(
            SharedString::from(format!("page-room-{}", page.key)), cx, move |_, _| (initial, initial),
        );
        let (wanted, measured) = *bounds.read(cx);
        let room = if wanted == initial { measured } else { initial };
        let ready = (page.standing == Standing::Ready && !self.turned)
            .then(|| (cx.weak_entity(), page.key.clone()));
        let filled = Rc::new(Cell::new(false));
        let drawn = Rc::clone(&filled);
        let measure = canvas(move |area, _, cx| {
            if *bounds.read(cx) != (initial, area.size) && area.size.height > px(0.0) {
                bounds.update(cx, |known, _| *known = (initial, area.size));
                if room != area.size {
                    cx.defer(move |cx| bounds.update(cx, |_, cx| cx.notify()));
                }
            }
        }, move |area, (), window, cx| {
            if drawn.get() && let Some((weak, key)) = ready && let Some(island) = weak.upgrade() {
                island.read(cx).line_body_painted(&key, area, window);
            }
        }).absolute().size_full();
        let inside = match page.standing {
            Standing::Ready => {
                let (element, body) = host.page_with_body(page, room, window, cx);
                filled.set(body);
                element
            }
            Standing::Starting => centered(Empty::new(
                "starting",
                EmptyKind::Loading,
                Word::Starting.text(theme.lang),
            ))
            .into_any_element(),
            Standing::Stuck => {
                let retry = match host.page_retry(page, cx) {
                    RetryOffer::Legacy => {
                        let (island, plugin) = (cx.entity().downgrade(), page.plugin.clone());
                        Some(
                            Button::new("retry", Word::Retry.text(theme.lang))
                                .style(ButtonStyle::Primary)
                                .on_press(move |_, cx| {
                                    let deed = Deed::Retry {
                                        plugin: plugin.clone(),
                                    };
                                    drop(island.update(cx, |island, cx| island.tell(deed, cx)));
                                }),
                        )
                    }
                    RetryOffer::Ready(action) => {
                        let (island, key) = (cx.entity().downgrade(), page.key.clone());
                        Some(
                            Button::new(("retry", action.id()), Word::Retry.text(theme.lang))
                                .style(ButtonStyle::Primary)
                                .on_press(move |window, cx| {
                                    let current = island
                                        .read_with(cx, |island, _| {
                                            island.is_open()
                                                && !island.is_hidden()
                                                && island.active_page() == Some(&key)
                                        })
                                        .unwrap_or(false);
                                    if current {
                                        action.run(window, cx);
                                    }
                                }),
                        )
                    }
                    RetryOffer::Unavailable => None,
                };
                let mut empty = Empty::new("stuck", EmptyKind::Failed, Word::Stuck.text(theme.lang));
                if let Some(retry) = retry {
                    empty = empty.hint(Word::StuckHint.text(theme.lang)).action(retry);
                }
                centered(empty).into_any_element()
            }
        };
        let page_id = SharedString::from(format!("page-{}", page.key));
        let scroller = div()
            .id(page_id)
            .track_focus(focus)
            .role(Role::TabPanel)
            .aria_label(page.title.clone())
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(-inset))
            .right(px(-inset))
            .px(px(inset))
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
            .children(self.arrow(false, inset, theme, cx))
            .children(self.arrow(true, inset, theme, cx))
            .on_children_prepainted({
                let island = cx.weak_entity();
                move |body, _, cx| {
                    drop(island.update(cx, |island, _| {
                        island.panel_controls(&body[2..]);
                        island.panel_arrows(&body[2..]);
                    }));
                }
            })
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
                    drop(island.update(cx, |island, cx| island.host().page_order_wanted(cx)));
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

fn circles(told: impl Fn(Vec<Bounds<Pixels>>, &mut Window, &mut App) + 'static) -> gpui::Div {
    div().flex().flex_none().items_center().gap(unit(BETWEEN)).on_children_prepainted(told)
}

fn footer(theme: &Theme, locked: bool, update_cue: Option<&UpdateCue>, inset: f32, cx: &mut Context<Island>) -> impl IntoElement + use<> {
    let island = cx.weak_entity();
    let asking = island.clone();
    let locking = island.clone();
    let updating = island.clone();
    let ask = move |_: &mut Window, cx: &mut App| {
        drop(asking.update(cx, |island, cx| island.ask_settings(cx)));
    };
    let (icon, says, style) = if locked {
        ("lock", Word::Unlock, ButtonStyle::Primary)
    } else {
        ("lock-open", Word::LockOpen, ButtonStyle::Ghost)
    };
    let lock = Button::icon_only("lock", icon, says.text(theme.lang)).style(style).on_press(move |window, cx| {
        drop(locking.update(cx, |island, cx| island.toggle_lock(window, cx)));
    });
    let pill = update_cue.map(|cue| {
        let label = if cue.version.is_empty() {
            cue.label.clone()
        } else {
            SharedString::from(format!("v{}", cue.version))
        };
        Button::new("panel-update", label)
            .icon(cue.icon)
            .name(cue.label.clone())
            .size(Size::S)
            .style(ButtonStyle::Plain)
            .tone(cue.tone)
            .on_press(move |_, cx| {
                drop(updating.update(cx, |island, cx| island.ask_update(cx)));
            })
    });
    let gear = div()
        .relative()
        .child(Button::icon_only("settings", "settings", Word::Settings.text(theme.lang)).on_press(ask))
        .when_some(update_cue, |wrap, cue| {
            wrap.child(
                div()
                    .absolute()
                    .top(unit(3.0))
                    .right(unit(3.0))
                    .size(unit(7.0))
                    .rounded_full()
                    .bg(theme.tone(cue.tone)),
            )
        });
    let buttons = circles(protect(island, |row| row))
        .children(pill)
        .child(lock)
        .child(gear);
    div().absolute().right(px(inset)).bottom(px(inset)).child(scope(Theme::of(cx), buttons).circles())
}

fn blank(id: &'static str, cx: &mut Context<Island>) -> impl IntoElement + use<> {
    let owner = cx.weak_entity();
    div()
        .on_children_prepainted(move |_, _, cx| {
            drop(owner.update(cx, |island, cx| island.check_header_press(cx)));
        })
        .id(id)
        .h_full()
        .flex_1()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |island, event, window, cx| island.header_down(id, event, window, cx)),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(move |island, _, _, _| island.cancel_header_press(id)),
        )
        .on_click(cx.listener(move |island, click, window, cx| island.header_clicked(id, click, window, cx)))
}

fn centered(inside: impl IntoElement) -> gpui::Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(inside)
}
