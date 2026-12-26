use std::rc::Rc;

use gpui::{AnyElement, App, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder};

use crate::{button::Button, control::{Opt, frame}, icon::Icon, theme::{Radius, Size, Theme, Tone, unit}, toggle::Toggle, words::Word};

use super::{Control, Field, Form, FormEvent, Value};

#[derive(Clone)]
pub(super) struct Lifted {
    pub(super) form: gpui::EntityId,
    pub(super) key: SharedString,
    pub(super) id: SharedString,
}

pub(super) struct Shade(pub(super) SharedString, pub(super) Rc<Theme>);

impl Render for Shade {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        frame(&self.1).px(self.1.space(Size::M)).py(self.1.space(Size::S)).rounded(self.1.radius(Radius::Medium)).bg(self.1.colors.popup).border_1().border_color(self.1.colors.line_strong).child(self.0.clone())
    }
}

pub(super) fn ordered(options: &mut [Opt], on: &[SharedString]) {
    options.sort_by_key(|option| on.iter().position(|id| *id == option.id).unwrap_or(usize::MAX));
}

fn moved(options: &mut Vec<Opt>, from: usize, to: usize) {
    if from < options.len() && to < options.len() {
        let one = options.remove(from);
        options.insert(to, one);
    }
}

fn chosen(options: &[Opt], on: &[SharedString]) -> Vec<SharedString> {
    options.iter().map(|option| option.id.clone()).filter(|id| on.contains(id)).collect()
}

pub(super) struct Switches<'a> {
    pub options: &'a [Opt],
    pub on: &'a [SharedString],
    pub least: usize,
}

impl Form {
    fn rearrange(&mut self, key: &SharedString, change: impl FnOnce(&mut Vec<Opt>, &mut Vec<SharedString>), cx: &mut Context<Self>) {
        let field = self.spec.sections.iter_mut().flat_map(|section| &mut section.fields).find(|field| field.key == *key && field.blocked.is_empty());
        let Some(Field { control: Control::Switches { options, on, .. }, .. }) = field else {
            return;
        };
        let before = on.clone();
        change(options, on);
        *on = chosen(options, on);
        if *on != before {
            let value = Value::Many(on.clone());
            cx.emit(FormEvent::Change { key: key.clone(), value });
        }
        cx.notify();
    }

    pub(super) fn switches(field: &Field, given: &Switches<'_>, theme: &Rc<Theme>, cx: &mut Context<Self>) -> AnyElement {
        let off = !field.blocked.is_empty();
        let count = given.options.len();
        let accent = theme.colors.accent;
        let rows = given.options.iter().enumerate().map(|(at, option)| {
            let on = given.on.contains(&option.id);
            let step = |id: &'static str, icon: &'static str, word: Word, to: usize, blocked: bool| {
                let (this, key) = (cx.entity().downgrade(), field.key.clone());
                Button::icon_only(id, icon, format!("{} {}", word.text(theme.lang), option.label)).size(Size::Xs).repeats().disabled(blocked || off).on_press(move |_, cx: &mut App| {
                    let _ = this.update(cx, |this, cx| this.rearrange(&key, |options, _| moved(options, at, to), cx));
                })
            };
            let (this, key, id) = (cx.entity().downgrade(), field.key.clone(), option.id.clone());
            let turn = Toggle::new("on", option.label.clone(), on).bare().disabled(off || (on && given.on.len() <= given.least)).on_change(move |value, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.rearrange(&key, |_, on| if value { on.push(id.clone()) } else { on.retain(|one| *one != id) }, cx);
                });
            });
            let (this, key, target) = (cx.entity().downgrade(), field.key.clone(), option.id.clone());
            let lifted = Lifted { form: cx.entity_id(), key: field.key.clone(), id: option.id.clone() };
            let (mine, own) = (lifted.clone(), lifted.clone());
            let (label, shade) = (option.label.clone(), Rc::clone(theme));
            div()
                .id(SharedString::from(format!("switch-{}", option.id)))
                .role(Role::ListItem)
                .aria_label(option.label.clone())
                .aria_position_in_set(at + 1)
                .aria_size_of_set(count)
                .w_full()
                .flex()
                .items_center()
                .gap(theme.space(Size::S))
                .px(theme.space(Size::S))
                .min_h(theme.control_height(Size::L))
                .rounded(theme.radius(Radius::Small))
                .border_1()
                .border_color(gpui::transparent_black())
                .bg(theme.colors.hover)
                .when(!off && count > 1, |made| {
                    made.on_drag(lifted, move |_, _, _, cx| cx.new(|_| Shade(label.clone(), Rc::clone(&shade))))
                        .can_drop(move |dragged, _, _| dragged.downcast_ref::<Lifted>().is_some_and(|lifted| lifted.form == mine.form && lifted.key == mine.key && lifted.id != mine.id))
                        .drag_over::<Lifted>(move |style, lifted, _, _| if lifted.form == own.form && lifted.key == own.key { style.border_color(accent) } else { style })
                        .on_drop(move |lifted: &Lifted, _, cx| {
                            let _ = this.update(cx, |this, cx| {
                                this.rearrange(
                                    &key,
                                    |options, _| {
                                        let place = |id: &SharedString| options.iter().position(|option| option.id == *id);
                                        if let (Some(from), Some(to)) = (place(&lifted.id), place(&target)) {
                                            moved(options, from, to);
                                        }
                                    },
                                    cx,
                                );
                            });
                        })
                })
                .child(Icon::new("grip-vertical").size(Size::S).paint(Tone::Dim))
                .children(option.icon.clone().map(|icon| Icon::new(icon).size(Size::S)))
                .child(div().flex_1().min_w_0().truncate().child(option.label.clone()))
                .when(count > 1, |made| made.child(div().flex().gap(unit(2.0)).child(step("up", "chevron-up", Word::MoveUp, at.saturating_sub(1), at == 0)).child(step("down", "chevron-down", Word::MoveDown, at + 1, at + 1 == count))))
                .child(turn)
        });
        let rows: Vec<_> = rows.collect();
        div().id("control").role(Role::List).aria_label(field.title.clone()).w_full().flex().flex_col().gap(theme.space(Size::Xs)).children(rows).into_any_element()
    }
}
