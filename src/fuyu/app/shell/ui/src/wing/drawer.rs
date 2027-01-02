mod drop;

use std::rc::Rc;

use app_kit::{
    Radius, Size, Theme,
    badge::with_digit,
    button::{Button, ButtonStyle},
    empty::{Empty, EmptyKind},
    icon::Icon,
    input::{EditorFocus, editor_focus},
    stage,
};
use app_shell_core::{
    pages::{
        keys::{Focus, Held, KeyAction, KeyPress, action},
        layout::Step,
        shortcut::pressed_digit,
    },
    place::Area,
    wing::{HeaderLook, View, WingSettings},
};
use gpui::{
    AnimationExt, AnyElement, App, Context, Div, Entity, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, Role, ScrollDelta, ScrollEvent, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, Window, div, prelude::FluentBuilder, px, size,
};

use super::{SideWing, WingDeed, WingHost, strip::strip, words::wing_name};
use super::source::Source;
use crate::{
    host::{PageEntry, RetryOffer, Standing},
    letters::lettered,
    window::closes_a_window,
    words::{Word, turn_to},
};

const HEADER: f32 = 40.0;
const SIDE: f32 = 14.0;
const DIGITS: &str = "Alt";

pub fn room(settings: &WingSettings) -> (f64, f64) {
    let around = (2.0 * f64::from(SIDE), f64::from(HEADER + SIDE));
    let (width, height) = (settings.drawer_width, settings.drawer_height);
    (width - around.0, height - around.1)
}

pub(super) fn page_size(at: Area) -> gpui::Size<gpui::Pixels> {
    size(
        px((at.width as f32 - 2.0 * SIDE).max(0.0)),
        px((at.height as f32 - HEADER - SIDE).max(0.0)),
    )
}

pub struct Drawer {
    wing: WeakEntity<SideWing>,
    files: drop::Files,
}

fn put(at: Area) -> Div {
    div()
        .absolute()
        .left(px(at.left as f32))
        .top(px(at.top as f32))
        .w(px(at.width as f32))
        .h(px(at.height as f32))
}

fn centered(inside: impl IntoElement) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(inside)
        .into_any_element()
}

impl Drawer {
    pub fn new(wing: &Entity<SideWing>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(wing, |_, _, cx| cx.notify()).detach();
        cx.observe_window_visibility(window, |drawer, _, window, cx| {
            drawer.files.clear();
            if window.is_visible() {
                cx.notify();
            }
        })
        .detach();
        Self {
            wing: wing.downgrade(),
            files: drop::Files::default(),
        }
    }

    pub(super) fn ask(
        &self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&mut SideWing, &mut Context<SideWing>),
    ) {
        drop(self.wing.update(cx, work));
    }

    fn key_down(&mut self, source: &Source, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(wing) = self.wing.upgrade() else {
            return;
        };
        let editor = editor_focus(window, cx);
        let focus = match editor {
            EditorFocus::Empty => Focus::EmptyText,
            EditorFocus::Filled | EditorFocus::Composing => Focus::FilledText,
            EditorFocus::Arrows => Focus::ArrowOwner,
            EditorFocus::Control => Focus::Pressable,
            EditorFocus::Floor => Focus::Nothing,
        };
        let pressed = with_digit(&event.keystroke, cx);
        let modifiers = pressed.modifiers;
        let held = Held {
            ctrl: modifiers.control,
            alt: modifiers.alt,
            shift: modifiers.shift,
            win: modifiers.platform,
        };
        let press = KeyPress {
            key: &pressed.key,
            held,
            repeat: event.is_held,
            composing: editor == EditorFocus::Composing,
            handled: false,
        };
        if press.composing {
            return;
        }
        let escapes = pressed.key == "escape" && !modifiers.modified();
        if escapes || closes_a_window(&pressed) {
            cx.stop_propagation();
            if !event.is_held {
                if escapes {
                    let layers = {
                        let wing = wing.read(cx);
                        source.current_drawer(wing, window).then(|| wing.layers.clone())
                    };
                    if layers.is_some_and(|layers| layers.dismiss(window, cx)) {
                        return;
                    }
                }
                wing.update(cx, |wing, cx| source.escape(wing, window, cx));
            }
            return;
        }
        if modifiers.secondary(cx) && pressed.key == "," && !event.is_held {
            cx.stop_propagation();
            wing.update(cx, |wing, cx| source.settings(wing, window, cx));
            return;
        }
        if let Some(digit) = pressed_digit(&pressed.key, held, event.is_held, DIGITS) {
            cx.stop_propagation();
            wing.update(cx, |wing, cx| source.turn_to(digit, wing, window, cx));
            return;
        }
        if pressed.key != "tab"
            && let Some(KeyAction::Turn(step)) = action(&press, true, focus)
        {
            cx.stop_propagation();
            wing.update(cx, |wing, cx| source.step(step, wing, window, cx));
        }
    }

    fn scrolled(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ScrollDelta::Pixels(delta) = event.delta else {
            return;
        };
        if event.modifiers.modified() {
            return;
        }
        let handle = window.window_handle();
        let (x, y) = (f64::from(f32::from(delta.x)), f64::from(f32::from(delta.y)));
        let phase = crate::island::touch_phase(event.touch_phase);
        self.ask(cx, |wing, cx| {
            let at = crate::island::now(cx);
            if !wing.shows_drawer_in(handle)
                || wing.awaits_tray_arrival()
                || wing.layers.is_open()
            {
                wing.swipe.track_inertia_phase(-x, phase, at);
                return;
            }
            if let Some(step) = wing.swipe.feed_phase(-x, -y, phase, at) {
                wing.step(step, cx);
            }
        });
    }

    fn button(
        &self,
        (id, icon): (&'static str, &'static str),
        name: impl Into<SharedString>,
        work: impl Fn(&mut SideWing, &mut Context<SideWing>) + 'static,
    ) -> Button {
        let wing = self.wing.clone();
        Button::icon_only(id, icon, name)
            .size(Size::S)
            .on_press(move |_, cx| drop(wing.update(cx, |wing, cx| work(wing, cx))))
    }

    fn header(
        &self,
        look: HeaderLook,
        page: Option<&PageEntry>,
        beside: Option<[&PageEntry; 2]>,
        pinned: bool,
        theme: &Theme,
    ) -> Div {
        let turns = beside.into_iter().flatten().zip([false, true]);
        let turns = turns.map(|(page, forward)| {
            let look = if forward {
                ("next", "chevron-right")
            } else {
                ("previous", "chevron-left")
            };
            let step = if forward { Step::Forward } else { Step::Back };
            let name = turn_to(forward, &page.title, theme.lang);
            self.button(look, name, move |wing, cx| wing.step(step, cx))
        });
        let (pin, says) = if pinned {
            ("pin-off", Word::Unpin)
        } else {
            ("pin", Word::Pin)
        };
        let title = page.map(|page| {
            let name = div().min_w_0().truncate().child(page.title.clone());
            div()
                .flex()
                .items_center()
                .min_w_0()
                .gap(theme.space(Size::S))
                .when(look != HeaderLook::Minimal, |made| {
                    made.child(Icon::new(page.icon.clone()).size(Size::M))
                })
                .when(look != HeaderLook::Icons, |made| made.child(name))
        });
        div()
            .flex_none()
            .h(px(HEADER))
            .pl(px(SIDE))
            .pr(theme.space(Size::S))
            .flex()
            .items_center()
            .gap(theme.space(Size::Xs))
            .child(div().flex_1().min_w_0().children(title))
            .children(turns)
            .child(self.button(("pin", pin), says.text(theme.lang), SideWing::pin))
            .child(self.button(
                ("settings", "settings"),
                Word::Settings.text(theme.lang),
                |wing, cx| wing.tell(WingDeed::SettingsWanted, cx),
            ))
            .child(self.button(
                ("close", "x"),
                Word::Close.text(theme.lang),
                SideWing::close,
            ))
    }

    fn nothing(&self, theme: &Theme) -> AnyElement {
        let wing = self.wing.clone();
        let open =
            Button::new("choose", Word::ChoosePages.text(theme.lang)).on_press(move |_, cx| {
                drop(wing.update(cx, |wing, cx| wing.tell(WingDeed::SettingsWanted, cx)));
            });
        centered(
            Empty::new(
                "no-pages",
                EmptyKind::Nothing,
                Word::NoWingPages.text(theme.lang),
            )
            .hint(Word::NoWingPagesHint.text(theme.lang))
            .action(open),
        )
    }

    fn not_ready(
        &self,
        opening: usize,
        page: &PageEntry,
        host: &dyn WingHost,
        theme: &Theme,
        cx: &App,
    ) -> AnyElement {
        if page.standing == Standing::Starting {
            let words = Word::Starting.text(theme.lang);
            return centered(Empty::new("starting", EmptyKind::Loading, words));
        }
        let retry = match host.page_retry(page, cx) {
            RetryOffer::Legacy => {
                let (wing, plugin) = (self.wing.clone(), page.plugin.clone());
                Some(
                    Button::new("retry", Word::Retry.text(theme.lang))
                        .style(ButtonStyle::Primary)
                        .on_press(move |_, cx| {
                            let deed = WingDeed::Retry(plugin.clone());
                            drop(wing.update(cx, |wing, cx| wing.tell(deed, cx)));
                        }),
                )
            }
            RetryOffer::Ready(action) => {
                let (wing, key, plugin) =
                    (self.wing.clone(), page.key.clone(), page.plugin.clone());
                Some(
                    Button::new(("retry", action.id()), Word::Retry.text(theme.lang))
                        .style(ButtonStyle::Primary)
                        .on_press(move |window, cx| {
                            let current = wing
                                .read_with(cx, |wing, _| {
                                    wing.shows_drawer_in(window.window_handle())
                                        && wing.openings == opening
                                        && wing.active().is_some_and(|now| {
                                            now.key == key && now.plugin == plugin
                                        })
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
        centered(empty)
    }
}

impl Render for Drawer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        self.files.begin_frame();
        let Some(entity) = self.wing.upgrade() else {
            return div().into_any_element();
        };
        let wing = entity.read(cx);
        let layers = wing.layers.clone();
        layers.clear();
        let Some(pieces) = wing.pieces.filter(|_| {
            wing.visible()
                && wing.drawer.visible()
                && wing.drawer.window() == Some(window.window_handle())
        }) else {
            return div().into_any_element();
        };
        let (edge, opening, host) = (wing.edge, wing.openings, Rc::clone(&wing.host));
        let radius = px(wing.settings.radius as f32);
        let drawn = wing.view.view() == View::Drawer;
        let source = Source::new(wing, window);
        let page = wing.active().cloned();
        let beside = wing.beside();
        let header = self.header(
            wing.settings.header,
            page.as_ref(),
            beside,
            wing.settings.side(edge).pinned,
            &theme,
        );
        let strip = pieces.strip.map(|at| (at, strip(wing, &theme)));
        let frame = wing.page_frame(&self.wing, window);
        let waiting = wing.arrival.is_some() && frame.is_none();
        let files = self.files.frame(wing, window, waiting);
        let strip = strip.map(|(at, strip)| put(at).child(strip(cx)));
        let drawer = drawn.then(|| {
            let at = pieces.drawer;
            let room = page_size(at);
            let inside = match &page {
                None => self.nothing(&theme),
                Some(page) if page.standing != Standing::Ready => {
                    self.not_ready(opening, page, &*host, &theme, cx)
                }
                Some(_) if waiting => div().into_any_element(),
                Some(page) => host.page(page, room, window, cx),
            };
            let key = page.map(|page| page.key).unwrap_or_default();
            let body = div()
                .map(|body| match &frame {
                    Some(frame) => frame.measure(body),
                    None => files.measure(body),
                })
                .id(SharedString::from(format!("side-page-{key}")))
                .role(Role::TabPanel)
                .w(room.width)
                .h(room.height)
                .mx(px(SIDE))
                .child(inside);
            let paint = files.clone();
            let arriving = frame.as_ref().map(|_| self.wing.clone());
            let body = body.with_animation(
                SharedString::from(format!("side-turn-{opening}-{key}")),
                theme.motion.enter(),
                move |body, share| {
                    let visible = frame.as_ref().filter(|_| share > 0.0);
                    body.opacity(share)
                        .when_some(visible, |body, frame| body.child(frame.finish()))
                        .when(share > 0.0, |body| body.child(paint.finish(arriving.clone())))
                },
            );
            lettered(&theme)
                .size_full()
                .flex()
                .flex_col()
                .overflow_hidden()
                .rounded(radius)
                .bg(theme.colors.base)
                .border_1()
                .border_color(theme.colors.line_strong)
                .child(header)
                .child(body)
        });
        let whole = div()
            .id("side-wing")
            .role(Role::Dialog)
            .aria_label(wing_name(edge, theme.lang))
            .relative()
            .size_full()
            .rounded(theme.radius(Radius::Large))
            .capture_any_mouse_down(cx.listener(|drawer, _, _, cx| {
                drawer.ask(cx, SideWing::touched);
            }))
            .on_scroll(cx.listener(Self::scrolled))
            .map(|whole| files.listen(whole, cx))
            .children(strip)
            .children(drawer.map(|drawer| put(pieces.drawer).child(drawer)));
        div()
            .size_full()
            .on_key_down(cx.listener(move |drawer, event, window, cx| {
                drawer.key_down(&source, event, window, cx);
            }))
            .child(stage(theme, whole).track_popups(Some(layers)))
            .into_any_element()
    }
}
