use std::rc::Rc;

use app_kit::{
    Lang, Size, Theme, Tone, button::Button, input::{EditorFocus, editor_focus}, text::Text, unit,
};
use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, Window, div,
};

use super::{Batch, List, Panel, Word};

type Tail = Rc<dyn Fn(&App) -> AnyElement>;

impl Batch {
    fn summary(&self, lang: Lang) -> String {
        let mut lines = Vec::new();
        if !self.pending.is_empty() {
            lines.push(Word::SidebarWaiting.text(lang).replace("{}", &self.pending.len().to_string()));
        } else if self.done > 0 {
            let word = if self.undo { Word::SidebarUndone } else { Word::Restored };
            lines.push(word.text(lang).replace("{}", &self.done.to_string()));
        }
        for (setting, reason, now) in &self.issues {
            let mut line = format!("{} · {}", setting.title().text(lang), reason.text(lang));
            if let Some(now) = now {
                line.push_str(" · ");
                line.push_str(now.label().text(lang));
            }
            lines.push(line);
        }
        lines.join("\n")
    }
}

impl List {
    pub(in crate::fresh::panels) fn footer(&mut self, window: &Window, cx: &App) -> Option<Tail> {
        let lang = self.lang;
        let batch = &self.general;
        if self.panel != Panel::Changed || batch.done == 0 && batch.issues.is_empty() && batch.pending.is_empty() {
            return self.changed_tail(window, cx);
        }
        let mut summary = batch.summary(lang);
        let mixed = self.is_restoring() || self.restore.has_issues();
        if mixed {
            summary = format!("{} · {summary}", Word::TabGeneral.text(lang));
        }
        let count = batch.saved.len();
        let undo = count > 0 && !self.busy();
        let revision = self.restore.revision;
        let keys = self.undo_keys;
        let in_list = self.is_in_list(window, cx);
        let bind = match editor_focus(window, cx) {
            EditorFocus::Floor => true,
            EditorFocus::Control => in_list || window.focused(cx).is_some_and(|handle| handle.tab_stop),
            EditorFocus::Arrows => in_list && window.context_stack().iter().any(|part| part.contains("Picking"))
                && !window.context_stack().iter().any(|part| part.contains("Input") || part.contains("Typing")),
            _ => false,
        };
        let shortcut = if bind { keys } else { "" };
        let back = self.back.0.clone();
        if count > 0 || self.busy() {
            self.undo_keys = "";
        }
        let tail = if self.general.pending.is_empty() { self.changed_tail(window, cx) } else { None };
        self.undo_keys = keys;
        let theme = Theme::of(cx);
        Some(Rc::new(move |cx| {
            let back = back.clone();
            let status = div().id("sidebar-general-result").role(Role::Status).aria_label(summary.clone())
                .max_h(theme.line_height(Size::S) * 5.0).overflow_y_scroll()
                .child(Text::plain("general-result", summary.clone()).size(Size::S).bold(true));
            let report = div().flex_none().w_full().px(unit(16.0)).py(theme.space(Size::S))
                .flex().flex_col().gap(theme.space(Size::S))
                .child(status)
                .children(undo.then(|| {
                    let label = Word::SidebarUndo.text(lang).replace("{}", &count.to_string());
                    let name = format!("{} · {} · {label}", Word::UndoSetting.text(lang), Word::TabGeneral.text(lang));
                    div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::S))
                        .child(div().flex_1().min_w_0().child(Text::plain("general-count", label).size(Size::S).paint(Tone::Dim)))
                        .child(Button::undo(("undo-general-restore", revision), Word::UndoSetting.shared(lang), shortcut)
                            .name(name)
                            .on_press(move |window, cx| {
                                let _ = back.update(cx, |view, cx| view.undo_sidebar_general(revision, window, cx));
                            }))
                }));
            div().w_full().flex_none().flex().flex_col().child(report)
                .children(tail.as_ref().map(|draw| draw(cx))).into_any_element()
        }))
    }
}
