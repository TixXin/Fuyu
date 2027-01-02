use std::{collections::HashMap, sync::Arc};

use app_kernel::SwitchSnapshot;
use app_kit::{Lang, input::{EditorFocus, editor_focus}};
use app_shell_core::pages::layout::Dock;
use gpui::{AppContext, Context, SharedString, Task, Window};

use super::{
    FreshSettings, Known, PER_PAGE, Review, SaveId, SaveIssue, SaveIssues, SaveOutcome, SaveSnapshot,
    SaveWindow, Word, attention, copy::Words,
};
use crate::{
    Source, WINGS,
    desk::save_issues::dock::{DockChange, installed, refresh_position},
    fresh::{topics::docks::{self, place}, try_update::TryUpdate},
    spec::text,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    Missing,
    Unread,
    Position(Dock, Option<[bool; 2]>),
}

#[derive(Default)]
pub(super) struct Readings {
    task: Option<Task<()>>,
    values: HashMap<u64, Reading>,
    changed: Option<SaveId>,
}

struct Sample {
    values: HashMap<u64, Reading>,
    locate: Option<SwitchSnapshot>,
}

fn sample(log: &SaveIssues, source: &dyn Source, shown: &SaveSnapshot, locate: Option<&SaveId>) -> Option<Sample> {
    if !log.same_source(source) {
        return None;
    }
    let mut readings = Sample { values: HashMap::new(), locate: None };
    let readable = refresh_position(source);
    let (fresh, switches) = source.fresh_facts_with_switches();
    let snapshot = source.island_snapshot();
    let (wings, trouble) = source.wings();
    let sides = trouble.is_none().then_some([wings.left.on, wings.right.on]);
    let plugins = source.review_desk().and_then(|desk| desk.plugin_kernel())
        .map(|kernel| kernel.plugins_with_switches()).unwrap_or_default();
    for entry in shown.entries.iter().filter(attention) {
        let Some(change) = entry.dock() else { continue };
        let reading = readings.values.entry(entry.id.number()).or_insert(Reading::Missing);
        let Some(page) = change.page.as_deref() else { continue };
        let Ok(owner) = docks::original_page(&fresh.facts, &switches, page, change.runtime) else { continue };
        if let Some(expected) = &owner {
            let Some(stamp) = entry.dock_record().and_then(|record| record.owner.as_ref()) else { continue };
            if !plugins.iter().any(|(plugin, now)| {
                installed(expected, now)
                    && plugin.manifest.as_ref().is_some_and(|manifest| stamp.ptr_eq(&Arc::downgrade(manifest)))
            }) {
                continue;
            }
        }
        *reading = match docks::position(&snapshot, page) {
            Ok(position) if readable => Reading::Position(position, sides),
            _ => Reading::Unread,
        };
        if Some(&entry.id) == locate {
            readings.locate = owner;
        }
    }
    Some(readings)
}

impl Review {
    pub(in crate::fresh) fn dock_owner(&self) -> &SaveWindow {
        &self.owner
    }

    pub(in crate::fresh) fn owns_dock(&self, id: &SaveId) -> bool {
        id.window() == self.owner.generation() && !id.superseded()
            && self.log.view().entries.iter().any(|entry| entry.id == *id && entry.dock_record().is_some())
    }

    pub(super) fn dock_ready(&self, entry: &SaveIssue) -> bool {
        !self.checking && self.docks.task.is_none() && self.docks.values.contains_key(&entry.id.number())
            && entry.outcome.is_some_and(SaveOutcome::needs_attention) && !entry.dock_pending(&self.shown)
    }

    pub(super) fn dock_locatable(&self, entry: &SaveIssue) -> bool {
        matches!(self.docks.values.get(&entry.id.number()), Some(Reading::Position(_, Some(sides))) if sides.contains(&true))
    }

    pub(super) fn dock_words(&self, entry: &SaveIssue, change: &DockChange, lang: Lang) -> Words {
        let who = change.runtime.map_or_else(|| text(lang, "首页", "Home"), |runtime| Word::runtime(runtime).shared(lang));
        let verb = change.action.name(lang);
        let pending = entry.dock_pending(&self.shown);
        let reading = self.docks.values.get(&entry.id.number());
        let mut title = format!("{who} · {verb} #{}", entry.id.number());
        if matches!(reading, Some(Reading::Position(..) | Reading::Unread))
            && let Some(manifest) = entry.dock_record().and_then(|record| record.owner.as_ref()).and_then(|owner| owner.upgrade())
        {
            let name = crate::spec::said(&manifest.title, lang);
            if !name.is_empty() && name.chars().count() <= 24 && name.chars().all(|c| c.is_alphanumeric() || " .-_".contains(c)) {
                title = format!("{name} · {title}");
            }
        }
        let before = place(change.before, lang);
        let target = place(change.target, lang);
        let now = if self.docks.task.is_some() || self.checking || pending {
            Word::ReadingSetting.shared(lang)
        } else {
            match reading {
                Some(Reading::Position(dock, _)) => place(*dock, lang).into(),
                _ => text(lang, "无法核对", "Unavailable"),
            }
        };
        let values = match lang {
            Lang::Zh => format!("原位置 {before} · 目标 {target} · 现值 {now}"),
            Lang::En => format!("Was {before} · Target {target} · Now {now}"),
        };
        let status = entry.dock_record().map_or_else(|| Word::SavingSetting.shared(lang), |record| record.receipt.status(lang));
        let note = if pending {
            text(lang, "等保存结束后再核对。", "Wait for saving to finish.")
        } else if self.docks.task.is_some() || self.checking {
            Word::ReadingSetting.shared(lang)
        } else {
            match reading {
                Some(Reading::Missing) => text(lang, "无法核对原页面", "Can't verify the original page"),
                Some(Reading::Position(_, Some([false, false]))) => text(lang, "两侧都已关闭", "Both panels are off"),
                Some(Reading::Position(_, None)) => text(lang, "无法核对侧边翼开关", "Panel switches unavailable"),
                Some(Reading::Position(_, _)) if self.docks.changed.as_ref() == Some(&entry.id) => {
                    text(lang, "记录还在，请核对新值。", "Record kept. Check the new reading.")
                }
                Some(Reading::Position(_, _)) if entry.id.superseded() => text(lang, "较早的请求，请先核对", "Earlier request. Check first."),
                Some(Reading::Position(_, _)) => text(lang, "请先核对。已阅只移除这条记录。", "Check before marking as read."),
                _ => text(lang, "无法核对位置，请重新读取。", "Position unavailable. Reload to check."),
            }
        };
        let hint = match change.page.as_deref() {
            Some(page) if change.runtime.is_some() => format!("{page} · {note}").into(),
            None => text(lang, "无法核对原页面，已隐藏无效页键。", "Original page unavailable. Invalid page key hidden."),
            _ => note,
        };
        Words { title: title.into(), values: values.into(), status, hint }
    }
}

impl FreshSettings {
    pub(super) fn recheck_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.recheck_saves(window, cx);
        self.read_docks(None, window, cx);
    }

    pub(super) fn read_docks(&mut self, action: Option<(SaveId, bool)>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = &mut self.issues else { return };
        if !review.open || !review.shown.entries.iter().filter(attention).any(|entry| entry.dock().is_some()) {
            review.docks = Readings::default();
            return;
        }
        let generation = review.generation;
        let shown = review.shown.clone();
        let log = review.log.clone();
        let source = self.source.clone();
        let writing = self.writing.clone();
        let (reading, changes) = (self.reading.get(), self.changes);
        let target = action.as_ref().filter(|(_, locate)| *locate).map(|(id, _)| id.clone());
        review.docks.task = Some(cx.spawn_in(window, async move |this, cx| {
            writing.await;
            let copy = shown.clone();
            let latest = cx.background_spawn(async move { sample(&log, &*source, &copy, target.as_ref()) }).await;
            this.try_update_in(cx, |this, window, cx| {
                let Some(review) = &mut this.issues else { return };
                if !review.open || !Arc::ptr_eq(&shown, &review.shown) {
                    return;
                }
                review.docks.task = None;
                review.docks.changed = None;
                let Some(latest) = latest else {
                    review.docks.values.clear();
                    cx.notify();
                    return;
                };
                let old = std::mem::replace(&mut review.docks.values, latest.values);
                let live = generation == review.generation && reading == this.reading.get() && changes == this.changes;
                review.generation += 1;
                cx.notify();
                let Some((id, locate)) = action else { return };
                let Some(entry) = shown.entries.iter().find(|entry| entry.id == id) else { return };
                if !live || review.log.try_showing(&shown) == Ok(false) || !review.dock_ready(entry)
                    || !review.rows.iter().skip(review.start).take(PER_PAGE).any(|row| row.id == id)
                {
                    review.docks.changed = Some(id);
                    return;
                }
                if old.get(&id.number()) != review.docks.values.get(&id.number()) {
                    review.docks.changed = Some(id);
                    this.reload(cx);
                    return;
                }
                if !locate {
                    if !review.log.acknowledge_shown(&shown, &id) {
                        review.docks.changed = Some(id);
                    }
                    return;
                }
                let Some(change) = entry.dock() else { return };
                if !matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control)
                    || this.form.read(cx).is_searching() || !review.dock_locatable(entry)
                {
                    return;
                }
                let Some(key) = location(change, &this.known, latest.locate.as_ref(), review.docks.values[&id.number()]) else {
                    review.docks.changed = Some(id);
                    this.reload(cx);
                    return;
                };
                this.close_review(cx);
                this.go(WINGS.into(), window, cx);
                if this.rows.contains(&key) {
                    this.expect_locate_focus(window, cx);
                    this.wanted = Some(key);
                    this.point_wanted(window, cx);
                }
            });
        }));
    }
}

fn location(change: &DockChange, known: &Known, original: Option<&SwitchSnapshot>, reading: Reading) -> Option<SharedString> {
    let page = change.page.as_deref()?;
    let current = docks::original_page(&known.facts, &known.switches, page, change.runtime).ok()?;
    match (current, original) {
        (Some(now), Some(then)) if now.same_installation(then) => {}
        (None, None) if change.runtime.is_none() => {}
        _ => return None,
    }
    let key: SharedString = format!("{}{page}", docks::PREFIX).into();
    let row = docks::Row::read(known, key.clone(), SharedString::default()).ok()?;
    let sides = [known.wings.left.on, known.wings.right.on];
    (reading == Reading::Position(row.before_dock(), Some(sides)) && sides.contains(&true)).then_some(key)
}
