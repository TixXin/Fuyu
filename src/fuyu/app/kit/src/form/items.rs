use gpui::{Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder};

use super::{Control, Form, Value};
use crate::control::Cut;
use crate::{button::Button, input::Input, theme::{Radius, Size, Theme, Tone, unit}, words::Word};

const MAX_ITEMS: usize = 100;

pub(super) fn full(count: usize, most: usize) -> bool {
    count >= MAX_ITEMS || (most > 0 && count >= most)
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
        let full = full(count, given.most);
        let rows = given.items.iter().enumerate().map(|(at, item)| {
            let change = |id: &'static str, icon: &'static str, word: Word, to: Option<usize>, off: bool| {
                let (this, key) = (cx.entity().downgrade(), given.key.clone());
                let item = item.clone();
                Button::icon_only(id, icon, format!("{} {item}", word.text(theme.lang))).size(Size::Xs).disabled(off || given.off).on_press(move |_, cx| {
                    let _ = this.update(cx, |this, cx| {
                        let (items, min, sortable) = match this.field(&key).map(|field| &field.control) {
                            Some(Control::Items { items, .. }) => (items, 0, true),
                            Some(Control::Strings { items, min, sortable, .. }) => (items, *min, *sortable),
                            _ => return,
                        };
                        if items.get(at) != Some(&item)
                            || to.is_some_and(|to| !sortable || to >= items.len())
                            || (to.is_none() && items.len() <= min)
                        {
                            return;
                        }
                        let mut new = items.clone();
                        if let Some(to) = to {
                            new.swap(at, to);
                        } else {
                            new.remove(at);
                        }
                        this.change(&key, Value::Many(new), cx);
                    });
                })
            };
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
                .child(div().flex_1().min_w_0().cut().child(item.clone()))
                .when(count > 1 && given.sortable, |made| {
                    made.child(change("up", "chevron-up", Word::MoveUp, Some(at.saturating_sub(1)), at == 0))
                        .child(change("down", "chevron-down", Word::MoveDown, Some(at + 1), at + 1 == count))
                })
                .child(change("remove", "x", Word::Remove, None, count <= given.min).tone(Tone::Plain))
        });
        div().id("control").role(Role::List).aria_label(given.name).aria_size_of_set(count).w_full().flex().flex_col().gap(theme.space(Size::Xs)).children(rows).when_some(given.add.filter(|_| !full), |made, add| made.child(add)).into_any_element()
    }
}
