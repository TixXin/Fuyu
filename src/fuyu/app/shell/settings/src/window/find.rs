use app_kit::{
    Size, Tone,
    empty::{Empty, EmptyKind},
    input::draw,
    list::{Group, ListSpec, Row},
    text::Text,
};
use gpui::{Context, IntoElement, SharedString, Window};

use super::{SettingsWindow, hits};
use crate::{
    Word,
    pages::{self, PLUGINS},
};

impl SettingsWindow {
    pub(super) fn look_up(&mut self, cx: &mut Context<Self>) {
        self.hits = hits::look(&self.query, &self.now());
        let lang = self.lang;
        let mut groups: Vec<Group> = Vec::new();
        for hit in &self.hits {
            match groups.last_mut() {
                Some(group) if group.id == hit.page => group.count += 1,
                _ => groups.push(Group {
                    id: hit.page.into(),
                    title: pages::find(hit.page)
                        .map(|page| page.title(lang))
                        .unwrap_or_default(),
                    count: 1,
                    collapsed: false,
                }),
            }
        }
        let spec = ListSpec {
            name: Word::Search.shared(lang),
            total: self.hits.len(),
            groups,
            picks: false,
            tallest: None,
            empty: Some(draw(move |_, _| {
                Empty::new(
                    "nothing",
                    EmptyKind::NoMatch,
                    Word::SearchNothing.shared(lang),
                )
                .hint(Word::SearchHint.shared(lang))
                .into_any_element()
            })),
        };
        let rows = self.hits.iter().enumerate().map(|(at, hit)| {
            let mut row = Row::new(SharedString::from(at.to_string()), hit.title.clone());
            row.presses = true;
            if !hit.help.is_empty() {
                let help = hit.help.clone();
                row.extra = Some(draw(move |_, _| {
                    Text::plain("help", help.clone())
                        .size(Size::S)
                        .paint(Tone::Dim)
                        .lines(1)
                        .into_any_element()
                }));
            }
            row
        });
        let rows = rows.collect();
        self.found.update(cx, |list, cx| {
            list.respec(spec, cx);
            list.put_rows(0, rows, cx);
        });
    }

    pub(super) fn follow(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hit) = self.hits.get(at).cloned() else {
            return;
        };
        self.turn(hit.page, hit.plugin.clone(), window, cx);
        if hit.page == PLUGINS {
            self.opened = hit.plugin;
        }
        if let Some(field) = hit.field {
            let scroll = self.scroll.clone();
            self.form
                .update(cx, |form, cx| form.point(field, Some(scroll), cx));
        }
        window.focus(&self.handle, cx);
    }

    pub(super) fn start_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |search, cx| search.focus(window, cx));
    }
}
