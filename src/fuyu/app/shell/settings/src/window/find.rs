use app_kit::{
    Size, Tone,
    empty::{Empty, EmptyKind},
    form::Value,
    input::draw,
    list::{Group, ListSpec, Row},
    text::Text,
    toggle::Toggle,
};
use gpui::{Context, IntoElement, SharedString, Window};

use super::{SettingsWindow, hits};
use crate::{Word, pages};

impl SettingsWindow {
    pub(super) fn look_up(&mut self, cx: &mut Context<Self>) {
        if self.query.is_empty() {
            self.hits.clear();
            self.found.update(cx, |list, cx| list.fed_by(None, cx));
            return;
        }
        let mut initials = std::mem::take(&mut self.initials);
        self.hits = hits::look(&self.query, &self.now(), &mut initials);
        self.initials = initials;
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
            if let (Some(on), Some(field)) = (hit.toggle, hit.field.clone()) {
                let this = cx.entity().downgrade();
                let title = hit.title.clone();
                row.trail.push(draw(move |_, _| {
                    let (this, field) = (this.clone(), field.clone());
                    Toggle::new("switch", title.clone(), on).bare()
                        .on_change(move |on, window, cx| {
                            let _ = this.update(cx, |this, cx| {
                                this.change(&field, &Value::Flag(on), window, cx);
                            });
                        })
                        .into_any_element()
                }));
            }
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
            list.fed_by(Some(&self.search), cx);
            list.respec(spec, cx);
            list.put_rows(0, rows, cx);
        });
    }

    pub(super) fn follow(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hit) = self.hits.get(at).cloned() else {
            return;
        };
        let results = (self.query.clone(), at);
        self.turn(hit.page, hit.plugin, window, cx);
        self.results = Some(results);
        if let Some(field) = hit.field {
            self.opened = None;
            self.point_at(field, window, cx);
        } else {
            window.focus(&self.handle, cx);
        }
    }

    pub(super) fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.query = SharedString::default();
        self.search.update(cx, |search, cx| search.set_text("", window, cx));
        self.look_up(cx);
        self.start_search(window, cx);
        cx.notify();
    }

    pub(super) fn back_to_results(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((query, at)) = self.results.take() else { return };
        self.search.update(cx, |search, cx| search.set_text(query.clone(), window, cx));
        self.query = query;
        self.look_up(cx);
        self.start_search(window, cx);
        cx.defer_in(window, move |this, _, cx| {
            this.found.update(cx, |found, cx| found.show(at, cx));
        });
        cx.notify();
    }

    pub(super) fn start_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |search, cx| search.focus(window, cx));
    }
}
