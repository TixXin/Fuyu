use std::rc::Rc;

use gpui::{AnyElement, App, InteractiveElement, IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, transparent_black};

use super::{
    editor::Editor,
    mark::{Change, INKS, Level, Tool},
    words,
};
use crate::{reach::Reached, 
    button::{Button, ButtonStyle},
    control::{Choose, Ring, Tip},
    icon::IconSource,
    theme::{Size, Theme, hex, unit},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extra {
    pub id: SharedString,
    pub icon: SharedString,
    pub name: SharedString,
}

impl Extra {
    pub fn new(id: impl Into<SharedString>, icon: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self { id: id.into(), icon: icon.into(), name: name.into() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Choose(Tool),
    Restyle(Change),
    Delete,
    Undo,
    Redo,
    Extra(SharedString),
    Cancel,
    Done,
}

fn tool_button(id: impl Into<gpui::ElementId>, icon: impl Into<IconSource>, name: impl Into<SharedString>, on: bool, act: Act, told: &Choose<Act>) -> Button {
    let told = Rc::clone(told);
    Button::icon_only(id, icon, name)
        .size(Size::S)
        .style(if on { ButtonStyle::Primary } else { ButtonStyle::Ghost })
        .on_press(move |window: &mut Window, cx: &mut App| told(act.clone(), window, cx))
}

fn gap(theme: &Theme) -> gpui::Div {
    div().flex_none().w(unit(1.0)).h(unit(18.0)).mx(theme.space(Size::Xs)).bg(theme.colors.line)
}

fn chip(theme: &Rc<Theme>, id: (&'static str, usize), name: String, on: bool, act: Act, told: &Choose<Act>, inside: impl IntoElement) -> impl IntoElement {
    let told = Rc::clone(told);
    let name = SharedString::from(name);
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(name.clone())
        .aria_selected(on)
        .focusable()
        .tab_stop(true)
        .flex_none()
        .size(theme.control_height(Size::S))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .ring(theme)
        .border(unit(1.5))
        .border_color(if on { theme.colors.accent } else { transparent_black() })
        .cursor_pointer()
        .tip(name, theme)
        .on_activate(move |_, window, cx| told(act.clone(), window, cx))
        .child(inside)
}

pub fn toolbar(theme: &Rc<Theme>, editor: &Editor, extra: &[Extra], more: Option<AnyElement>, told: &Choose<Act>) -> impl IntoElement {
    let lang = theme.lang;
    let picked = editor.picked();
    let shaped = picked.map(|mark| mark.tool()).or_else(|| editor.tool());
    let style = editor.style();
    let color = picked.map_or(style.color, |mark| mark.color);
    let level = picked.map_or(Some(style.level), |mark| mark.level(editor.scale()));
    let fill = match picked.map(|mark| &mark.kind) {
        Some(super::mark::Kind::Rect { fill, .. } | super::mark::Kind::Ellipse { fill, .. }) => *fill,
        _ => style.fill,
    };
    let boxed = match picked.map(|mark| &mark.kind) {
        Some(super::mark::Kind::Text { boxed, .. }) => *boxed,
        _ => style.boxed,
    };

    let row = || div().flex().flex_wrap().items_center().justify_center().gap(theme.space(Size::Xs)).min_w_0();
    let tools = editor.tools().iter().enumerate().map(|(at, tool)| tool_button(("tool", at), tool.icon(), words::keyed(*tool, lang), editor.tool() == Some(*tool), Act::Choose(*tool), told));
    let first = row()
        .children(tools)
        .child(gap(theme))
        .child(tool_button("undo", "undo-2", words::undo(lang), false, Act::Undo, told).repeats().disabled(!editor.can_undo()))
        .child(tool_button("redo", "redo-2", words::redo(lang), false, Act::Redo, told).repeats().disabled(!editor.can_redo()))
        .child(gap(theme))
        .children(extra.iter().enumerate().map(|(at, extra)| tool_button(("extra", at), IconSource::Name(extra.icon.clone()), extra.name.clone(), false, Act::Extra(extra.id.clone()), told)))
        .children(more)
        .child(tool_button("cancel", "x", words::cancel(lang), false, Act::Cancel, told))
        .child(tool_button("done", "check", words::done(lang), true, Act::Done, told));

    let second = shaped.map(|tool| {
        let levels = tool.leveled().then(|| {
            Level::ALL.into_iter().enumerate().map(|(at, one)| {
                let dot = div().size(unit(5.0 + at as f32 * 4.0)).rounded_full().bg(theme.colors.text);
                chip(theme, ("level", at), words::level(one, lang).to_owned(), level == Some(one), Act::Restyle(Change { level: Some(one), ..Change::default() }), told, dot)
            })
        });
        let inks = tool.colored().then(|| {
            INKS.into_iter().enumerate().map(|(at, ink)| {
                let dot = div().size(unit(14.0)).rounded_full().bg(hex(ink)).border_1().border_color(theme.colors.line_strong);
                chip(theme, ("ink", at), words::color(ink, lang), color == ink, Act::Restyle(Change { color: Some(ink), ..Change::default() }), told, dot)
            })
        });
        row()
            .children(levels.into_iter().flatten())
            .when(tool.leveled() && tool.colored(), |made| made.child(gap(theme)))
            .children(inks.into_iter().flatten())
            .when(tool.fills(), |made| made.child(tool_button("fill", "paint-bucket", words::fill(fill, lang), fill != super::mark::Fill::None, Act::Restyle(Change { fill: Some(fill.next()), ..Change::default() }), told)))
            .when(tool.boxes(), |made| made.child(tool_button("box", "baseline", words::text_box(lang), boxed, Act::Restyle(Change { boxed: Some(!boxed), ..Change::default() }), told)))
            .when(picked.is_some(), |made| made.child(tool_button("delete", "trash-2", words::delete(lang), false, Act::Delete, told)))
    });

    div()
        .id("annotate-tools")
        .role(Role::Toolbar)
        .aria_label(words::toolbar(lang))
        .flex_none()
        .flex()
        .flex_col()
        .gap(theme.space(Size::Xs))
        .p(theme.space(Size::Xs))
        .max_w_full()
        .rounded(theme.radius(crate::theme::Radius::Medium))
        .bg(theme.colors.popup)
        .border_1()
        .border_color(theme.colors.line)
        .child(first)
        .children(second)
}
