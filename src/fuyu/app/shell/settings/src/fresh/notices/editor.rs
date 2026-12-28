use std::{rc::Rc, sync::Arc};

use app_kit::{
    Draw, Lang, Press,
    form::{Control, Field, Value},
    select::{Select, Selection}, slider::Slider,
};
use gpui::{App, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, Styled, Window, div};

use super::{Change, FreshSettings, NoticeSnapshot, Setting, Snapshot};

fn reset(field: &Field, snapshot: &Snapshot, revision: u64) -> Option<Press> {
    let from = snapshot.raw.clone().filter(|_| field.changed())?;
    let target = Setting::from_field(&field.key, field.default.as_ref()?, snapshot)?;
    snapshot.check(&Change { from: Arc::clone(&from), target: target.clone(), undo: false }).ok()?;
    let key = field.key.clone();
    Some(Rc::new(move |window, cx| {
        let Some(view) = window.root::<FreshSettings>().flatten() else { return };
        view.update(cx, |this, cx| {
            if this.notices.revision == revision
                && this.known.notices.raw.as_ref().is_some_and(|current| Arc::ptr_eq(current, &from))
            {
                this.start_notice(key.clone(), Arc::clone(&from), target.clone(), window, cx);
            }
        });
    }))
}

fn own(field: &mut Field, draw: Draw, reset: Option<(Press, SharedString)>) {
    field.control = match reset {
        Some((reset, explain)) => Control::CustomEditor { draw, reset, explain },
        None => Control::Custom(draw),
    };
}

pub(super) fn bind(field: &mut Field, snapshot: &Snapshot, revision: u64, lang: Lang) {
    if !field.blocked.is_empty() || !matches!(field.control, Control::Select { .. } | Control::Slider { .. }) {
        return;
    }
    let Some(from) = snapshot.raw.clone() else { return };
    let reset = reset(field, snapshot, revision)
        .map(|press| (press, field.turn(lang).unwrap_or_default().into()));
    let key = field.key.clone();
    let title = field.title.clone();
    let control = field.control.clone();
    if !field.changed() {
        field.default = None;
    }
    field.beside = true;
    if let Control::Select { options, value, .. } = control {
        let choices: Rc<[_]> = options.iter().filter_map(|option| {
            let target = Setting::from_field(&key, &Value::Text(option.id.clone()), snapshot)?;
            Some((option.id.clone(), target))
        }).collect();
        own(field, Rc::new(move |_, _| {
            let (key, from, choices) = (key.clone(), from.clone(), choices.clone());
            Select::new(key.clone(), title.clone(), options.clone())
                .value(value.clone())
                .on_selection(move |event, window, cx| {
                    let Some(view) = window.root::<FreshSettings>().flatten() else { return };
                    match event {
                        Selection::Opened => {
                            view.update(cx, |this, _| { this.notices.checking.remove(&key); });
                        }
                        Selection::Changed(id) | Selection::Reselected(id) => {
                            if let Some((_, target)) = choices.iter().find(|(option, _)| *option == id) {
                                view.update(cx, |this, cx| {
                                    this.start_notice(key.clone(), from.clone(), target.clone(), window, cx);
                                });
                            }
                        }
                        Selection::Cancelled => {}
                    }
                })
                .into_any_element()
        }), reset);
        return;
    }
    let Control::Slider { value, limits, unit, .. } = control else { return };
    own(field, Rc::new(move |window, cx| {
        let start = window.use_keyed_state(key.clone(), cx, |_, _| None::<Arc<NoticeSnapshot>>);
        let original = from.clone();
        let (mouse, keys) = (start.clone(), start.clone());
        let (down, open) = (from.clone(), from.clone());
        let key = key.clone();
        let send = move |value: Value, window: &mut Window, cx: &mut App| {
            let from = start.update(cx, |start, _| start.take()).unwrap_or_else(|| original.clone());
            let Some(view) = window.root::<FreshSettings>().flatten() else { return };
            view.update(cx, |this, cx| {
                if let Some(target) = Setting::from_field(&key, &value, &this.known.notices) {
                    this.start_notice(key.clone(), from, target, window, cx);
                }
            });
        };
        let widget = Slider::new("seconds", title.clone(), limits.min, limits.max, value)
            .step(limits.step).unit(unit.clone()).reading(true).wheel(false)
            .on_change(move |value, window, cx| send(Value::Number(value), window, cx));
        div()
            .w_full()
            .capture_any_mouse_down(move |event, _, cx| {
                if event.button == MouseButton::Left {
                    mouse.update(cx, |start, _| *start = Some(down.clone()));
                }
            })
            .capture_key_down(move |event, _, cx| {
                keys.update(cx, |start, _| match event.keystroke.key.as_str() {
                    "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown" => {
                        start.get_or_insert_with(|| open.clone());
                    }
                    _ => {}
                });
            })
            .child(widget)
            .into_any_element()
    }), reset);
}
