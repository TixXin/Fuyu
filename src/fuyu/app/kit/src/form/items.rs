use gpui::{Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder};

use super::{Form, Value};
use crate::{button::Button, input::Input, theme::{Radius, Size, Theme, Tone, unit}, words::Word};

pub(super) fn moved(items: &[SharedString], from: usize, to: usize) -> Vec<SharedString> {
    let mut items = items.to_vec();
    if from < items.len() && to < items.len() {
        let item = items.remove(from);
        items.insert(to, item);
    }
    items
}

pub(super) struct Items<'a> {
    pub key: SharedString,
    pub name: SharedString,
    pub items: &'a [SharedString],
    pub most: usize,
    pub min: usize,
    pub sortable: bool,
    pub off: bool,
    pub add: Option<gpui::Entity<Input>>,
}

impl Form {
    pub(super) fn items(&self, given: Items<'_>, theme: &Theme, cx: &mut Context<Self>) -> gpui::AnyElement {
        let count = given.items.len();
        let full = given.most > 0 && count >= given.most;
        let rows = given.items.iter().enumerate().map(|(at, item)| {
            let change = |id: &'static str, icon: &'static str, word: Word, new: Vec<SharedString>, off: bool| {
                let (this, key) = (cx.entity().downgrade(), given.key.clone());
                Button::icon_only(id, icon, format!("{} {item}", word.text(theme.lang))).size(Size::Xs).disabled(off || given.off).on_press(move |_, cx| {
                    let _ = this.update(cx, |this, cx| this.change(&key, Value::Many(new.clone()), cx));
                })
            };
            let mut without = given.items.to_vec();
            without.remove(at);
            div()
                .id(("item", at))
                .role(Role::ListItem)
                .aria_label(item.clone())
                .aria_position_in_set(at + 1)
                .aria_size_of_set(count)
                .w_full()
                .flex()
                .items_center()
                .gap(unit(2.0))
                .pl(theme.space(Size::M))
                .pr(unit(3.0))
                .h(theme.control_height(Size::M))
                .rounded(theme.radius(Radius::Small))
                .bg(theme.colors.hover)
                .child(div().flex_1().min_w_0().truncate().child(item.clone()))
                .when(count > 1 && given.sortable, |made| {
                    made.child(change("up", "chevron-up", Word::MoveUp, moved(given.items, at, at.saturating_sub(1)), at == 0))
                        .child(change("down", "chevron-down", Word::MoveDown, moved(given.items, at, at + 1), at + 1 == count))
                })
                .child(change("remove", "x", Word::Remove, without, count <= given.min).tone(Tone::Plain))
        });
        div().id("control").role(Role::List).aria_label(given.name).aria_size_of_set(count).w_full().flex().flex_col().gap(theme.space(Size::Xs)).children(rows).when_some(given.add.filter(|_| !full), |made, add| made.child(add)).into_any_element()
    }
}
