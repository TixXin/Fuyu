use app_kit::{
    Lang, Size, Theme, Tone, button::{Button, ButtonStyle}, input::{EditorFocus, editor_focus},
    text::{Span, Text}, unit,
};
use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, WeakFocusHandle, Window, div,
};

use super::{Panels, Report, Word, docks, gestures, pages, plugin};
use crate::spec;

fn count(word: Word, n: usize, lang: Lang) -> String {
    word.text(lang).replace("{}", &n.to_string())
}

fn source(id: &str) -> String {
    let key = pages::field_of(id).unwrap_or(id);
    let Some((plugin, name)) = spec::parts(key) else { return key.to_owned() };
    format!("{plugin} › {name}")
}

impl Report {
    fn summary(&self, lang: Lang) -> String {
        let action = if self.undo { Word::SidebarUndone } else { Word::Restored };
        [
            (action, self.done), (Word::SidebarSkipped, self.skipped),
            (Word::SidebarUnconfirmed, self.unconfirmed), (Word::SidebarExpired, self.expired),
        ]
            .into_iter().filter(|(_, n)| *n != 0).map(|(word, n)| count(word, n, lang))
            .collect::<Vec<_>>().join(" · ")
    }
}

impl Panels {
    fn restore_keys(&self, window: &Window, cx: &App) -> &'static str {
        let mut layer = self.restore.layer.borrow_mut();
        if let Some(root) = layer.as_ref().and_then(WeakFocusHandle::upgrade)
            && (root.is_focused(window) || root.contains_focused(window, cx))
        {
            return "";
        }
        *layer = None;
        match editor_focus(window, cx) {
            EditorFocus::Floor => self.undo_keys,
            EditorFocus::Control => {
                if let Some(handle) = window.focused(cx) && !handle.tab_stop && !self.is_in_list(window, cx) {
                    *layer = Some(handle.downgrade());
                    return "";
                }
                self.undo_keys
            }
            _ => "",
        }
    }

    pub(in crate::fresh::panels) fn restore_tail(&self, window: &Window, cx: &App) -> Option<impl Fn(&App) -> AnyElement + use<>> {
        let (lang, theme) = (self.lang, Theme::of(cx));
        let rows = self.changes.iter().flat_map(|group| &group.items);
        let gestures = rows.clone().filter(|row| gestures::in_sidebar(&row.id)).count();
        let docks = rows.clone().filter(|row| docks::in_sidebar(&row.id)).count();
        let picked = self.changed.read(cx).picked();
        let selected = rows.clone().find(|row| {
            &row.id == picked && (self.allowed(&row.id) || (plugin(&row.id).is_some() && self.restore.blocked(&row.id).is_some()))
        }).map(|row| (row.id.clone(), row.label.clone()));
        let other = rows.filter(|row| !gestures::in_sidebar(&row.id) && !docks::in_sidebar(&row.id));
        let ids: Vec<_> = other.clone().filter(|row| self.allowed(&row.id)).map(|row| row.id.clone()).collect();
        let excluded = other.clone().filter(|row| self.restore.blocked(&row.id).is_some()).count();
        let skipped = other.count() - ids.len() - excluded;
        let restore = &self.restore;
        let revision = restore.revision;
        let undo = if self.is_restoring() { restore.past.count() } else { 0 };
        let busy = restore.busy();
        let summary = if let Some(batch) = &restore.run {
            count(Word::SidebarWaiting, batch.queue.len() + usize::from(batch.sending), lang)
        } else {
            restore.report.summary(lang)
        };
        let issues = &restore.report.issues;
        let has_problems = !busy && !issues.is_empty();
        let details: Vec<_> = issues.iter().map(|(id, reason)| {
            let label = self.changes.iter().flat_map(|group| &group.items)
                .find(|row| &row.id == id)
                .and_then(|row| Some(format!("{} › {}", plugin(id)?, row.label)))
                .unwrap_or_else(|| source(id));
            (id.clone(), format!("{label} · {}", reason.text(lang)))
        }).collect();
        let selected = selected.map(|(id, title)| {
            let why = restore.blocked(&id);
            let label = if plugin(&id).is_some() { format!("{} · {title}", source(&id)) } else { title.to_string() };
            (id, label, why)
        });
        if ids.is_empty() && undo == 0 && excluded + skipped + gestures + docks == 0 && summary.is_empty() {
            return None;
        }
        let back = self.back.clone();
        let keys = self.restore_keys(window, cx);
        Some(move |_: &App| {
            let (all, one, chosen, link) = (back.clone(), back.clone(), back.clone(), back.clone());
            let ids = ids.clone();
            let label = count(Word::RestoreAll, ids.len(), lang);
            let more = [
                (Word::SidebarSkipped, excluded), (Word::RestoreSkipped, skipped),
                (Word::GestureSkipped, gestures), (Word::DockSkipped, docks),
            ]
                .into_iter().filter(|(_, n)| *n != 0).map(|(word, n)| count(word, n, lang))
                .collect::<Vec<_>>().join(" · ");
            let status = div().id("restore-news").max_h(theme.line_height(Size::S) * 5.0).overflow_y_scroll().px(theme.space(Size::S))
                .children((!summary.is_empty()).then(|| {
                    div().id("restore-counts").role(Role::Status).aria_label(summary.clone())
                        .child(Text::plain("summary", summary.clone()).size(Size::S).bold(true))
                }))
                .children(has_problems.then(|| {
                    let spans = details.iter().enumerate().map(|(index, (id, words))| {
                        let prefix = if index == 0 { "" } else { "\n" };
                        Span::new(format!("{prefix}{words}")).link(id.clone())
                    });
                    Text::new("issues", spans).size(Size::S).on_link(move |id, window, cx| {
                        let _ = link.update(cx, |view, cx| {
                            let page = pages::page_of(&id);
                            if plugin(&id).is_some_and(|id| !view.known.facts.entries.iter().any(|e| e.plugin == id)) {
                                return;
                            }
                            view.land(window, cx);
                            view.go(page.to_owned().into(), window, cx);
                            view.point_field(super::Panel::Changed, &id, window, cx);
                        });
                    })
                }))
                .children((!more.is_empty()).then(|| Text::plain("skipped", more).size(Size::S).paint(Tone::Dim)));
            div().flex_none().w_full().px(unit(8.0)).py(theme.space(Size::M)).flex().flex_col().gap(theme.space(Size::S))
                .children((!summary.is_empty() || excluded + skipped + gestures + docks > 0).then_some(status))
                .children((undo > 0).then(|| {
                    let words = count(Word::SidebarUndo, undo, lang);
                    div().w_full().flex().items_center().gap(theme.space(Size::S))
                        .child(div().flex_1().min_w_0().pl(theme.space(Size::S))
                            .child(Text::plain("restored", words).size(Size::S).paint(Tone::Dim)))
                        .child(Button::undo(("undo-restore", revision), Word::UndoSetting.shared(lang), keys).on_press(move |window, cx| {
                            let _ = one.update(cx, |this, cx| this.undo_restore(revision, window, cx));
                        }))
                }))
                .children(selected.clone().filter(|_| !busy).map(|(id, name, why)| {
                    let action = why.unwrap_or(Word::SidebarSelected);
                    Button::new((gpui::ElementId::from(("restore-picked", revision)), id.clone()), action.shared(lang))
                        .wide(true).size(Size::S).style(ButtonStyle::Ghost)
                        .name(format!("{} · {name}", action.text(lang))).disabled(why.is_some())
                        .on_press(move |window, cx| {
                            let _ = chosen.update(cx, |view, cx| view.restore(revision, vec![id.clone()], window, cx));
                        })
                }))
                .children((!busy && !ids.is_empty()).then(|| {
                    Button::new(("restore-all", revision), label).wide(true).icon("rotate-ccw")
                        .confirm(Word::RestoreAllAsk.shared(lang)).on_press(move |window, cx| {
                            let _ = all.update(cx, |this, cx| this.restore(revision, ids.clone(), window, cx));
                        })
                }))
                .into_any_element()
        })
    }
}
