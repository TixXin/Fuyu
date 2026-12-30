use gpui::{App, FocusHandle, Window};

use super::{PER_PAGE, Review, SaveId, SaveSnapshot, attention};

pub(super) struct Row {
    pub(super) id: SaveId,
    pub(super) focus: FocusHandle,
}

pub(super) fn rows(shown: &SaveSnapshot, before: &[Row], cx: &App) -> Vec<Row> {
    shown.entries.iter().filter(attention).map(|entry| {
        let focus = before.iter().find(|row| row.id == entry.id)
            .map(|row| row.focus.clone()).unwrap_or_else(|| cx.focus_handle());
        Row { id: entry.id.clone(), focus }
    }).collect()
}

impl Review {
    pub(super) fn follow(&mut self, shown: &SaveSnapshot, reloading: bool, window: &mut Window, cx: &mut App) {
        let rows = rows(shown, &self.rows, cx);
        let last = rows.len().saturating_sub(1) / PER_PAGE * PER_PAGE;
        let lost_page = self.start > last;
        self.start = self.start.min(last);
        if self.open {
            if let Some(old) = self.rows.iter().find(|row| row.focus.contains_focused(window, cx)) {
                if let Some(index) = rows.iter().position(|row| row.id == old.id) {
                    self.start = index / PER_PAGE * PER_PAGE;
                    window.focus(&old.focus, cx);
                } else {
                    window.focus(&self.heading, cx);
                }
            } else if lost_page && self.previous.contains_focused(window, cx)
                || self.start == last && self.next.contains_focused(window, cx)
                || reloading && self.reload.contains_focused(window, cx)
                || self.omitted.contains_focused(window, cx)
            {
                window.focus(&self.heading, cx);
            }
        }
        self.rows = rows;
    }

    pub(super) fn turn(&mut self, next: bool, window: &mut Window, cx: &mut App) {
        let start = if next {
            self.start + PER_PAGE
        } else {
            self.start.saturating_sub(PER_PAGE)
        };
        if start == self.start || start >= self.rows.len() {
            return;
        }
        self.cancel_keep();
        self.start = start;
        window.focus(&self.rows[start].focus, cx);
    }
}
