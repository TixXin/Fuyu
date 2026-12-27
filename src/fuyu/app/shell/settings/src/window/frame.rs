use app_kit::{
    Draw, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    empty::{Empty, EmptyKind},
    icon::Icon,
    input::draw,
    stack::Stack,
    stage, text::Text, unit,
};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Render, Role, StatefulInteractiveElement, Styled, Window, WindowControlArea,
    div, prelude::FluentBuilder, px,
};

use super::{CloseWindow, MinimizeWindow, SettingsWindow, ZoomWindow};
use crate::{
    Word,
    pages::{CHANGED, DEVELOPER, LAYOUT, MARKET, NOTICES, OVERVIEW, PLUGINS, PROVIDERS, TROUBLE},
};

const NARROW: f32 = 760.0;
const WIDE: f32 = 960.0;
const NAMES: f32 = 224.0;
const SIDE: f32 = 212.0;
const RAIL: f32 = 52.0;
const TOP: f32 = 52.0;
const EDGE: f32 = 8.0;
const PAD: f32 = 24.0;
const WIDEST: f32 = 720.0;

pub fn glass() -> Draw {
    draw(|_, _| Icon::new("search").paint(Tone::Dim).into_any_element())
}

fn narrow(window: &Window) -> bool {
    f32::from(window.viewport_size().width) <= NARROW
}

impl SettingsWindow {
    fn top(&self, window: &Window, side: f32, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = self.lang;
        let mac = cfg!(target_os = "macos");
        let (size, word) = if window.is_maximized() {
            ("copy", Word::Restore)
        } else {
            ("square", Word::Maximize)
        };
        let colors = theme.colors;
        let button = |icon: &'static str, word: Word, press: fn(&mut Window)| {
            div()
                .id(icon)
                .role(Role::Button)
                .aria_label(word.shared(lang))
                .w(px(46.0))
                .h(px(32.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |style| style.bg(colors.hover))
                .active(move |style| style.bg(colors.press))
                .child(Icon::new(icon))
                .on_click(move |_, window, _| press(window))
        };
        let this = cx.entity().downgrade();
        let back = if self.results.is_some() {
            Some((Word::BackToSearch, false))
        } else if narrow(window) && self.page == PLUGINS && self.detail && self.query.is_empty() {
            Some((Word::BackToList, true))
        } else {
            None
        };
        let back_width = if back.is_some() { 40.0 } else { 0.0 };
        let left = if mac { 80.0 + EDGE } else { PAD };
        let grip = side.max(120.0);
        let buttons = if mac { 0.0 } else { 3.0 * 46.0 };
        let space = f32::from(window.viewport_size().width) - grip - buttons - back_width - EDGE;
        div()
            .id("top")
            .flex_none()
            .w_full()
            .h(px(TOP))
            .flex()
            .items_center()
            .child(div()
                .id("grip")
                .window_control_area(WindowControlArea::Drag)
                .w(px(grip))
                .h_full()
                .flex_none()
                .flex()
                .items_center()
                .pl(px(left))
                .when(!narrow(window), |made| made.child(
                    Text::plain("name", Word::Settings.shared(lang)).bold(true),
                )))
            .children(back.map(|(word, list)| {
                Button::icon_only("back", "arrow-left", word.shared(lang))
                    .style(ButtonStyle::Ghost)
                    .on_press(move |window, cx| {
                        let _ = this.update(cx, |this, cx| {
                            if list {
                                this.back_to_list(window, cx);
                            } else {
                                this.back_to_results(window, cx);
                            }
                        });
                    })
            }))
            .child(div()
                .w(px(space.clamp(0.0, 360.0)))
                .min_w_0()
                .min_h(px(32.0))
                .flex()
                .items_center()
                .rounded(px(8.0))
                .bg(colors.sunken)
                .child(div().min_w_0().flex_1().child(self.search.clone()))
                .when(!self.query.is_empty(), |made| {
                    let this = cx.entity().downgrade();
                    made.child(Button::icon_only("clear", "x", Word::ClearSearch.shared(lang))
                        .style(ButtonStyle::Ghost)
                        .on_press(move |window, cx| {
                            let _ = this.update(cx, |this, cx| this.clear_search(window, cx));
                        }))
                }))
            .child(div().id("drag").window_control_area(WindowControlArea::Drag)
                .flex_1().min_w(px(EDGE)).h_full())
            .when(!mac, |made| made.child(div()
                .flex_none()
                .h_full()
                .flex()
                .child(button("minus", Word::Minimize, |window| window.minimize_window()))
                .child(button(size, word, |window| window.zoom_window()))
                .child(button("x", Word::Close, Window::remove_window))))
            .into_any_element()
    }

    fn content(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        match self.page {
            OVERVIEW => self.overview(cx),
            PLUGINS => self.plugins(theme, cx),
            MARKET => self.market(theme, cx),
            PROVIDERS => self.providers(theme, cx),
            LAYOUT => self.layout(theme, cx),
            DEVELOPER => self.developer(theme, cx),
            TROUBLE => self.trouble(theme, cx),
            NOTICES => Empty::new("notices", EmptyKind::Nothing, Word::NoNotices.shared(self.lang))
                .icon("bell").into_any_element(),
            CHANGED if self.loaded && self.shown().sections(&self.now()).is_empty() => {
                Empty::new("none", EmptyKind::Nothing, Word::ChangedNothing.shared(self.lang))
                    .hint(Word::ChangedHint.shared(self.lang)).into_any_element()
            }
            _ => self.form.clone().into_any_element(),
        }
    }

    fn body(&self, width: f32, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let problem = self.problem.clone().map(|why| {
            div().id("problem").role(Role::Alert).aria_label(why.clone())
                .text_color(theme.colors.warn).child(why)
        });
        if !self.query.is_empty() {
            return div().size_full().flex().flex_col().px(px(PAD)).pb(px(PAD))
                .children(problem)
                .child(div().flex_1().min_h_0().max_w(px(WIDEST)).child(self.found.clone()))
                .into_any_element();
        }
        let page = self.shown();
        let title = page.title(self.lang);
        let help = page.help(self.lang);
        let heading = div()
            .id("title")
            .role(Role::Heading)
            .aria_label(title.clone())
            .text_size(unit(22.0 * theme.font_scale))
            .line_height(unit(28.0 * theme.font_scale))
            .font_weight(FontWeight::SEMIBOLD)
            .child(title);
        let has_list = self.page == PLUGINS && !self.named.is_empty();
        let names = has_list && (width > NARROW || !self.detail);
        let list_only = names && width <= NARROW;
        let preview = self.has_preview();
        let beside = width >= WIDE;
        let mut body = div().size_full().flex().flex_col().px(px(PAD)).pb(px(EDGE));
        let mut parts = div().flex_1().min_h_0().w_full().flex().gap(px(PAD));
        if names {
            let list = div().h_full().child(self.names.clone());
            parts = parts.child(if list_only {
                list.flex_1().min_w_0()
            } else {
                list.flex_none().w(px(NAMES))
            });
        }
        if !list_only {
            let inside = div()
                .w_full()
                .max_w(px(WIDEST))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .pb(px(PAD))
                .when(!help.is_empty(), |made| made.child(
                    Text::plain("help", help).size(Size::M).paint(Tone::Dim),
                ))
                .child(self.content(theme, cx));
            parts = parts.child(div().flex_1().min_w_0().h_full()
                .child(Stack::new("body").scrolls_by(self.scroll.clone()).child(inside)));
        }
        body = body.child(div().flex_none().min_h(px(40.0)).child(heading)).children(problem);
        if preview && beside {
            let rail = (width * 0.28).clamp(280.0, 360.0);
            parts = parts.child(div().flex_none().w(px(rail)).child(self.preview(theme, cx)));
        }
        if preview && !beside {
            body = body.child(div().flex_1().min_h_0().relative().pt(px(76.0))
                .child(parts.h_full())
                .child(div().absolute().top_0().left_0().w_full().h(px(76.0))
                    .child(self.preview(theme, cx))));
        } else {
            body = body.child(parts);
        }
        body.into_any_element()
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.read(cx).is_focused(window, cx) && self.search.read(cx).settled(cx).is_none() {
            return;
        }
        let held = event.keystroke.modifiers;
        let alone = !held.modified();
        match event.keystroke.key.as_str() {
            "f" | "k" if held.secondary(cx) && !held.shift && !held.alt => {
                self.start_search(window, cx);
            }
            "escape" if alone && !self.query.is_empty() => self.clear_search(window, cx),
            "escape" if alone && self.results.is_some() => self.back_to_results(window, cx),
            "escape" if alone && narrow(window) && self.page == PLUGINS && self.detail => {
                self.back_to_list(window, cx);
            }
            "escape" if alone => window.remove_window(),
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        if theme.lang != self.lang {
            self.lang = theme.lang;
            cx.defer_in(window, Self::follow_language);
        }
        let width = f32::from(window.viewport_size().width);
        let side = if narrow(window) { RAIL } else { SIDE };
        let left = side + 2.0 * EDGE;
        let frame = div()
            .id("settings")
            .track_focus(&self.handle)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.colors.base)
            .child(div().absolute().top(px(TOP)).left(px(EDGE)).bottom(px(EDGE)).w(px(side))
                .child(self.side(narrow(window), &theme, cx)))
            .child(self.top(window, left, &theme, cx))
            .child(div().flex_1().min_h_0().w_full().pl(px(left))
                .child(self.body(width, &theme, cx)));
        div()
            .id("window")
            .size_full()
            .on_key_down(cx.listener(Self::key))
            .on_action(|_: &CloseWindow, window, _| window.remove_window())
            .on_action(|_: &MinimizeWindow, window, _| window.minimize_window())
            .on_action(|_: &ZoomWindow, window, _| window.zoom_window())
            .child(stage(theme, frame))
    }
}
