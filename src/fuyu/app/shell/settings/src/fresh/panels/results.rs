use std::collections::HashMap;

use app_kit::{
    Radius, Reached, Ring, Size, Theme, Tone,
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
    WeakFocusHandle, Window, div, prelude::FluentBuilder, transparent_black,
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
        spans.push(if on { span.bold().tone(Tone::Accent) } else { span });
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    Common,
    Total(usize),
    Group(usize),
    Row { group: usize, item: usize },
}

fn group_key(group: &NavSection) -> (&str, bool) {
    let id = &group.items[0].id;
    (pages::page_of(id), pages::good_of(id).is_some())
}

struct Heading {
    focus: FocusHandle,
    folded: bool,
}

pub(super) struct Results {
    pub(super) is_idle: bool,
    pub(super) words: Vec<String>,
    pub(super) groups: Vec<NavSection>,
    entries: Vec<Entry>,
    headings: HashMap<usize, Heading>,
    last_focus: Option<WeakFocusHandle>,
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
            entries: Vec::new(),
            headings: HashMap::new(),
            last_focus: None,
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
        groups.retain(|group| !group.items.is_empty());
        let changed = typed || self.is_idle != matches!(self.entries.first(), Some(Entry::Common))
            || self.groups.len() != groups.len()
            || self.groups.iter().zip(&groups).any(|(old, new)| {
                old.title != new.title || old.items.len() != new.items.len()
                    || old.items.iter().zip(&new.items).any(|(a, b)| a.id != b.id || a.label != b.label)
            });
        if !changed {
            self.groups = groups;
            cx.notify();
            return;
        }
        let mut previous = HashMap::new();
        if typed {
            self.headings.clear();
            self.picked = SharedString::default();
            self.picked_group = None;
        } else {
            for (at, heading) in self.headings.drain() {
                previous.insert(group_key(&self.groups[at]), heading);
            }
            self.picked_group = self.picked_group.and_then(|at| {
                let key = group_key(&self.groups[at]);
                groups.iter().position(|group| group.items.len() > 1 && group_key(group) == key)
            });
        }
        for (at, group) in groups.iter().enumerate().filter(|(_, group)| group.items.len() > 1) {
            let mut heading = previous.remove(&group_key(group)).unwrap_or_else(|| Heading {
                focus: cx.focus_handle().tab_index(0),
                folded: at >= OPEN_GROUPS,
            });
            if group.items.iter().any(|item| item.id == self.picked) {
                heading.folded = false;
            }
            self.headings.insert(at, heading);
        }
        self.groups = groups;
        self.layout();
        self.last_focus = None;
        let current = self.current();
        if current.is_none() {
            self.picked = SharedString::default();
        }
        self.scroll.scroll_to_item(current.unwrap_or(0));
        cx.notify();
    }

    fn layout(&mut self) {
        self.entries.clear();
        if self.is_idle {
            self.entries.push(Entry::Common);
        } else {
            let total = self.groups.iter().map(|group| group.items.len()).sum();
            if total > MANY {
                self.entries.push(Entry::Total(total));
            }
        }
        for (at, group) in self.groups.iter().enumerate() {
            if let Some(heading) = self.headings.get(&at) {
                self.entries.push(Entry::Group(at));
                if heading.folded {
                    continue;
                }
            }
            self.entries.extend((0..group.items.len()).map(|item| Entry::Row { group: at, item }));
        }
    }

    fn current(&self) -> Option<usize> {
        self.entries.iter().position(|&entry| match entry {
            Entry::Group(at) => self.picked_group == Some(at),
            Entry::Row { group, item } => self.picked_group.is_none() && self.groups[group].items[item].id == self.picked,
            Entry::Common | Entry::Total(_) => false,
        })
    }

    fn follow_focus(&mut self, window: &Window, cx: &Context<Self>) {
        let focus = window.focused(cx).map(|handle| handle.downgrade());
        if focus == self.last_focus {
            return;
        }
        self.last_focus = focus;
        if !window.last_input_was_keyboard() || !self.focus.contains_focused(window, cx) {
            return;
        }
        let position = if self.focus.is_focused(window) {
            self.current()
        } else {
            self.entries.iter().position(|entry| {
                matches!(entry, Entry::Group(at) if self.headings[at].focus.contains_focused(window, cx))
            })
        };
        if let Some(at) = position {
            self.scroll.scroll_to_item(at);
        }
    }

    fn fold(&mut self, at: usize, folded: bool, cx: &mut Context<Self>) {
        let Some(heading) = self.headings.get_mut(&at) else { return };
        if folded == heading.folded {
            return;
        }
        heading.folded = folded;
        if folded && self.groups[at].items.iter().any(|item| item.id == self.picked) {
            self.picked = SharedString::default();
            self.picked_group = Some(at);
        }
        self.layout();
        if let Some(pos) = self.entries.iter().position(|entry| *entry == Entry::Group(at)) {
            self.scroll.scroll_to_item(pos);
        }
        cx.notify();
    }

    fn pick(&mut self, id: SharedString, group: Option<usize>, cx: &mut Context<Self>) {
        self.picked_group = group;
        self.picked = id.clone();
        cx.emit(NavPicked(id));
        cx.notify();
    }

    fn open_group(&mut self, at: usize, cx: &mut Context<Self>) {
        let page = group_key(&self.groups[at]).0;
        self.pick(page.to_owned().into(), Some(at), cx);
    }

    pub(super) fn first(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(at) = self.entries.iter().position(|entry| matches!(entry, Entry::Row { .. })) else { return false };
        self.select(at, false, cx);
        true
    }

    fn navigate(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = plain_key(event) else { return };
        let current = self.current();
        if matches!(key, "left" | "right") {
            let Some(Entry::Group(at)) = current.map(|pos| self.entries[pos]) else { return };
            if (key == "right") == self.headings[&at].folded {
                cx.stop_propagation();
                self.fold(at, key == "left", cx);
            }
            return;
        }
        let Some(first) = self.entries.iter().position(|entry| matches!(entry, Entry::Group(_) | Entry::Row { .. })) else { return };
        let last = self.entries.len() - 1;
        let next = match key {
            "home" => first,
            "end" => last,
            "up" => current.unwrap_or(first).saturating_sub(1).max(first),
            "down" => current.map_or(first, |at| (at + 1).min(last)),
            "enter" | "space" => current.unwrap_or(first),
            _ => return,
        };
        let activating = matches!(key, "enter" | "space");
        if !activating {
            cx.stop_propagation();
        }
        self.select(next, activating, cx);
    }

    fn select(&mut self, at: usize, activating: bool, cx: &mut Context<Self>) {
        self.scroll.scroll_to_item(at);
        match self.entries[at] {
            Entry::Row { group, item } => self.pick(self.groups[group].items[item].id.clone(), None, cx),
            Entry::Group(at) => {
                self.picked_group = Some(at);
                self.picked = SharedString::default();
                if activating {
                    cx.stop_propagation();
                    if self.headings[&at].folded {
                        self.fold(at, false, cx);
                    } else {
                        self.open_group(at, cx);
                    }
                } else {
                    cx.notify();
                }
            }
            Entry::Common | Entry::Total(_) => {}
        }
    }

    fn row(&self, group: &NavSection, item: usize, theme: &Theme, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let single = alone(group);
        let item = single.as_ref().unwrap_or(&group.items[item]);
        let picked = self.picked_group.is_none() && self.picked == item.id;
        let colors = theme.colors;
        let edge = if self.focus.is_focused(window) { colors.focus } else { colors.edge_on };
        let id = item.id.clone();
        let (title, detail) = item.label.split_once('\n').unwrap_or((&item.label, ""));
        div()
            .id(id.clone())
            .role(Role::ListBoxOption)
            .aria_label(item.label.clone())
            .when(single.is_none(), |row| row.aria_description(group.title.clone()))
            .aria_selected(picked)
            .when(picked && self.focus.is_focused(window), |row| row.aria_active_descendant())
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
            .on_activate(cx.listener(move |this, _, window, cx| {
                window.focus(&this.focus, cx);
                this.pick(id.clone(), None, cx);
            }))
            .child(div().flex().items_center().gap(theme.space(Size::M))
                .children(item.icon.clone().map(|icon| Icon::new(icon).size(Size::M).paint(Tone::Dim)))
                .child(div().flex_1().min_w_0().child(Text::new("title", lit(title, &self.words)).paint(if picked || item.icon.is_some() { Tone::Plain } else { Tone::Dim }))))
            .when(!detail.is_empty(), |row| row.child(div().when(item.icon.is_some(), |line| line.pl(theme.icon_size(Size::M) + theme.space(Size::M)))
                .child(Text::plain("detail", detail.to_owned()).size(Size::S).paint(Tone::Dim))))
    }

    fn heading(&self, at: usize, theme: &Theme, window: &Window, cx: &Context<Self>) -> impl IntoElement + use<> {
        let group = &self.groups[at];
        let folded = self.headings[&at].folded;
        let picked = self.picked_group == Some(at);
        let focused = self.focus.is_focused(window);
        let colors = theme.colors;
        let (page, offered) = group_key(group);
        let id = (SharedString::from(page.to_owned()), usize::from(offered));
        let fold = Button::icon_only("fold", if folded { "chevron-right" } else { "chevron-down" }, format!("{} · {}", Word::FoldGroup.text(theme.lang), group.title))
            .style(ButtonStyle::Ghost).size(Size::S).expanded(!folded)
            .on_press({
                let this = cx.weak_entity();
                move |_, cx| {
                    let _ = this.update(cx, |this, cx| this.fold(at, !folded, cx));
                }
            });
        let heading_focus = self.headings[&at].focus.clone();
        let held_focus = heading_focus.clone();
        let key_focus = heading_focus.clone();
        div()
            .id(id)
            .track_focus(&heading_focus.tab_stop(lively(cx)))
            .ring(theme)
            .when(picked && !focused, |row| row.border_color(colors.edge_on))
            .when(picked && focused, |row| row.ring_when(true, theme).aria_active_descendant())
            .when(picked, |row| row.bg(colors.hover))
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
            .capture_key_down(move |event: &KeyDownEvent, window, cx| {
                if held_focus.is_focused(window) && event.is_held && matches!(plain_key(event), Some("enter" | "space")) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .on_activate(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                window.focus(&this.focus, cx);
                this.open_group(at, cx);
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if !key_focus.is_focused(window) {
                    return;
                }
                let Some(key) = plain_key(event) else { return };
                match key {
                    "left" | "right" => {
                        cx.stop_propagation();
                        this.fold(at, key == "left", cx);
                    }
                    "up" | "down" | "home" | "end" => {
                        window.focus(&this.focus, cx);
                        this.picked_group = Some(at);
                        this.navigate(event, window, cx);
                    }
                    _ => {}
                }
            }))
            .children(group.icon.clone().map(|icon| Icon::new(icon).size(Size::M).paint(Tone::Dim)))
            .child(div().flex_1().min_w_0().child(Text::plain("page", group.title.clone())))
            .children(folded.then(|| Text::plain("count", group.items.len().to_string()).size(Size::S).paint(Tone::Dim)))
            .child(fold)
    }
}

impl Render for Results {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_focus(window, cx);
        let theme = Theme::of(cx);
        let mut list = div()
            .id("search-results")
            .role(Role::ListBox)
            .aria_label(Word::SearchResults.shared(theme.lang))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.focus.is_focused(window) {
                    this.navigate(event, window, cx);
                }
            }))
            .size_full()
            .flex().flex_col()
            .px(unit(8.0)).pb(unit(8.0))
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        let caption = |text: SharedString| div().flex_none().px(theme.space(Size::M)).py(theme.space(Size::S))
            .child(Text::plain("caption", text).size(Size::S).paint(Tone::Dim));
        for &entry in &self.entries {
            list = match entry {
                Entry::Common => list.child(caption(Word::SearchCommon.shared(theme.lang))),
                Entry::Total(total) => list.child(caption(Word::SearchTotal.text(theme.lang).replace("{}", &total.to_string()).into())),
                Entry::Group(at) => list.child(self.heading(at, &theme, window, cx)),
                Entry::Row { group, item } => list.child(self.row(&self.groups[group], item, &theme, window, cx)),
            };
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
            assert_eq!(results.entries.first(), Some(&Entry::Total(20)));
            assert_eq!(results.entries[1], Entry::Group(0));
            assert_eq!(results.entries[2], Entry::Row { group: 0, item: 0 });
            assert_eq!(results.entries[1 + 8 * 3..], [Entry::Group(8), Entry::Group(9)]);

            let mut singles: Vec<_> = (0..11).map(|i| {
                NavSection::new([NavItem::new(format!("p{i}"), "Page"), NavItem::new(format!("p{i}|a"), "Field")])
            }).collect();
            results.replace(singles.clone(), true, cx);
            assert!(results.first(cx));
            assert_eq!(results.picked, "p0|a");
            assert_eq!(results.current(), Some(1));
            singles.pop();
            results.replace(singles, false, cx);
            assert_eq!(results.picked, "p0|a");
            assert_eq!(results.current(), Some(0));
        });
    }

    #[gpui::test]
    fn focused_result_includes_its_source_and_fits_inside_the_list(cx: &mut TestAppContext) {
        use app_kit::{Lang, Spec, install};
        use gpui::{px, size};

        cx.update(|cx| install(Theme::new(&Spec { lang: Lang::En, font_scale: 1.25, ..Spec::default() }), cx));
        let (results, cx) = cx.add_window_view(|_, cx| Results::new(cx));
        cx.simulate_resize(size(px(250.0), px(280.0)));
        cx.simulate_accessibility_activation();
        for (idle, count) in [(false, 10), (false, 11), (false, 61), (true, 5), (false, 1)] {
            let groups = (1..=count).map(|n| {
                NavSection::new([NavItem::new(format!("p{n}|language"), "Language")]).titled(format!("Plugins · #{n}"))
            }).collect();
            results.update_in(cx, |results, window, cx| {
                results.is_idle = idle;
                results.replace(groups, true, cx);
                window.focus(&results.focus, cx);
                assert!(results.first(cx));
            });
            cx.run_until_parked();
            for (key, expected) in [("end", count), ("up", (count - 1).max(1)), ("down", count), ("home", 1)] {
                cx.simulate_keystrokes(key);
                cx.run_until_parked();
                cx.update(|window, _| {
                    let tree = window.last_a11y_tree_update().unwrap();
                    let (_, list) = tree.nodes.iter().find(|(_, node)| node.role() == Role::ListBox).unwrap();
                    assert_eq!(list.label(), Some("Settings search results"));
                    let (_, row) = tree.nodes.iter().find(|(id, _)| *id == tree.focus).unwrap();
                    assert_eq!(row.role(), Role::ListBoxOption);
                    assert_eq!(row.is_selected(), Some(true));
                    assert_eq!(row.label().unwrap(), format!("Language\nPlugins · #{expected}"));
                    let (list, row) = (list.bounds().unwrap(), row.bounds().unwrap());
                    assert!(row.y0 >= list.y0 && row.y1 <= list.y1 && row.y0 < row.y1);
                });
            }
        }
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
            assert!(results.headings[&9].folded);
            results.navigate(&event("right", gpui::Modifiers::default()), window, cx);
            assert!(!results.headings[&9].folded);
            results.navigate(&event("down", gpui::Modifiers::default()), window, cx);
            assert_eq!(results.picked, "p9|a");
            results.fold(9, true, cx);
            assert!(results.picked.is_empty());
            assert_eq!(results.picked_group, Some(9));
            let mut refreshed = results.groups.clone();
            refreshed.remove(0);
            results.replace(refreshed, false, cx);
            results.navigate(&event("enter", gpui::Modifiers::default()), window, cx);
            assert!(results.picked.is_empty());
            assert!(!results.headings[&8].folded);
            results.navigate(&event("down", gpui::Modifiers::default()), window, cx);
            assert_eq!(results.picked, "p9|a");
            results.replace(Vec::new(), true, cx);
            assert!(results.picked.is_empty());
            assert!(!results.first(cx));
        });
    }
}
