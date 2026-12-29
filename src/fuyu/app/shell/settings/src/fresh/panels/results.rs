use std::collections::HashSet;

use app_kit::{
    Lang, Radius, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    icon::Icon,
    lively, plain_key,
    side_nav::{NavItem, NavPicked, NavSection},
    text::{Span, Text},
    unit,
};
use gpui::{
    Context, EventEmitter, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Window, div, prelude::FluentBuilder, px, transparent_black,
};

use super::pages;
use crate::Word;

pub(super) const TO_CHANGED: &str = "@changed";
const OPEN_GROUPS: usize = 8;
const MANY: usize = 10;

fn lit(title: &str, words: &[String]) -> Vec<Span> {
    let mut low = String::with_capacity(title.len());
    let mut map: Vec<(usize, usize)> = Vec::with_capacity(title.len());
    for (orig_start, ch) in title.char_indices() {
        let orig_end = orig_start + ch.len_utf8();
        for lower in ch.to_lowercase() {
            let mut buf = [0u8; 4];
            let encoded = lower.encode_utf8(&mut buf);
            low.push_str(encoded);
            for _ in 0..encoded.len() {
                map.push((orig_start, orig_end));
            }
        }
    }
    let mut marks = vec![false; title.len()];
    for word in words.iter().filter(|word| !word.is_empty()) {
        let needle = word.to_lowercase();
        for (at, matched) in low.match_indices(needle.as_str()) {
            let end = at + matched.len();
            if let (Some(&(start, _)), Some(&(_, stop))) = (map.get(at), map.get(end.saturating_sub(1))) {
                marks[start..stop].fill(true);
            }
        }
    }
    let mut spans: Vec<Span> = Vec::new();
    let mut from = 0;
    while from < title.len() {
        let on = marks[from];
        let to = marks[from..].iter().position(|mark| *mark != on).map_or(title.len(), |more| from + more);
        let span = Span::new(title[from..to].to_owned());
        spans.push(if on { Span { tone: Some(Tone::Accent), ..span.bold() } } else { span });
        from = to;
    }
    spans
}

fn alone(group: &NavSection) -> Option<NavItem> {
    let [item] = group.items.as_slice() else { return None };
    let label = match item.label.split_once('\n') {
        Some(_) if pages::field_of(&item.id).is_none() => item.label.clone(),
        _ if pages::field_of(&item.id).is_none() => group.title.clone(),
        Some((title, more)) => format!("{title}\n{} · {more}", group.title).into(),
        None => format!("{}\n{}", item.label, group.title).into(),
    };
    Some(NavItem { icon: group.icon.clone(), label, ..item.clone() })
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Entry {
    Group { at: usize, page: SharedString, folded: bool },
    Row(SharedString),
}

pub(super) struct Results {
    pub(super) is_idle: bool,
    pub(super) words: Vec<String>,
    pub(super) groups: Vec<NavSection>,
    folded: HashSet<usize>,
    pub(super) picked: SharedString,
    picked_group: Option<usize>,
    pub(super) focus: FocusHandle,
    scroll: ScrollHandle,
}

impl EventEmitter<NavPicked> for Results {}

impl Results {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        Self {
            is_idle: true,
            words: Vec::new(),
            groups: Vec::new(),
            folded: HashSet::new(),
            picked: SharedString::default(),
            picked_group: None,
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            scroll: ScrollHandle::new(),
        }
    }

    pub(super) fn replace(&mut self, mut groups: Vec<NavSection>, typed: bool, cx: &mut Context<Self>) {
        for group in groups.iter_mut().filter(|group| group.items.len() > 1) {
            group.items.retain(|item| pages::field_of(&item.id).is_some());
        }
        fn page(group: &NavSection) -> Option<&str> {
            group.items.first().map(|item| pages::page_of(&item.id))
        }
        if typed || !self.groups.iter().map(page).eq(groups.iter().map(page)) {
            self.folded = (OPEN_GROUPS..groups.len()).collect();
            self.picked_group = None;
        }
        self.groups = groups;
        if self.picked_group.is_some_and(|at| at >= self.groups.len()) {
            self.picked_group = None;
        }
        if typed || !self.groups.iter().flat_map(|group| &group.items).any(|row| row.id == self.picked) {
            self.picked = SharedString::default();
            if self.picked_group.is_none() {
                self.scroll.scroll_to_item(0);
            }
        }
        cx.notify();
    }

    fn has_caption(&self) -> bool {
        if self.is_idle {
            return true;
        }
        let total: usize = self.groups.iter().map(|group| group.items.len()).sum();
        total > MANY
    }

    fn caption(&self, lang: Lang) -> Option<SharedString> {
        if self.is_idle {
            Some(Word::SearchCommon.shared(lang))
        } else {
            let total: usize = self.groups.iter().map(|group| group.items.len()).sum();
            (total > MANY).then(|| Word::SearchTotal.text(lang).replace("{}", &total.to_string()).into())
        }
    }

    fn entries(&self) -> Vec<(usize, Entry)> {
        let mut cursor = usize::from(self.has_caption());
        let mut made = Vec::new();
        for (at, group) in self.groups.iter().enumerate() {
            if let Some(item) = alone(group) {
                made.push((cursor, Entry::Row(item.id)));
                cursor += 1;
                continue;
            }
            let folded = self.folded.contains(&at);
            let page = group.items.first().map(|item| SharedString::from(pages::page_of(&item.id).to_owned())).unwrap_or_default();
            made.push((cursor, Entry::Group { at, page, folded }));
            cursor += 1;
            if !folded {
                for row in &group.items {
                    made.push((cursor, Entry::Row(row.id.clone())));
                    cursor += 1;
                }
            }
        }
        made
    }

    fn pick(&mut self, id: SharedString, cx: &mut Context<Self>) {
        self.picked_group = None;
        self.picked = id.clone();
        cx.emit(NavPicked(id));
        cx.notify();
    }

    pub(super) fn first(&mut self, cx: &mut Context<Self>) -> bool {
        let found = self.entries().into_iter().find_map(|(at, entry)| match entry {
            Entry::Row(id) => Some((at, id)),
            Entry::Group { .. } => None,
        });
        let Some((at, id)) = found else { return false };
        self.scroll.scroll_to_item(at.saturating_sub(1));
        self.pick(id, cx);
        true
    }

    fn navigate(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = plain_key(event) else { return };
        let rows = self.entries();
        let current = rows.iter().position(|(_, entry)| match entry {
            Entry::Group { at, .. } => self.picked_group == Some(*at),
            Entry::Row(id) => self.picked_group.is_none() && *id == self.picked,
        });
        if matches!(key, "left" | "right") {
            let Some((_, Entry::Group { at, folded, .. })) = current.and_then(|pos| rows.get(pos)) else { return };
            let want_open = key == "right";
            if want_open == *folded {
                cx.stop_propagation();
                if want_open {
                    self.folded.remove(at);
                } else {
                    self.folded.insert(*at);
                }
                cx.notify();
            }
            return;
        }
        let last = rows.len().saturating_sub(1);
        let next = match key {
            "home" => 0,
            "end" => last,
            "up" => current.unwrap_or(0).saturating_sub(1),
            "down" => current.map_or(0, |at| (at + 1).min(last)),
            "enter" | "space" => current.unwrap_or(0),
            _ => return,
        };
        let Some((child_at, entry)) = rows.get(next).cloned() else { return };
        let activating = matches!(key, "enter" | "space");
        if !activating {
            cx.stop_propagation();
        }
        self.scroll.scroll_to_item(child_at);
        match entry {
            Entry::Row(id) => self.pick(id, cx),
            Entry::Group { at, page, folded } => {
                if activating {
                    cx.stop_propagation();
                    if folded {
                        self.folded.remove(&at);
                        cx.notify();
                    } else if !page.is_empty() {
                        self.pick(page, cx);
                    }
                } else {
                    self.picked_group = Some(at);
                    self.picked = SharedString::default();
                    cx.notify();
                }
            }
        }
    }

    fn row(&self, item: &NavItem, theme: &Theme, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let picked = self.picked_group.is_none() && self.picked == item.id;
        let colors = theme.colors;
        let edge = if self.focus.is_focused(window) { colors.focus } else { colors.edge_on };
        let id = item.id.clone();
        let (title, detail) = item.label.split_once('\n').unwrap_or((&item.label, ""));
        div()
            .id(id.clone())
            .role(Role::ListBoxOption)
            .aria_label(item.label.clone())
            .aria_selected(picked)
            .flex_none()
            .when(item.icon.is_none(), |row| row.ml(unit(24.0)))
            .pl(theme.space(Size::M))
            .pr(theme.space(Size::S))
            .py(theme.space(Size::S))
            .rounded(theme.radius(Radius::Medium))
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .when(picked, |row| row.bg(colors.hover).border_color(edge))
            .when(!picked, |row| row.hover(move |style| style.bg(colors.hover).border_color(colors.edge_over)))
            .on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.focus, cx);
                this.pick(id.clone(), cx);
            }))
            .child(div().flex().items_center().gap(theme.space(Size::M))
                .children(item.icon.clone().map(|icon| Icon::new(icon).size(Size::M).paint(Tone::Dim)))
                .child(div().flex_1().min_w_0().child(Text::new("title", lit(title, &self.words)).paint(if picked || item.icon.is_some() { Tone::Plain } else { Tone::Dim }))))
            .when(!detail.is_empty(), |row| row.child(div().when(item.icon.is_some(), |line| line.pl(theme.icon_size(Size::M) + theme.space(Size::M)))
                .child(Text::plain("detail", detail.to_owned()).size(Size::S).paint(Tone::Dim))))
    }
}

impl Render for Results {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let live = lively(cx);
        let focused = self.focus.is_focused(window);
        let mut list = div()
            .id("search-results")
            .role(Role::ListBox)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::navigate))
            .size_full()
            .flex().flex_col()
            .px(unit(8.0)).pb(unit(8.0))
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        if let Some(caption) = self.caption(theme.lang) {
            list = list.child(div().flex_none().px(theme.space(Size::M)).py(theme.space(Size::S)).child(Text::plain("caption", caption).size(Size::S).paint(Tone::Dim)));
        }
        for (at, group) in self.groups.iter().enumerate() {
            if let Some(item) = alone(group) {
                list = list.child(self.row(&item, &theme, window, cx));
                continue;
            }
            let folded = self.folded.contains(&at);
            let group_picked = self.picked_group == Some(at);
            let page = group.items.first().map(|item| SharedString::from(pages::page_of(&item.id).to_owned()));
            let key_page = page.clone();
            let fold = Button::icon_only("fold", if folded { "chevron-right" } else { "chevron-down" }, format!("{} · {}", Word::FoldGroup.text(theme.lang), group.title))
                .style(ButtonStyle::Ghost).size(Size::S).expanded(!folded)
                .on_press({
                    let this = cx.weak_entity();
                    move |_, cx| {
                        let _ = this.update(cx, |this, cx| {
                            if !this.folded.remove(&at) {
                                this.folded.insert(at);
                            }
                            cx.notify();
                        });
                    }
                });
            let heading = div()
                .id(("group", at))
                .tab_index(0)
                .tab_stop(live)
                .border(px(if theme.contrast { 3.0 } else { 1.5 }))
                .border_color(if group_picked && focused { colors.focus } else if group_picked { colors.edge_on } else { transparent_black() })
                .when(group_picked, |row| row.bg(colors.hover))
                .focus_visible(move |style| style.bg(colors.hover).border_color(colors.focus))
                .role(Role::Button)
                .aria_label(group.title.clone())
                .aria_expanded(!folded)
                .flex_none()
                .flex().items_center().gap(theme.space(Size::M))
                .when(at > 0, |row| row.mt(theme.space(Size::M)))
                .px(theme.space(Size::M)).py(theme.space(Size::S))
                .rounded(theme.radius(Radius::Medium))
                .cursor_pointer()
                .hover(move |style| style.bg(colors.hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    window.focus(&this.focus, cx);
                    if let Some(page) = &page {
                        this.pick(page.clone(), cx);
                    }
                }))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    let Some(key) = plain_key(event) else { return };
                    match key {
                        "enter" | "space" if !event.is_held => {
                            cx.stop_propagation();
                            window.focus(&this.focus, cx);
                            if let Some(page) = &key_page {
                                this.pick(page.clone(), cx);
                            }
                        }
                        "right" if this.folded.remove(&at) => {
                            cx.stop_propagation();
                            cx.notify();
                        }
                        "left" if this.folded.insert(at) => {
                            cx.stop_propagation();
                            cx.notify();
                        }
                        _ => {}
                    }
                }))
                .children(group.icon.clone().map(|icon| Icon::new(icon).size(Size::M).paint(Tone::Dim)))
                .child(div().flex_1().min_w_0().child(Text::plain("page", group.title.clone())))
                .children(folded.then(|| Text::plain("count", group.items.len().to_string()).size(Size::S).paint(Tone::Dim)))
                .child(fold);
            list = list.child(heading);
            if !folded {
                list = list.children(group.items.iter().map(|item| self.row(item, &theme, window, cx)));
            }
        }
        list
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext, TestAppContext};

    use super::*;

    #[test]
    fn what_was_typed_is_lit_in_a_title_and_nothing_else() {
        let parts = |title: &str, words: &[&str]| {
            let words: Vec<_> = words.iter().map(|word| (*word).to_owned()).collect();
            lit(title, &words).into_iter().map(|span| (span.text.to_string(), span.bold)).collect::<Vec<_>>()
        };
        assert_eq!(parts("剪贴板历史", &["贴板"]), [("剪".into(), false), ("贴板".into(), true), ("历史".into(), false)]);
        assert_eq!(parts("Clipboard history", &["clip", "hist"]), [("Clip".into(), true), ("board ".into(), false), ("hist".into(), true), ("ory".into(), false)]);
        assert_eq!(parts("计时器", &["jsq"]), [("计时器".into(), false)]);
        assert_eq!(parts("Café menu", &["é"]), [("Caf".into(), false), ("é".into(), true), (" menu".into(), false)]);
        assert_eq!(parts("Éclair", &["é"]), [("É".into(), true), ("clair".into(), false)]);
        assert_eq!(parts("Über", &["ü"]), [("Ü".into(), true), ("ber".into(), false)]);
        assert_eq!(parts("İstanbul", &["i"]), [("İ".into(), true), ("stanbul".into(), false)]);
        assert!(parts("", &["a"]).is_empty());
    }

    #[gpui::test]
    fn results_entries_include_caption_offset_and_folded_groups(cx: &mut TestAppContext) {
        let results = cx.new(Results::new);
        let groups: Vec<_> = (0..10).map(|i| {
            NavSection::new([
                NavItem::new(format!("p{i}|a"), format!("A {i}")),
                NavItem::new(format!("p{i}|b"), format!("B {i}")),
            ]).titled(format!("Group {i}"))
        }).collect();
        results.update(cx, |results, cx| {
            results.is_idle = false;
            results.replace(groups, true, cx);
            assert!(results.has_caption());
            let entries = results.entries();
            assert_eq!(entries[0].0, 1);
            assert!(matches!(entries[0].1, Entry::Group { at: 0, folded: false, .. }));
            let last = entries.last().unwrap();
            assert!(matches!(last.1, Entry::Group { at: 9, folded: true, .. }));
            assert_eq!(last.0, 1 + 8 * 3 + 1);
        });
    }

    #[gpui::test]
    fn results_navigate_ignores_modifiers_and_unfolds_folded_group(cx: &mut TestAppContext) {
        let (results, cx) = cx.add_window_view(|_, cx| Results::new(cx));
        let groups: Vec<_> = (0..10).map(|i| {
            NavSection::new([
                NavItem::new(format!("p{i}|a"), format!("A {i}")),
                NavItem::new(format!("p{i}|b"), format!("B {i}")),
            ]).titled(format!("Group {i}"))
        }).collect();
        results.update_in(cx, |results, window, cx| {
            results.is_idle = false;
            results.replace(groups, true, cx);
            let event = |key: &str, modifiers: gpui::Modifiers| KeyDownEvent {
                keystroke: gpui::Keystroke { key: key.into(), modifiers, ..Default::default() },
                is_held: false,
                prefer_character_input: false,
            };
            results.navigate(&event("end", gpui::Modifiers::control()), window, cx);
            assert_eq!(results.picked_group, None);
            assert!(results.picked.is_empty());
            results.navigate(&event("end", gpui::Modifiers::default()), window, cx);
            assert_eq!(results.picked_group, Some(9));
            assert!(results.folded.contains(&9));
            results.navigate(&event("right", gpui::Modifiers::default()), window, cx);
            assert!(!results.folded.contains(&9));
            results.navigate(&event("down", gpui::Modifiers::default()), window, cx);
            assert_eq!(results.picked, "p9|a");
        });
    }
}
