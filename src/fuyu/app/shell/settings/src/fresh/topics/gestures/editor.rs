use std::rc::Rc;

use app_kit::{
    Size, Tone,
    button::Button,
    form::Section,
    select::{Select, Selection},
    side_nav::{NavItem, NavSection},
    text::Text,
};
use gpui::{InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled, div};

use super::{
    AnyElement, Change, Context, Control, Field, FreshSettings, Gesture, IslandError, Known, Lang, Row, SharedString,
    Theme, Value, Word, binding, handles, island, pages, raw, trigger,
};
use crate::fresh::changes::Problem;

fn fields(known: &Known, lang: Lang) -> impl Iterator<Item = Field> {
    island::BAR.iter().filter(|part| part.items.iter().any(|item| {
        matches!(item, crate::row::Item::Row(row) if handles(&crate::row::key(row.path)))
    })).flat_map(move |part| part.fields(&known.island, &known.facts, lang)).filter(|field| handles(&field.key))
}

pub(super) fn title(key: &str, lang: Lang) -> SharedString {
    trigger(key).map_or_else(|| key.to_owned().into(), |(_, word)| word.shared(lang))
}

fn short(text: &str) -> String {
    let mut letters = text.chars().filter(|letter| !letter.is_control());
    let mut label: String = letters.by_ref().take(48).collect();
    if letters.next().is_some() {
        label.push('…');
    }
    label
}

fn source(known: &Known, plugin: &str, lang: Lang) -> String {
    let name = short(plugin);
    match known.facts.card(plugin) {
        Some(card) => format!("{} · {name}", Word::runtime(card.runtime).text(lang)),
        None => name,
    }
}

fn action(field: &Field, id: Option<&str>, known: &Known, lang: Lang) -> String {
    let Some(id) = id else { return Word::PluginEditEmpty.text(lang).to_owned() };
    if let Gesture::Command { plugin, command } = Gesture::from_name(id) {
        return format!("{} · {}", source(known, &plugin, lang), short(&command));
    }
    if id.starts_with("command:") {
        return Word::GestureUnknownAction.text(lang).to_owned();
    }
    if let Control::Select { options, .. } = &field.control
        && let Some(option) = options.iter().find(|option| option.id == id)
    {
        return short(&option.label);
    }
    short(id)
}

pub(in crate::fresh) fn changed_rows(groups: &mut Vec<NavSection>, known: &Known, lang: Lang) {
    for group in groups.iter_mut() {
        for row in &mut group.items {
            if super::in_sidebar(&row.id) && let Some(key) = pages::field_of(&row.id) {
                row.label = title(key, lang);
            }
        }
    }
    let Some(snapshot) = known.gestures.as_deref() else { return };
    let Ok(part) = raw(snapshot) else { return };
    let Some(part) = part.get("gestures") else { return };
    for field in fields(known, lang) {
        let Some(page) = super::page(&field.key) else { continue };
        if !trigger(&field.key).is_some_and(|(name, _)| part.get(name).is_some())
            || binding(snapshot, &field.key).is_ok() || field.changed()
        {
            continue;
        }
        let extra = NavItem::new(format!("{page}|{}", field.key), title(&field.key, lang));
        if let Some(group) = groups.iter_mut().find(|section| section.items.iter().any(|row| pages::page_of(&row.id) == page)) {
            group.items.push(extra);
        } else {
            groups.push(NavSection::new([extra]).titled(Word::TabGestures.shared(lang)));
        }
    }
}

impl FreshSettings {
    pub(in crate::fresh::topics) fn bind_gestures(&self, sections: &mut [Section], lang: Lang) {
        let state = &self.topics.gestures;
        let revision = state.revision.get() + 1;
        state.revision.set(revision);
        let snapshot = self.known.gestures.as_ref().filter(|snapshot| raw(snapshot).is_ok());
        for section in sections.iter_mut().filter(|section| section.fields.iter().any(|field| handles(&field.key))) {
            section.hint = if snapshot.is_none() {
                Word::GestureUnread
            } else if cfg!(target_os = "macos") {
                Word::GestureTrackpad
            } else {
                Word::GestureMouse
            }.shared(lang);
            for field in &mut section.fields {
                let Some((name, _)) = trigger(&field.key) else { continue };
                field.icon = Some(match name {
                    "double_click" => "mouse-left",
                    "middle_click" => "mouse",
                    "wheel_up" => "chevrons-up",
                    _ => "chevrons-down",
                }.into());
                let Some(snapshot) = snapshot else {
                    field.default = None;
                    let title = field.title.clone();
                    let key = field.key.clone();
                    field.beside = true;
                    field.control = Control::Custom(Rc::new(move |_, _| {
                        Select::new(key.clone(), title.clone(), Vec::new())
                            .placeholder(Word::ReadFailed.shared(lang)).disabled(true).into_any_element()
                    }));
                    continue;
                };
                if binding(snapshot, &field.key).is_err() {
                    let label = raw(snapshot).ok().and_then(|data| data["gestures"][name].as_str())
                        .map(|id| action(field, Some(id), &self.known, lang))
                        .filter(|text| !text.trim().is_empty()).unwrap_or_else(|| Word::ReadFailed.text(lang).into());
                    field.default = None;
                    field.blocked = Word::GestureUnknown.shared(lang);
                    field.control = Control::Status { text: label.into(), tone: Tone::Warn };
                    continue;
                }
                let row = Row { key: field.key.clone(), revision, visit: state.visit, snapshot: snapshot.clone() };
                self.gesture_select(field, row, lang);
            }
        }
    }

    fn gesture_select(&self, field: &mut Field, row: Row, lang: Lang) {
        let Control::Select { mut options, value, .. } = field.control.clone() else { return };
        let Some(Value::Text(usual)) = field.default.clone() else { return };
        let changed = value != usual;
        let pending = self.topics.gestures.pending.contains_key(&row.key);
        let mut turn = field.turn(lang).unwrap_or_default();
        if let Gesture::Command { plugin, command } = Gesture::from_name(&value)
            && let Some(current) = options.iter_mut().find(|option| option.id == value)
        {
            current.label = short(&command).into();
            let label = source(&self.known, &plugin, lang);
            turn = turn.replace(value.as_ref(), &format!("{label} · {}", current.label));
            field.help = if field.help.is_empty() { label.into() } else { format!("{}\n{label}", field.help).into() };
        }
        let title = field.title.clone();
        let back = self.panels.back.clone();
        let reset = format!("{} · {}", Word::RestoreOne.text(lang), title);
        let select_id = SharedString::from(format!("{}-visit-{}", row.key, row.visit));
        let reset_id = SharedString::from(format!("{}-reset-{}", row.key, row.revision));
        if !changed {
            field.default = None;
        }
        field.beside = true;
        field.control = Control::Custom(Rc::new(move |_, cx| {
            let (start, owner) = (row.clone(), back.clone());
            let select = Select::new(select_id.clone(), title.clone(), options.clone()).value(value.clone())
                .disabled(pending)
                .on_selection(move |event, window, cx| {
                    let Selection::Changed(target) = event else { return };
                    let _ = owner.update(cx, |this, cx| this.choose_gesture(&start, target, window, cx));
                });
            let button = changed.then(|| {
                let (row, owner, usual) = (row.clone(), back.clone(), usual.clone());
                Button::icon_only(reset_id.clone(), "rotate-ccw", reset.clone())
                    .size(Size::Xs).disabled(pending).explain(turn.clone())
                    .on_press(move |window, cx| {
                        let _ = owner.update(cx, |this, cx| this.choose_gesture(&row, usual.clone(), window, cx));
                    })
            });
            div().w_full().flex().items_center().gap(Theme::of(cx).space(Size::Xs))
                .children(button).child(div().flex_1().min_w_0().child(select)).into_any_element()
        }));
    }

    pub(super) fn gesture_problem(
        &mut self, key: &str, change: &Change, error: IslandError, cx: &mut Context<Self>,
    ) {
        let lang = Theme::of(cx).lang;
        let Some(field) = fields(&self.known, lang).find(|field| field.key == key) else { return };
        let undo = matches!(change, Change::Undo(..));
        let want = action(&field, change.target(), &self.known, lang);
        let what = if undo { Word::UndoFailed } else if error == IslandError::Unavailable {
            Word::GestureUnconfirmed
        } else {
            Word::NotSaved
        };
        let why = match error {
            IslandError::Conflict => {
                let current = self.known.gestures.as_deref().map(|snapshot| binding(snapshot, key));
                let now = match current {
                    Some(Ok(id)) => action(&field, id, &self.known, lang),
                    Some(Err(IslandError::Invalid)) => self.known.gestures.as_deref().and_then(|snapshot| {
                        let id = raw(snapshot).ok()?["gestures"][trigger(key)?.0].as_str()?;
                        Some(action(&field, Some(id), &self.known, lang))
                    }).unwrap_or_else(|| Word::GestureUnknownAction.text(lang).to_owned()),
                    _ => Word::ReadFailed.text(lang).to_owned(),
                };
                let conflict = if undo { Word::GestureUndoConflict } else { Word::GestureConflict };
                conflict.text(lang).replace("{now}", &now).replace("{want}", &want)
            }
            IslandError::Invalid => Word::GestureUnknown.text(lang).to_owned(),
            IslandError::Unavailable => Word::GestureUnread.text(lang).to_owned(),
            _ if change.target().is_none() => Word::GestureUnsetFailed.text(lang).to_owned(),
            _ => Word::GestureFailed.text(lang).replace("{}", &want),
        };
        self.problem = Some(Problem {
            what: format!("{} · {}", field.title, what.text(lang)).into(),
            why: why.into(),
            is_note: false,
        });
        cx.notify();
    }

    pub(in crate::fresh::topics) fn gesture_feedback(&self, theme: &Theme) -> Option<AnyElement> {
        if self.problem.is_some() {
            return None;
        }
        let lang = theme.lang;
        let (key, word) = if let Some((key, _)) = self.topics.gestures.pending.iter().max_by_key(|(_, serial)| *serial) {
            (key, Word::SavingSetting)
        } else {
            let done = self.topics.done.as_ref()?;
            done.gesture.as_ref()?;
            if !self.gesture_matches(done) {
                (&done.key, Word::ChangedOutside)
            } else {
                return None;
            }
        };
        if !self.shows_gesture(key) {
            return None;
        }
        let text = format!("{} · {}", title(key, lang), word.text(lang));
        Some(div().id("gesture-feedback").role(Role::Status).aria_label(text.clone()).w_full()
            .child(Text::plain("result", text).size(Size::S).paint(Tone::Dim)).into_any_element())
    }
}
