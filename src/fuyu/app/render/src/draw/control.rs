use std::time::Duration;

use app_kit::{
    Theme, Word, button::{Button, ButtonStyle}, choice::Choice, select::Select, slider::Slider, tabs::{Tab, Tabs}, toggle::Toggle,
};
use fuyu_view as view;
use gpui::{AnyElement, App, IntoElement, SharedString};
use serde_json::Value;

use crate::{at::At, convert};

pub(crate) fn button(made: &view::Button, id: SharedString, at: &At) -> Button {
    let icon = made.icon.as_ref().map(|source| convert::icon(source, at));
    let id = if made.seal.is_empty() { id } else { format!("{id} {}", made.seal).into() };
    let mut button = match icon {
        Some(icon) if made.label.is_empty() => Button::icon_only(id, icon, made.name.clone()),
        Some(icon) => Button::new(id, made.label.clone()).icon(icon).name(made.name.clone()),
        None => Button::new(id, made.label.clone()).name(made.name.clone()),
    }
    .style(match made.style {
        view::ButtonStyle::Plain => ButtonStyle::Plain,
        view::ButtonStyle::Primary => ButtonStyle::Primary,
        view::ButtonStyle::Ghost => ButtonStyle::Ghost,
        _ => ButtonStyle::Plain,
    })
    .tone(convert::tone(made.tone))
    .size(convert::size(made.size))
    .busy(made.busy)
    .disabled(made.disabled || (made.after_reading && !at.read()))
    .delay(Duration::from_millis(u64::from(made.waits_ms())));
    if at.row.is_none() {
        button = button.shortcut(made.shortcut.clone());
    }
    if !made.confirm.is_empty() {
        button = button.confirm(made.confirm.clone());
    }
    let (at, on, seal) = (at.clone(), made.on.clone(), made.seal.clone());
    button.on_press(move |_, _| at.press(&on, &seal))
}

pub(super) fn toggle(made: &view::Toggle, id: SharedString, at: &At) -> AnyElement {
    let (at, on) = (at.clone(), made.on.clone());
    Toggle::new(id, made.label.clone(), made.value)
        .hint(made.hint.clone())
        .disabled(made.disabled)
        .on_change(move |value, _, _| at.act(&on, Some(Value::Bool(value))))
        .into_any_element()
}

fn strings(picks: Vec<SharedString>) -> Value {
    Value::Array(picks.into_iter().map(|pick| Value::String(pick.to_string())).collect())
}

pub(super) fn choice(made: &view::Choice, id: SharedString, at: &At) -> AnyElement {
    let options = convert::options(&made.options, at);
    let (at, on) = (at.clone(), made.on.clone());
    Choice::new(id, made.name.clone(), options)
        .picked(made.picked.iter().cloned().map(SharedString::from))
        .multiple(made.multiple)
        .cards(made.cards)
        .on_pick(move |picks, _, _| at.act(&on, Some(strings(picks))))
        .into_any_element()
}

pub(super) fn select(made: &view::Select, id: SharedString, at: &At) -> AnyElement {
    let options = convert::options(&made.options, at);
    let (at, on) = (at.clone(), made.on.clone());
    Select::new(id, made.name.clone(), options)
        .value(made.value.clone())
        .placeholder(made.placeholder.clone())
        .search(made.search)
        .disabled(made.disabled)
        .on_pick(move |pick, _, _| at.act(&on, Some(Value::String(pick.to_string()))))
        .into_any_element()
}

fn slider_of(slider: Slider, made: &view::Slider, slot: Option<SharedString>, at: &At, tell: impl Fn(f64) + Clone + 'static) -> Slider {
    let mut slider = slider;
    if let Some(bound) = at.live(&made.bind) {
        slider = slider.bound(bound);
    }
    let live = made.live && made.bind.is_empty();
    let driven = slot.map(|slot| (at.clone(), slot));
    let finish = driven.clone();
    let moved = live.then(|| tell.clone());
    if driven.is_some() || moved.is_some() {
        slider = slider.on_move(move |value, _, _| {
            if let Some((at, slot)) = &driven {
                at.drive(slot, value, false);
            }
            if let Some(tell) = &moved {
                tell(value);
            }
        });
    }
    if !live || finish.is_some() {
        slider = slider.on_change(move |value, _, _| {
            if let Some((at, slot)) = &finish {
                at.drive(slot, value, true);
            }
            if !live {
                tell(value);
            }
        });
    }
    slider
}

pub(super) fn slider(made: &view::Slider, id: SharedString, at: &At) -> AnyElement {
    let slot = if at.still { None } else { at.shared.drawn.borrow().writers.slider(made, &at.row, &id) };
    let id = slot.clone().unwrap_or(id);
    let mut slider = Slider::new(id, made.name.clone(), made.min, made.max, made.value).step(made.step).clock(made.clock).reading(made.clock).wheel(true).wheel_step(made.wheel);
    if let Some(runs) = made.runs {
        slider = slider.runs(runs.from, runs.rate);
    }
    let (from, on) = (at.clone(), made.on.clone());
    slider_of(slider, made, slot, at, move |value| from.act(&on, Some(Value::from(value)))).into_any_element()
}

fn tabs_name(name: &str, cx: &App) -> SharedString {
    if !name.is_empty() {
        return name.to_owned().into();
    }
    Word::Tabs.text(Theme::of(cx).lang).into()
}

pub(super) fn tabs(made: &view::Tabs, id: SharedString, at: &At, cx: &App) -> AnyElement {
    let items = made.items.iter().map(|tab| Tab { id: tab.id.clone().into(), label: tab.label.clone().into(), count: tab.count, dot: tab.dot });
    let (at, on) = (at.clone(), made.on.clone());
    Tabs::new(id, tabs_name(&made.name, cx), items, made.active.clone())
        .on_pick(move |pick, _, _| at.act(&on, Some(Value::String(pick.to_string()))))
        .into_any_element()
}
