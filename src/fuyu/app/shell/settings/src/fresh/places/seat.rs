use std::{collections::{HashMap, HashSet}, sync::{Arc, Weak}};

use app_kit::{Lang, Theme, form::{Control, Field, Value}, switch_table::{Switch, SwitchRow}};
use app_shell_core::pages::layout::{Dock, Sides};
use gpui::{Context, SharedString, Window};

use super::{FreshSettings, LAYOUT, pages, rows};
use crate::{
    IslandEdit, IslandError, IslandSnapshot, Source, Word, island,
    fresh::{known::Known, topics::docks::{self, Failure, Row}},
};

#[derive(Default)]
pub(in crate::fresh) struct Seats {
    visit: u64,
    shown: HashMap<SharedString, Bound>,
    pending: HashMap<String, u64>,
    table_rows: HashMap<SharedString, SharedString>,
    confirmed: HashMap<String, Position>,
}

#[derive(Clone)]
struct Bound {
    source: Weak<dyn Source>,
    stamp: u64,
    plugin: SharedString,
    row: Row,
    before: Position,
    control: ControlKind,
    title: SharedString,
}

#[derive(Clone, Copy)]
enum ControlKind {
    Page(bool),
    Wing(Dock, bool),
    Choice(Dock),
}

#[derive(Clone, Copy)]
struct Position {
    dock: Dock,
    hidden: Option<usize>,
}

impl Position {
    fn matches(self, row: &Row, snapshot: &IslandSnapshot) -> Result<(), Failure> {
        row.check_position(snapshot, self.dock)?;
        let hidden = snapshot.hidden_at(row.page()).map_err(|_| Failure::Unread)?;
        if hidden.is_some() != self.hidden.is_some() {
            return Err(Failure::Changed);
        }
        Ok(())
    }
}

impl Seats {
    pub(in crate::fresh) fn leave(&mut self) {
        self.visit += 1;
        self.shown.clear();
        self.table_rows.clear();
        self.confirmed.clear();
    }

    pub(super) fn plugin(&self, row: &SharedString) -> Option<&SharedString> {
        self.table_rows.get(row)
    }

    fn bind(
        &mut self, source: &Arc<dyn Source>, known: &Known, plugin: &SharedString,
        (page, control): (&str, ControlKind), id: &mut SharedString, title: SharedString,
    ) -> Result<(), Failure> {
        let key = format!("{}{page}", docks::PREFIX).into();
        let row = Row::read(known, key, title.clone())?;
        if known.facts.owner(page) != plugin.as_ref() {
            return Err(Failure::Page);
        }
        row.installation()?;
        let hidden = known.gestures.as_ref().ok_or(Failure::Unread)?.hidden_at(page).map_err(|_| Failure::Unread)?;
        if hidden.is_some() != known.island.layout.is_hidden(page) {
            return Err(Failure::Unread);
        }
        let before = Position { dock: row.before_dock(), hidden };
        let stamp = known.stamp;
        *id = format!("seat/{}/{stamp}/{id}", self.visit).into();
        self.shown.insert(id.clone(), Bound {
            source: Arc::downgrade(source), stamp, plugin: plugin.clone(), row, before, control, title,
        });
        Ok(())
    }

    pub(super) fn table(&mut self, source: &Arc<dyn Source>, known: &Known, rows: &mut [SwitchRow], ways: &[&str], lang: Lang) {
        let previous = std::mem::take(&mut self.shown);
        let mut previous_ids: HashMap<_, _> = self.table_rows.drain().map(|(id, plugin)| (plugin, id)).collect();
        for old in previous.values().filter(|old| old.stamp != known.stamp) {
            let expected = self.confirmed.get(old.row.page()).copied().unwrap_or(old.before);
            if known.wings_unread || old.row.seat_sides(&known.wings, old.before.dock, true).is_err()
                || old.row.check_source(&known.facts, &known.switches).is_err()
                || !known.gestures.as_deref().is_some_and(|snapshot| expected.matches(&old.row, snapshot).is_ok())
            {
                previous_ids.remove(&old.plugin);
            }
        }
        if previous.values().any(|old| old.stamp != known.stamp) {
            self.confirmed.clear();
        }
        for row in rows {
            if !row.note.is_empty() && row.cells.get(1).is_some_and(|pages| !pages.is_empty())
                && let Some(card) = known.facts.card(&row.id)
            {
                row.title = format!("{} · {}", row.title, row.note).into();
                row.note = Word::runtime(card.runtime).shared(lang);
            }
            for (cell, &way) in row.cells.iter_mut().zip(ways) {
                if !matches!(way, rows::PAGES | rows::WINGS) { continue; }
                let mut ids = HashSet::new();
                cell.retain(|switch| ids.insert(switch.id.clone()));
                for switch in cell {
                    let Switch { id, on, blocked, .. } = switch;
                    let original = id.clone();
                    let (page, control) = if way == rows::WINGS {
                        let Some((side, page)) = rows::side_of(&original) else { continue };
                        (page, ControlKind::Wing(side, *on))
                    } else {
                        (original.as_ref(), ControlKind::Page(*on))
                    };
                    let title = known.facts.pages.iter().find(|one| one.key == page)
                        .map_or_else(|| row.title.clone(), |offer| offer.name(lang));
                    if let Err(why) = self.bind(source, known, &row.id, (page, control), id, title) {
                        *blocked = why.message(lang);
                    } else if self.pending.contains_key(page) {
                        *blocked = Word::SavingSetting.shared(lang);
                    }
                }
            }
            let key = previous_ids.remove(&row.id)
                .unwrap_or_else(|| format!("{}/{}/{}", self.visit, known.stamp, row.id).into());
            self.table_rows.insert(key.clone(), std::mem::replace(&mut row.id, key));
        }
    }

    pub(in crate::fresh) fn detail(
        &mut self, source: &Arc<dyn Source>, known: &Known, plugin: &str, fields: &mut Vec<Field>, lang: Lang,
    ) {
        self.shown.clear();
        let mut ids = HashSet::new();
        let plugin = SharedString::from(plugin.to_owned());
        fields.retain_mut(|field| {
            let key = field.key.clone();
            let (page, control) = match &field.control {
                Control::Choice { value, .. } if key.starts_with(docks::PREFIX) =>
                    (&key[docks::PREFIX.len()..], ControlKind::Choice(rows::dock_named(value))),
                Control::Toggle(on) if key.starts_with("place/pages/") =>
                    (&key["place/pages/".len()..], ControlKind::Page(*on)),
                _ => return true,
            };
            if !ids.insert(key.clone()) { return false; }
            if let Err(why) = self.bind(source, known, &plugin, (page, control), &mut field.key, field.title.clone()) {
                field.blocked = why.message(lang);
                field.default = None;
            } else if self.pending.contains_key(page) {
                field.blocked = Word::SavingSetting.shared(lang);
                field.default = None;
            }
            true
        });
    }
}

impl Bound {
    fn target(&self, way: &str, value: &Value, known: &Known) -> Option<Position> {
        let mut target = self.before;
        match (self.control, value) {
            (ControlKind::Page(was), Value::Flag(on)) if way == rows::PAGES && was != *on => {
                if *on && rows::docked(known, self.row.page()) != Dock::Top {
                    target.dock = Dock::Top;
                }
                target.hidden = (!*on).then_some(usize::MAX);
            }
            (ControlKind::Wing(side, was), Value::Flag(on)) if way == rows::WINGS && was != *on => {
                target.dock = if *on { side } else { Dock::Top };
                target.hidden = None;
            }
            (ControlKind::Choice(was), Value::Text(side)) if way == rows::WINGS
                && matches!(side.as_ref(), "left" | "right" | "top") && was != rows::dock_named(side) => {
                target.dock = rows::dock_named(side);
                target.hidden = None;
            }
            _ => return None,
        }
        Some(target)
    }
}

#[derive(Clone)]
pub(in crate::fresh) struct Change {
    source: Weak<dyn Source>,
    row: Row,
    before: Position,
    after: Position,
    visibility_only: bool,
}

impl Change {
    fn plan(&self, known: &Known) -> Result<IslandEdit, Failure> {
        self.before.matches(&self.row, known.gestures.as_deref().ok_or(Failure::Unread)?)?;
        self.row.checked_plan(known, self.after.dock, self.visibility_only)
    }

    fn reverse(&self, snapshot: Arc<IslandSnapshot>) -> Self {
        Self {
            source: self.source.clone(), row: self.row.clone().saved(snapshot, self.after.dock),
            before: self.after, after: self.before, visibility_only: self.visibility_only,
        }
    }

    pub(in crate::fresh) fn page(&self) -> &str { self.row.page() }

    fn check(&self, source: &dyn Source, position: Position) -> Result<(IslandSnapshot, Sides), Failure> {
        if !std::ptr::addr_eq(self.source.as_ptr(), source) { return Err(Failure::Changed); }
        let snapshot = source.island_snapshot();
        position.matches(&self.row, &snapshot)?;
        let (wings, trouble) = source.wings();
        if trouble.is_some() { return Err(Failure::Unread); }
        self.row.seat_sides(&wings, self.after.dock, self.visibility_only)?;
        Ok((snapshot, Sides { left: wings.left.on, right: wings.right.on }))
    }

    fn write(&self, source: &dyn Source, edit: IslandEdit) -> Result<Arc<IslandSnapshot>, Outcome> {
        let (before, sides) = self.check(source, self.before)?;
        let (fresh, switches) = source.fresh_facts_with_switches();
        self.row.check_source(&fresh.facts, &switches)?;
        let leaving = self.before.hidden.is_none() && before.shown.layout.dock(self.page(), sides) == Dock::Top
            && (self.after.hidden.is_some() || self.after.dock != self.before.dock && self.after.dock != Dock::Top);
        let mut keep_one = Vec::new();
        if leaving {
            keep_one.extend(fresh.facts.pages.iter().filter(|offer| offer.key != self.page()).map(|offer| offer.key.clone()));
            if keep_one.is_empty() { return Err(Outcome::Last); }
        }
        let edit = edit.with_seat(self.page(), self.row.installation()?, self.before.hidden.is_some(), self.after.hidden, keep_one)
            .map_err(|_| Failure::Unread)?;
        if edit.current(before.raw.as_ref().map_err(|_| Failure::Unread)?) {
            return Err(Failure::Changed.into());
        }
        match source.edit_island(&edit) {
            Ok(_) => {}
            Err(IslandError::Conflict) => {
                let (current, _) = self.check(source, self.before)?;
                let (fresh, switches) = source.fresh_facts_with_switches();
                self.row.check_source(&fresh.facts, &switches)?;
                let mut layout = current.shown.layout;
                layout.set_dock(self.page(), self.after.dock);
                if layout.clone().cleaned().docks != layout.docks { return Err(Failure::Full.into()); }
                return Err(Failure::Changed.into());
            }
            Err(IslandError::Invalid | IslandError::Unavailable) => return Err(Failure::Unread.into()),
            Err(_) => return Err(Failure::Write.into()),
        }
        let (latest, _) = self.check(source, self.after).map_err(|_| Outcome::Unconfirmed)?;
        let (fresh, switches) = source.fresh_facts_with_switches();
        if !latest.raw.as_ref().is_ok_and(|raw| edit.current(raw)) || self.row.check_source(&fresh.facts, &switches).is_err() {
            return Err(Outcome::Unconfirmed);
        }
        Ok(Arc::new(latest))
    }
}

enum Outcome {
    Rejected(Failure),
    Last,
    Unconfirmed,
}

impl From<Failure> for Outcome {
    fn from(why: Failure) -> Self { Self::Rejected(why) }
}

impl FreshSettings {
    pub(in crate::fresh) fn change_seat(
        &mut self, plugin: &str, way: &str, id: &SharedString, value: &Value,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        let Some(bound) = self.topics.seats.shown.get(id).cloned().filter(|bound|
            self.loaded && bound.stamp == self.known.stamp && bound.plugin == plugin
            && self.plugin_edit.has_read(self.reading.get())
            && self.window.window_id() == window.window_handle().window_id()
            && (self.at == LAYOUT || pages::plugin_of(&self.at) == Some(plugin)))
        else { return self.refresh_seats(window, cx) };
        let Some(after) = bound.target(way, value, &self.known) else { return self.refresh_seats(window, cx) };
        let change = Change {
            source: bound.source, row: bound.row, before: bound.before, after,
            visibility_only: way == rows::PAGES && bound.before.dock == after.dock,
        };
        self.save_seat(Arc::new(change), bound.title, false, window, cx);
    }

    pub(in crate::fresh) fn undo_seat(
        &mut self, change: Arc<Change>, title: SharedString, window: &mut Window, cx: &mut Context<Self>,
    ) {
        self.save_seat(change, title, true, window, cx);
    }

    fn refresh_seats(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_places(cx);
        self.show_beside(window, cx);
        cx.notify();
    }

    fn save_seat(&mut self, change: Arc<Change>, title: SharedString, undo: bool, window: &mut Window, cx: &mut Context<Self>) {
        let page = change.page();
        if self.topics.seats.pending.contains_key(page) {
            return self.refresh_seats(window, cx);
        }
        let mut title = title;
        let lang = Theme::of(cx).lang;
        let planned = if !Weak::ptr_eq(&change.source, &Arc::downgrade(&self.source))
            || self.window.window_id() != window.window_handle().window_id()
            || self.at != LAYOUT && pages::plugin_of(&self.at) != Some(self.known.facts.owner(page).as_str())
        {
            Err(Outcome::Rejected(Failure::Page))
        } else if (change.after.dock != Dock::Top || change.after.hidden.is_some()) && rows::is_on_top(&self.known, page)
            && !self.keeps_page_on_top(page)
        {
            Err(Outcome::Last)
        } else {
            change.plan(&self.known).map_err(Outcome::from)
        };
        let edit = match planned {
            Ok(edit) => edit,
            Err(why) => {
                self.seat_problem(&title, undo, why, cx);
                self.refresh_seats(window, cx);
                self.reload(cx);
                return;
            }
        };
        self.changes += 1;
        self.problem = None;
        let serial = self.changes;
        self.topics.seats.pending.insert(page.to_owned(), serial);
        if undo {
            self.mark_seat_undo(serial);
        } else {
            if let Some(card) = self.known.facts.card(&self.known.facts.owner(page))
                && self.known.facts.told_apart(card, lang).is_some()
            {
                title = format!("{title} · {}", Word::runtime(card.runtime).text(lang)).into();
            }
            self.remember_as(format!("seat/{page}").into(), title.clone(),
                Some(super::Before::Seat(None)), crate::fresh::topics::Stage::Saving(serial), cx);
        }
        self.refresh_seats(window, cx);
        let visit = self.topics.seats.visit;
        self.save(move |source| {
            change.write(source, edit).map(|snapshot| Arc::new(change.reverse(snapshot)))
        }, move |this, result, window, cx| {
            this.topics.seats.pending.retain(|_, id| *id != serial);
            if visit == this.topics.seats.visit {
                if this.at == LAYOUT && let Ok(saved) = &result {
                    this.topics.seats.confirmed.insert(saved.page().to_owned(), saved.before);
                }
                let unconfirmed = matches!(result, Err(Outcome::Unconfirmed));
                let top = this.seat_answer(serial, undo, result.as_ref().ok().cloned(), unconfirmed);
                if let Err(why) = result && top {
                    this.seat_problem(&title, undo, why, cx);
                }
                this.panels.look_again(cx);
                this.refresh_seats(window, cx);
            }
            this.reload(cx);
        }, window, cx);
    }

    fn keeps_page_on_top(&self, page: &str) -> bool {
        let (_, Value::Many(remaining)) = island::turned_page(&self.known.island, &self.known.facts, page, false)
            else { return false };
        self.known.facts.pages.iter().any(|offer| {
            remaining.iter().any(|id| id == &offer.key) && rows::docked(&self.known, &offer.key) == Dock::Top
        })
    }

    fn seat_problem(&mut self, title: &str, undo: bool, why: Outcome, cx: &mut Context<Self>) {
        let lang = Theme::of(cx).lang;
        let what = if undo { Word::UndoFailed } else { Word::NotSaved };
        match why {
            Outcome::Rejected(why) => self.say_problem_of(title, what, &why.message(lang), cx),
            Outcome::Last => self.say_problem_of(title, what, Word::PlacesKeepOne.text(lang), cx),
            Outcome::Unconfirmed => self.say_problem_of(title, Word::NoticeSaveUnknown, Word::NoticeAfterWrite.text(lang), cx),
        }
    }
}
