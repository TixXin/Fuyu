use app_kit::{
    Draw, Radius, Size, Theme, Tone,
    button::Button,
    empty::{Empty, EmptyKind},
    icon::Icon,
    input::draw,
    stack::Stack,
    stage,
    text::Text,
    unit,
};
use gpui::{
    AnyElement, Context, DefiniteLength, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Window, WindowControlArea,
    div, prelude::FluentBuilder, px, transparent_black,
};

use super::{CloseWindow, MinimizeWindow, SettingsWindow, ZoomWindow};
use crate::{
    Word,
    pages::{CHANGED, GROUPS, MARKET, OVERVIEW, PLUGIN_SETTINGS, PLUGINS, Page, SHORTCUTS, TROUBLE},
};

const NARROW: f32 = 640.0;
const WIDE: f32 = 840.0;
const NAMES: f32 = 200.0;
const SIDE: f32 = 208.0;
const RAIL: f32 = 48.0;
const TOP: f32 = 40.0;
const WIDEST: f32 = 720.0;
const ITEM: f32 = 30.0;
const LIGHTS: f32 = 88.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Room {
    Narrow,
    Middle,
    Wide,
}

pub fn glass() -> Draw {
    draw(|_, _| {
        Icon::new("search")
            .size(Size::S)
            .paint(Tone::Dim)
            .into_any_element()
    })
}

impl SettingsWindow {
    fn top(&self, window: &Window, theme: &Theme) -> impl IntoElement {
        let lang = self.lang;
        let mac = cfg!(target_os = "macos");
        let (size, word) = if window.is_maximized() {
            ("copy", Word::Restore)
        } else {
            ("square", Word::Maximize)
        };
        let button = |icon: &'static str, word: Word, press: fn(&mut Window)| {
            Button::icon_only(icon, icon, word.shared(lang))
                .on_press(move |window, _| press(window))
        };
        div()
            .id("top")
            .flex_none()
            .w_full()
            .h(unit(TOP))
            .flex()
            .items_center()
            .child(
                div()
                    .id("grip")
                    .window_control_area(WindowControlArea::Drag)
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .pl(if mac {
                        DefiniteLength::from(px(LIGHTS))
                    } else {
                        unit(16.0).into()
                    })
                    .child(
                        Text::plain("name", Word::Settings.shared(lang))
                            .size(Size::S)
                            .paint(Tone::Dim),
                    ),
            )
            .when(!mac, |made| {
                made.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(theme.space(Size::Xs))
                        .pr(theme.space(Size::M))
                        .child(button("minus", Word::Minimize, |window| {
                            window.minimize_window();
                        }))
                        .child(button(size, word, |window| window.zoom_window()))
                        .child(button("x", Word::Close, Window::remove_window)),
                )
            })
    }

    fn item(
        &self,
        page: &'static Page,
        narrow: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let picked = self.query.is_empty() && self.page == page.id;
        let title = page.title(self.lang);
        let this = cx.entity().downgrade();
        if narrow {
            return Button::icon_only(page.id, page.icon, title)
                .tone(if picked { Tone::Accent } else { Tone::Plain })
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.turn(page.id, None, window, cx));
                })
                .into_any_element();
        }
        let colors = theme.colors;
        div()
            .id(page.id)
            .role(Role::Tab)
            .aria_label(title.clone())
            .aria_selected(picked)
            .focusable()
            .tab_stop(true)
            .flex_none()
            .w_full()
            .h(unit(ITEM))
            .px(theme.space(Size::M))
            .flex()
            .items_center()
            .gap(theme.space(Size::M))
            .rounded(theme.radius(Radius::Small))
            .border_1()
            .border_color(if picked {
                colors.edge_on
            } else {
                transparent_black()
            })
            .focus_visible(move |style| style.border_color(colors.focus))
            .cursor_pointer()
            .map(|made| {
                if picked {
                    made.bg(theme.wash(Tone::Accent))
                        .font_weight(FontWeight::SEMIBOLD)
                } else {
                    made.hover(move |style| style.bg(colors.hover).border_color(colors.edge_over))
                }
            })
            .child(Icon::new(page.icon).size(Size::S).paint(if picked {
                Tone::Accent
            } else {
                Tone::Dim
            }))
            .child(div().flex_1().min_w_0().truncate().child(title))
            .on_click(move |_, window, cx| {
                let _ = this.update(cx, |this, cx| this.turn(page.id, None, window, cx));
            })
            .into_any_element()
    }

    fn side(&self, narrow: bool, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let lang = self.lang;
        let groups = GROUPS.iter().enumerate().map(|(at, group)| {
            let items: Vec<_> = group
                .pages
                .iter()
                .filter(|page| page.is_listed(&self.facts))
                .map(|page| self.item(page, narrow, theme, cx))
                .collect();
            let title = group.title(lang);
            Stack::new(("group", at))
                .gap(Size::Xs)
                .when(!title.is_empty() && !narrow, |made| {
                    made.child(
                        div()
                            .px(theme.space(Size::M))
                            .child(Text::plain("title", title).size(Size::S).paint(Tone::Dim)),
                    )
                })
                .children(items)
        });
        let groups = Stack::new("groups").gap(Size::Xl).children(groups);
        div()
            .id("side")
            .role(Role::TabList)
            .aria_label(Word::Pages.shared(lang))
            .flex_none()
            .h_full()
            .w(unit(if narrow { RAIL } else { SIDE }))
            .px(theme.space(if narrow { Size::S } else { Size::M }))
            .pb(theme.space(Size::M))
            .flex()
            .flex_col()
            .gap(theme.space(Size::L))
            .when(!narrow, |made| {
                made.child(div().flex_none().child(self.search.clone()))
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(Stack::new("scroll").scrolls(true).child(groups)),
            )
    }

    fn nothing(&self) -> Option<AnyElement> {
        let empty = self.loaded && self.shown().sections(&self.now()).is_empty();
        let (title, hint) = match self.page {
            CHANGED => (Word::ChangedNothing, Some(Word::ChangedHint)),
            PLUGIN_SETTINGS => (Word::Nothing, Some(Word::NothingHint)),
            SHORTCUTS => (Word::ShortcutsNothing, None),
            _ => return None,
        };
        empty.then(|| {
            let made = Empty::new("none", EmptyKind::Nothing, title.shared(self.lang));
            match hint {
                Some(hint) => made.hint(hint.shared(self.lang)),
                None => made,
            }
            .into_any_element()
        })
    }

    fn content(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        match self.page {
            OVERVIEW => self.overview(cx),
            PLUGINS => self.plugins(theme, cx),
            MARKET => self.market(theme, cx),
            TROUBLE => self.trouble(theme, cx),
            _ => self
                .nothing()
                .unwrap_or_else(|| self.form.clone().into_any_element()),
        }
    }

    fn body(&self, room: Room, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let narrow = room == Room::Narrow;
        let lang = self.lang;
        let page = self.shown();
        let help = page.help(lang);
        let head = Stack::new("head")
            .gap(Size::Xs)
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .aria_label(page.title(lang))
                    .child(
                        Text::plain("title", page.title(lang))
                            .size(Size::Xl)
                            .bold(true),
                    ),
            )
            .when(!help.is_empty(), |made| {
                made.child(Text::plain("help", help).size(Size::S).paint(Tone::Dim))
            });
        let problem = self.problem.clone().map(|why| {
            div()
                .id("problem")
                .role(Role::Alert)
                .aria_label(why.clone())
                .text_color(theme.colors.warn)
                .child(why)
        });
        let searching = !self.query.is_empty();
        let shown = if searching {
            div()
                .flex_1()
                .min_h_0()
                .px(theme.space(Size::Xl))
                .pb(theme.space(Size::M))
                .child(
                    div()
                        .size_full()
                        .max_w(unit(WIDEST))
                        .child(self.found.clone()),
                )
        } else if room == Room::Wide && self.has_names() {
            let inside = Stack::new("page")
                .gap(Size::Xl)
                .children(problem)
                .child(self.content(theme, cx));
            let form = Stack::new("body").scrolls_by(self.scroll.clone()).child(
                div()
                    .w_full()
                    .max_w(unit(WIDEST))
                    .px(theme.space(Size::Xl))
                    .pb(theme.space(Size::Xl))
                    .child(inside),
            );
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(theme.space(Size::L))
                .child(div().flex_none().px(theme.space(Size::Xl)).child(head))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .flex()
                        .child(
                            div()
                                .flex_none()
                                .h_full()
                                .w(unit(NAMES))
                                .pl(theme.space(Size::M))
                                .pb(theme.space(Size::M))
                                .children(self.names(room, cx)),
                        )
                        .child(div().flex_1().min_w_0().h_full().child(form)),
                )
        } else {
            let inside = Stack::new("page")
                .gap(Size::Xl)
                .child(head)
                .children(problem)
                .children(self.names(room, cx))
                .child(self.content(theme, cx));
            div().flex_1().min_h_0().child(
                Stack::new("body").scrolls_by(self.scroll.clone()).child(
                    div()
                        .w_full()
                        .max_w(unit(WIDEST + 32.0))
                        .px(theme.space(Size::Xl))
                        .pb(theme.space(Size::Xl))
                        .child(inside),
                ),
            )
        };
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap(theme.space(Size::M))
            .when(narrow, |made| {
                made.child(
                    div()
                        .flex_none()
                        .px(theme.space(Size::Xl))
                        .child(self.search.clone()),
                )
            })
            .child(shown)
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let held = event.keystroke.modifiers;
        let alone = !held.modified();
        match event.keystroke.key.as_str() {
            "f" | "k" if held.secondary(cx) && !held.shift && !held.alt => {
                self.start_search(window, cx);
            }
            "escape" if alone && !self.query.is_empty() => {
                self.turn(self.page, self.first.clone(), window, cx);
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
        let wide = f32::from(window.viewport_size().width) / f32::from(window.rem_size()) * 16.0;
        let room = match wide {
            wide if wide < NARROW => Room::Narrow,
            wide if wide < WIDE => Room::Middle,
            _ => Room::Wide,
        };
        let frame = div()
            .id("settings")
            .track_focus(&self.handle)
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.colors.base)
            .child(self.top(window, &theme))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .child(self.side(room == Room::Narrow, &theme, cx))
                    .child(self.body(room, &theme, cx)),
            );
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
