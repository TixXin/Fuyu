use std::{rc::Rc, sync::Arc};

use app_kit::{
    form::{Control, Field, Value},
    select::Select, slider::Slider, unit,
};
use gpui::{App, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Styled, Window, div};

use super::{FreshSettings, NoticeSnapshot, Setting, Snapshot};

pub(super) fn bind(field: &mut Field, snapshot: &Snapshot) {
    if !field.blocked.is_empty() || !matches!(field.control, Control::Select { .. } | Control::Slider { .. }) {
        return;
    }
    let Some(from) = snapshot.raw.clone() else { return };
    let key = field.key.clone();
    let title = field.title.clone();
    let control = field.control.clone();
    if !field.changed() {
        field.default = None;
    }
    field.control = Control::Custom(Rc::new(move |window, cx| {
        let start = window.use_keyed_state(key.clone(), cx, |_, _| None::<Arc<NoticeSnapshot>>);
        let original = from.clone();
        let (mouse, keys) = (start.clone(), start.clone());
        let (down, open) = (from.clone(), from.clone());
        let slide = matches!(control, Control::Slider { .. });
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
        let widget = match &control {
            Control::Select { options, value, .. } => Select::new("pick", title.clone(), options.clone())
                .value(value.clone())
                .on_pick(move |value, window, cx| send(Value::Text(value), window, cx))
                .into_any_element(),
            Control::Slider { value, limits, unit, .. } => Slider::new("seconds", title.clone(), limits.min, limits.max, *value)
                .step(limits.step).unit(unit.clone()).reading(true).wheel(false)
                .on_change(move |value, window, cx| send(Value::Number(value), window, cx))
                .into_any_element(),
            _ => unreachable!(),
        };
        div()
            .w_full().max_w(unit(if slide { 300.0 } else { 200.0 }))
            .capture_any_mouse_down(move |event, _, cx| {
                if event.button == MouseButton::Left {
                    mouse.update(cx, |start, _| *start = Some(down.clone()));
                }
            })
            .capture_key_down(move |event, _, cx| {
                keys.update(cx, |start, _| match event.keystroke.key.as_str() {
                    "escape" | "tab" if !slide => *start = None,
                    "enter" | "space" if !slide => {
                        start.get_or_insert_with(|| open.clone());
                    }
                    "up" | "down" => {
                        start.get_or_insert_with(|| open.clone());
                    }
                    "left" | "right" | "home" | "end" | "pageup" | "pagedown" if slide => {
                        start.get_or_insert_with(|| open.clone());
                    }
                    _ => {}
                });
            })
            .child(widget)
            .into_any_element()
    }));
}
