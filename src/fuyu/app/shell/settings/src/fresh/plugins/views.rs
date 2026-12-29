use std::{collections::{HashMap, HashSet}, rc::Rc};

use app_kit::{
    Lang, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    entry::Entry,
    popover::Popover,
    stack::Stack,
    tab_pill::TabPill,
    tabs::{Tab, Tabs},
    unit,
};
use gpui::{AnyElement, App, IntoElement, ParentElement, SharedString, Styled, WeakEntity, div, prelude::FluentBuilder, px};
use serde::{Deserialize, Serialize};

use super::super::{FreshSettings, toolbar::{chips, group}};
use crate::Word;

pub(in crate::fresh) const PLUGIN_VIEW: &str = "settings-plugin-view";
pub(in crate::fresh) const PLUGIN_GROUP: &str = "settings-plugin-group";
pub(in crate::fresh) const MARKET_VIEW: &str = "settings-market-view";
pub(in crate::fresh) const MARKET_GROUP: &str = "settings-market-group";
pub(in crate::fresh) const SIDE_WIDE: f32 = 280.0;
pub(in crate::fresh) const SPLIT_LEAST: f32 = 620.0;
const BETWEEN: f32 = 2.0;
const APART: f32 = 10.0;
const AROUND: f32 = 4.0;
const ARRANGE_WIDE: f32 = 340.0;

type Said = (&'static str, &'static str);

pub(in crate::fresh) fn say(lang: Lang, (zh, en): Said) -> SharedString {
    if lang == Lang::Zh { zh.into() } else { en.into() }
}

pub(in crate::fresh) const PICK_ONE: Said = ("在左边选一个插件", "Pick a plugin on the left");
pub(in crate::fresh) const ON: Said = ("已开启", "On");
pub(in crate::fresh) const OFF: Said = ("没开启", "Off");
const EVERY: Said = ("全部", "All");
const VIEW: Said = ("视图", "View");
const ARRANGE: Said = ("分组和排序", "Group and sort");
const GROUP: Said = ("分组", "Group by");
const CATEGORY: Said = ("分类", "Category");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::fresh) enum View {
    List,
    Compact,
    #[default]
    Cards,
    Split,
}

impl View {
    const ALL: [(Self, &str, Said, &str); 4] = [
        (Self::List, "list", ("列表", "List"), "layout-list"),
        (Self::Compact, "compact", ("紧凑", "Compact"), "columns-3"),
        (Self::Cards, "cards", ("卡片", "Cards"), "layout-grid"),
        (Self::Split, "split", ("分栏", "Split"), "panel-left"),
    ];

    pub(in crate::fresh) fn columns(self, width: f32) -> usize {
        let least = match self {
            Self::List | Self::Split => return 1,
            Self::Compact => 230.0,
            Self::Cards => 200.0,
        };
        (((width + APART) / (least + APART)).floor() as usize).clamp(1, 5)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::fresh) enum Group {
    None,
    #[default]
    State,
    Category,
}

impl Group {
    const ALL: [(Self, &str, Said); 3] = [(Self::None, "none", ("不分组", "None")), (Self::State, "state", ("按状态", "State")), (Self::Category, "category", ("按分类", "Category"))];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub(in crate::fresh) enum Category {
    Ai,
    Work,
    Tools,
    System,
    Media,
    Talk,
    Develop,
    News,
    Other,
}

impl Category {
    const ALL: [(Self, &str, Said); 9] = [
        (Self::Ai, "ai", ("AI", "AI")),
        (Self::Work, "work", ("效率", "Productivity")),
        (Self::Tools, "tools", ("工具", "Tools")),
        (Self::System, "system", ("系统", "System")),
        (Self::Media, "media", ("影音", "Media")),
        (Self::Talk, "talk", ("通讯", "Communication")),
        (Self::Develop, "develop", ("开发", "Development")),
        (Self::News, "news", ("资讯", "Information")),
        (Self::Other, "other", ("其他", "Other")),
    ];

    pub(in crate::fresh) fn of(categories: &[String]) -> Self {
        match categories.first().map(String::as_str) {
            Some("ai") => Self::Ai,
            Some("productivity") => Self::Work,
            Some("utilities" | "tools") => Self::Tools,
            Some("system") => Self::System,
            Some("media") => Self::Media,
            Some("communication") => Self::Talk,
            Some("developer" | "development") => Self::Develop,
            Some("information") => Self::News,
            _ => Self::Other,
        }
    }

    fn entry(self) -> (Self, &'static str, Said) {
        Self::ALL.into_iter().find(|one| one.0 == self).unwrap_or(Self::ALL[8])
    }

    pub(in crate::fresh) fn key(self) -> &'static str {
        self.entry().1
    }

    pub(in crate::fresh) fn name(self, lang: Lang) -> SharedString {
        say(lang, self.entry().2)
    }
}

pub(in crate::fresh) struct Section<T> {
    pub(in crate::fresh) key: &'static str,
    pub(in crate::fresh) title: Option<SharedString>,
    pub(in crate::fresh) items: Vec<T>,
}

impl<T> Section<T> {
    pub(in crate::fresh) fn whole(items: Vec<T>) -> Vec<Self> {
        vec![Self { key: "", title: None, items }]
    }

    pub(in crate::fresh) fn by_category(items: Vec<T>, lang: Lang, of: impl Fn(&T) -> Category) -> Vec<Self> {
        let mut parts: Vec<(Category, Vec<T>)> = Vec::new();
        for item in items {
            let category = of(&item);
            match parts.iter_mut().find(|part| part.0 == category) {
                Some(part) => part.1.push(item),
                None => parts.push((category, vec![item])),
            }
        }
        parts.sort_by_key(|part| (part.0 == Category::Other, std::cmp::Reverse(part.1.len()), part.0));
        parts.into_iter().map(|(category, items)| Self { key: category.key(), title: Some(category.name(lang)), items }).collect()
    }
}

pub(in crate::fresh) struct Board {
    pub(in crate::fresh) lines: Vec<AnyElement>,
    pub(in crate::fresh) places: HashMap<String, usize>,
}

type FoldSection = Rc<dyn Fn(&'static str, &mut App)>;

pub(in crate::fresh) fn board<T>(
    (view, columns): (View, usize),
    sections: Vec<Section<T>>,
    closed: &HashSet<&'static str>,
    theme: &Theme,
    id: impl Fn(&T) -> String,
    mut draw: impl FnMut(&T) -> AnyElement,
    fold: FoldSection,
) -> Board {
    let mut lines = Vec::new();
    let mut places = HashMap::new();
    let colors = theme.colors;
    for section in sections.into_iter().filter(|section| !section.items.is_empty()) {
        let open = !closed.contains(section.key);
        if let Some(title) = section.title {
            let (fold, key) = (fold.clone(), section.key);
            let button = Button::new(SharedString::from(format!("fold-{key}")), format!("{title} · {}", section.items.len()))
                .icon(if open { "chevron-down" } else { "chevron-right" })
                .style(ButtonStyle::Ghost)
                .size(Size::S)
                .expanded(open)
                .on_press(move |_, cx| fold(key, cx));
            lines.push(div().flex_none().w_full().flex().pb(unit(AROUND)).child(button).into_any_element());
        }
        if !open {
            continue;
        }
        let rows = section.items.chunks(columns).count();
        for (at, row) in section.items.chunks(columns).enumerate() {
            let (first, last) = (at == 0, at + 1 == rows);
            let mut line = div().flex_none().w_full().flex().gap(unit(if view == View::Cards { APART } else { BETWEEN }));
            for item in row {
                places.insert(id(item), lines.len());
                let cell = div().flex_1().min_w_0().child(draw(item));
                line = line.child(match view {
                    View::Cards => cell.rounded(unit(Entry::ROUND)).bg(colors.card).border(px(1.0)).border_color(colors.line),
                    _ => cell,
                });
            }
            for _ in row.len()..columns {
                line = line.child(div().flex_1().min_w_0());
            }
            let line = match view {
                View::Cards => line.pb(unit(APART)),
                View::Split => line.pb(unit(BETWEEN)),
                View::List | View::Compact => line
                    .bg(colors.card)
                    .px(unit(AROUND))
                    .pb(unit(if last { AROUND } else { BETWEEN }))
                    .when(first, |made| made.pt(unit(AROUND)).rounded_t(unit(Entry::ROUND + AROUND)))
                    .when(last, |made| made.rounded_b(unit(Entry::ROUND + AROUND))),
            };
            lines.push(line.into_any_element());
            if last && matches!(view, View::List | View::Compact) {
                lines.push(div().flex_none().h(unit(APART)).into_any_element());
            }
        }
    }
    Board { lines, places }
}

pub(in crate::fresh) fn view_switch(view: View, lang: Lang, to: &WeakEntity<FreshSettings>, set: impl Fn(&mut FreshSettings, View, &mut gpui::Context<FreshSettings>) + 'static) -> TabPill {
    let to = to.clone();
    let pill = View::ALL.into_iter().fold(TabPill::new("view", say(lang, VIEW)), |pill, (_, id, name, icon)| pill.tab(id, say(lang, name), icon));
    pill.picked(View::ALL.into_iter().find(|one| one.0 == view).map_or("", |one| one.1)).words(false).small().on_pick(move |id, _, cx| {
        let Some(picked) = View::ALL.into_iter().find(|one| id == one.1) else { return };
        let _ = to.update(cx, |this, cx| {
            set(this, picked.0, cx);
            cx.notify();
        });
    })
}

pub(in crate::fresh) fn group_choice(now: Group, lang: Lang, to: &WeakEntity<FreshSettings>, set: impl Fn(&mut FreshSettings, Group, &mut gpui::Context<FreshSettings>) + 'static) -> AnyElement {
    let to = to.clone();
    let value = Group::ALL.into_iter().find(|one| one.0 == now).map_or("", |one| one.1);
    let choice = app_kit::choice::Choice::new("group", say(lang, GROUP), Group::ALL.into_iter().map(|(_, id, name)| app_kit::Opt::new(id, say(lang, name))))
        .picked([value])
        .on_pick(move |picks, _, cx| {
            let Some(picked) = picks.into_iter().next().and_then(|id| Group::ALL.into_iter().find(|one| id == one.1)) else { return };
            let _ = to.update(cx, |this, cx| {
                set(this, picked.0, cx);
                cx.notify();
            });
        });
    group("by-group", say(lang, GROUP), choice).into_any_element()
}

pub(in crate::fresh) fn sort_choice<T: Copy + PartialEq + 'static>(
    now: T,
    every: &'static [(T, &'static str, Word)],
    lang: Lang,
    to: &WeakEntity<FreshSettings>,
    set: impl Fn(&mut FreshSettings, T, &mut gpui::Context<FreshSettings>) + 'static,
) -> AnyElement {
    let sort = chips("sort", Word::SortBy.shared(lang), every, now, lang, to, set);
    group("by-sort", Word::SortBy.shared(lang), sort).into_any_element()
}

pub(in crate::fresh) fn arrange_button(
    active: bool,
    lang: Lang,
    to: &WeakEntity<FreshSettings>,
    parts: impl Fn(&FreshSettings, Lang, &WeakEntity<FreshSettings>) -> Vec<AnyElement> + 'static,
) -> Popover {
    let name = say(lang, ARRANGE);
    let button = Button::icon_only("arrange-button", "layers", name.clone());
    let button = if active { button.tone(Tone::Accent).style(ButtonStyle::Plain) } else { button };
    let to = to.clone();
    Popover::button("arrange", button, move |_, cx| {
        let Some(view) = to.upgrade() else { return div().into_any_element() };
        let parts = parts(view.read(cx), lang, &to);
        Stack::new("arrange").gap(Size::L).children(parts).into_any_element()
    })
    .name(name)
    .width(ARRANGE_WIDE)
}

pub(in crate::fresh) fn second_row(tabs: Option<Tabs>, switch: TabPill) -> AnyElement {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(unit(12.0))
        .child(div().flex_1().min_w_0().children(tabs))
        .child(div().flex_none().child(switch))
        .into_any_element()
}

pub(in crate::fresh) fn category_tabs(
    all: impl Iterator<Item = Category>,
    now: Option<Category>,
    lang: Lang,
    to: &WeakEntity<FreshSettings>,
    set: impl Fn(&mut FreshSettings, Option<Category>) + 'static,
) -> Option<Tabs> {
    let mut counts: HashMap<Category, u32> = HashMap::new();
    let mut total = 0;
    for category in all {
        *counts.entry(category).or_default() += 1;
        total += 1;
    }
    if counts.len() <= 1 && now.is_none() {
        return None;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    if let Some(current) = now
        && !counts.iter().any(|(category, _)| *category == current)
    {
        counts.push((current, 0));
    }
    counts.sort_by_key(|(category, count)| (*category == Category::Other, std::cmp::Reverse(*count), *category));
    let tabs = std::iter::once(Tab::new("all", say(lang, EVERY)).count(total))
        .chain(counts.into_iter().map(|(category, count)| Tab::new(category.key(), category.name(lang)).count(count)));
    let to = to.clone();
    Some(
        Tabs::new("categories", say(lang, CATEGORY), tabs, now.map_or("all", Category::key))
            .pills()
            .on_pick(move |id, _, cx| {
                let picked = Category::ALL.into_iter().find(|one| id == one.1).map(|one| one.0);
                let _ = to.update(cx, |this, cx| {
                    set(this, picked);
                    cx.notify();
                });
            }),
    )
}
