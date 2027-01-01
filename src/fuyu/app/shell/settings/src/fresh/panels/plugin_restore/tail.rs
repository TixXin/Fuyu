mod details;
mod label;

pub(super) use details::Details;
pub(super) use label::Label;

use app_kit::{
    Lang, Size, Theme, Tone, button::{Button, ButtonStyle}, input::{EditorFocus, editor_focus},
    popover::Popover, text::{Span, Text}, unit,
};
use gpui::{
    AnyElement, App, AppContext, InteractiveElement, IntoElement, ParentElement, Role,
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
        let restore = &self.restore;
        let selected = rows.clone().find(|row| {
            &row.id == picked && (self.allowed(&row.id) || (plugin(&row.id).is_some() && self.restore.blocked(&row.id).is_some()))
        }).map(|row| (row.id.clone(), row.label.clone()));
        let other = rows.filter(|row| !gestures::in_sidebar(&row.id) && !docks::in_sidebar(&row.id));
        let ids: Vec<_> = other.clone().filter(|row| self.allowed(&row.id)).map(|row| row.id.clone()).collect();
        let excluded = other.clone().filter(|row| restore.blocked(&row.id).is_some()).count();
        let skipped = other.count() - ids.len() - excluded;
        let revision = restore.revision;
        let undo = if self.is_restoring() { restore.past.count() } else { 0 };
        let busy = restore.busy();
        let summary = if let Some(batch) = &restore.run {
            count(Word::SidebarWaiting, batch.queue.len() + usize::from(batch.sending), lang)
        } else {
            restore.report.summary(lang)
        };
        let issues = &restore.report.issues;
        let compact = issues.iter().any(|issue| super::desktop::handles(&issue.id))
            && window.viewport_size().height <= unit(crate::fresh::LEAST.1 * theme.font_scale).to_pixels(window.rem_size());
        let details: Vec<_> = issues.iter().filter(|issue| plugin(&issue.id).is_none()).map(|issue| {
            if super::desktop::handles(&issue.id) {
                return (issue.id.clone(), super::desktop::problem(issue.reason, lang));
            }
            (issue.id.clone(), format!("{} · {}", source(&issue.id), issue.reason.text(lang)))
        }).collect();
        let has_problems = !busy && !details.is_empty();
        let plugins = restore.past.plugins.len();
        let show_details = !busy && (plugins > 0 || issues.len() > details.len());
        let single = if undo == 1 && let [target] = restore.past.plugins.as_slice() {
            target.label.as_ref().map(|label| {
                let id = &target.row.id;
                (label.origin(id, lang), label.title(id, lang, true), label.title(id, lang, false))
            })
        } else { None };
        let opened = restore.details.clone();
        let active = opened.as_ref().map(|details| details.entity_id());
        let operation = restore.operation;
        let selected = selected.map(|(id, title)| {
            let why = restore.blocked(&id);
            let label = if plugin(&id).is_some() { format!("{} · {title}", source(&id)) } else { title.to_string() };
            (id, label, why)
        });
        if ids.is_empty() && undo == 0 && excluded + skipped + gestures + docks == 0 && summary.is_empty() {
            return None;
        }
        let back = self.back.clone();
        let keys = if opened.is_none() { self.restore_keys(window, cx) } else { "" };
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
            let lines = if compact { 2.0 } else { 5.0 };
            let status = div().id("restore-news").max_h(theme.line_height(Size::S) * lines).overflow_y_scroll().px(theme.space(Size::S))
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
                            view.land(window, cx);
                            view.go(page.to_owned().into(), window, cx);
                            view.point_field(super::Panel::Changed, &id, window, cx);
                        });
                    })
                }))
                .children((!more.is_empty()).then(|| Text::plain("skipped", more).size(Size::S).paint(Tone::Dim)));
            let review = show_details.then(|| {
                let back = back.clone();
                let open = opened.clone();
                let showing = active.is_some();
                let name = Word::RestoreResults.shared(lang);
                let trigger = Button::new(("restore-details", operation), Word::PluginDetails.shared(lang))
                    .size(Size::S).name(format!("{name} · {summary}"));
                Popover::button(("restore-popover", operation), trigger, move |_, _| {
                    open.clone().map_or_else(|| div().into_any_element(), |body| body.into_any_element())
                }).in_the_middle().own_shortcuts().width(520.0).name(name).open(showing)
                    .on_open(move |want, _, cx| {
                        let _ = back.update(cx, |view, cx| {
                            if view.panels.restore.operation != operation || view.panels.list.busy()
                                || view.panels.panel != super::Panel::Changed || want == showing
                                || view.panels.restore.details.as_ref().map(|body| body.entity_id()) != active
                                || want && (view.panels.restore.revision != revision || !view.sides.read(cx).is_open())
                            {
                                return;
                            }
                            let owner = cx.weak_entity();
                            view.panels.bound_tail = None;
                            view.panels.restore.details = want.then(|| cx.new(|cx| Details::new(owner, cx)));
                            cx.notify();
                        });
                    })
            });
            let words = count(Word::SidebarUndo, undo, lang);
            let undo_name = match &single {
                Some((origin, _, field)) => format!("{} · {origin} · {field}", Word::UndoSetting.text(lang)),
                None if show_details => format!("{} · {words}", Word::UndoSetting.text(lang)),
                None => Word::UndoSetting.text(lang).to_owned(),
            };
            let (pad, gap) = if compact { (Size::Xs, Size::Xs) } else { (Size::M, Size::S) };
            div().flex_none().w_full().px(unit(8.0)).py(theme.space(pad)).flex().flex_col().gap(theme.space(gap))
                .children((!summary.is_empty() || excluded + skipped + gestures + docks > 0).then_some(status))
                .children((undo > 0 && show_details).then(|| {
                    let label = single.as_ref().map_or_else(|| words.clone(), |(_, field, _)| {
                        format!("{} · {field}", Word::RestoreAvailable.text(lang))
                    });
                    div().w_full().px(theme.space(Size::S)).flex().flex_col()
                        .child(Text::plain("undo-field", label).size(Size::S).lines(2))
                        .children(single.as_ref().map(|(origin, _, _)| {
                            Text::plain("undo-source", origin.clone()).size(Size::S).paint(Tone::Dim).lines(2)
                        }))
                }))
                .children((undo > 0 || show_details).then(|| {
                    div().w_full().flex().flex_wrap().justify_between().items_center().gap(theme.space(Size::Xs))
                        .children(review)
                        .children((!show_details).then(|| div().flex_1().min_w_0().pl(theme.space(Size::S))
                            .child(Text::plain("restored", words).size(Size::S).paint(Tone::Dim))))
                        .children((undo > 0).then(|| {
                            Button::undo(("undo-restore", revision), Word::UndoSetting.shared(lang), keys)
                                .name(undo_name).on_press(move |window, cx| {
                                    let _ = one.update(cx, |this, cx| {
                                        if active.is_none() && this.panels.restore.details.is_none() {
                                            this.undo_restore(revision, window, cx);
                                        }
                                    });
                                })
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
