use std::collections::BTreeMap;

use app_kit::{
    Lang,
    switch_table::{Switch, SwitchRow},
};
use app_shell_core::pages::layout::{Dock, Sides};
use gpui::SharedString;

use crate::{Card, Offer, Word, desktop, fresh::known::Known, island, spec::said, tray, search::hits::Query, wings};

pub(super) const BAR: &str = "bar";
pub(super) const PAGES: &str = "pages";
pub(super) const WINGS: &str = "wings";
pub(super) const WIDGETS: &str = "widgets";
pub(super) const TRAY: &str = "tray";
pub(in crate::fresh) const OWN: [&str; 4] = [BAR, PAGES, WIDGETS, TRAY];

const SIDES: [(&str, Dock, Word); 2] = [("left", Dock::Left, Word::PlacesLeft), ("right", Dock::Right, Word::PlacesRight)];

pub(super) struct Made {
    pub(super) rows: Vec<SwitchRow>,
    pub(super) all: usize,
    pub(super) rest: usize,
}

#[derive(Default)]
struct Owned {
    from: SharedString,
    words: [String; 2],
    cells: BTreeMap<&'static str, Vec<Switch>>,
}

pub(in crate::fresh) fn owner(key: &str, cards: &[Card]) -> String {
    let fits = |card: &&Card| key == card.plugin || key.strip_prefix(card.plugin.as_str()).is_some_and(|rest| rest.starts_with(['#', '/']));
    cards.iter().filter(fits).max_by_key(|card| card.plugin.len()).map_or_else(
        || key.rsplit_once('#').map_or(key, |(plugin, _)| plugin).to_owned(),
        |card| card.plugin.clone(),
    )
}

pub(super) fn columns(known: &Known) -> Vec<&'static str> {
    let has_wings = wings::is_on(&known.wings) && !known.facts.pages.is_empty();
    [BAR, PAGES, WINGS, WIDGETS, TRAY].into_iter().filter(|way| *way != WINGS || has_wings).collect()
}

pub(super) fn dock_named(side: &str) -> Dock {
    SIDES.iter().find(|(id, ..)| *id == side).map_or(Dock::Top, |(_, dock, _)| *dock)
}

pub(super) fn side_of(key: &str) -> Option<(Dock, &str)> {
    let (side, page) = key.split_once(':')?;
    Some((dock_named(side), page)).filter(|(dock, _)| *dock != Dock::Top)
}

fn sides(known: &Known) -> Sides {
    Sides { left: known.wings.left.on, right: known.wings.right.on }
}

pub(super) fn docked(known: &Known, page: &str) -> Dock {
    known.island.layout.dock(page, sides(known))
}

pub(super) fn is_on_top(known: &Known, page: &str) -> bool {
    island::is_page_on(&known.island, page) && docked(known, page) == Dock::Top
}

fn offers<'a>(known: &'a Known, way: &str) -> Vec<&'a Offer> {
    let facts = &known.facts;
    match way {
        BAR => facts.bar.iter().collect(),
        PAGES | WINGS => facts.pages.iter().collect(),
        WIDGETS => facts.widgets.iter().collect(),
        _ => known.tray_cards.iter().collect(),
    }
}

fn switches(known: &Known, way: &str, offer: &Offer, lang: Lang) -> Vec<Switch> {
    let key = &offer.key;
    let title = Some(said(&offer.title, lang)).filter(|title| !title.is_empty()).unwrap_or_else(|| offer.name(lang));
    if way == WINGS {
        let is_shown = island::is_page_on(&known.island, key);
        let is_there = |dock: Dock| if dock == Dock::Left { known.wings.left.on } else { known.wings.right.on };
        let own = |offer: &Offer| owner(&offer.key, &known.facts.cards);
        let mine = own(offer);
        let is_alone = known.facts.pages.iter().filter(|page| own(page) == mine).count() == 1;
        let top_count = known.facts.pages.iter().filter(|page| is_on_top(known, &page.key)).count();
        let on_top = is_on_top(known, key);
        return SIDES.into_iter().filter(|(_, dock, _)| is_there(*dock)).map(|(id, dock, word)| {
            let side = word.text(lang);
            let title = if is_alone { side.to_owned() } else { format!("{title} · {side}") };
            let on = is_shown && docked(known, key) == dock;
            let blocked = if !on && on_top && top_count <= 1 {
                Some(Word::PlacesKeepOne)
            } else if !on {
                let mut layout = known.island.layout.clone();
                layout.set_dock(key, dock);
                (layout.clone().cleaned().docks != layout.docks).then_some(Word::DockFull)
            } else {
                None
            };
            let made = Switch::new(format!("{id}:{key}"), title, on);
            match blocked {
                Some(word) => made.blocked(word.shared(lang)),
                None => made,
            }
        }).collect();
    }
    let (on, blocked) = match way {
        BAR => (island::is_on_island(&known.island, key), None),
        PAGES => {
            let on = is_on_top(known, key);
            let is_last = on && known.facts.pages.iter().filter(|page| is_on_top(known, &page.key)).count() <= 1;
            (on, is_last.then_some(Word::PlacesKeepOne))
        }
        WIDGETS => {
            let on = desktop::is_on(&known.desktop, key);
            (on, (!on && known.desktop.cards.is_full()).then_some(Word::PlacesDeskFull))
        }
        _ => {
            let on = known.tray.cards.contains(key);
            (on, (!on && tray::is_full(&known.tray, &known.tray_cards)).then_some(Word::PlacesTrayFull))
        }
    };
    let made = Switch::new(key.clone(), title, on);
    vec![match blocked {
        Some(word) => made.blocked(word.shared(lang)),
        None => made,
    }]
}

pub(in crate::fresh) fn of(known: &Known, plugin: &str, lang: Lang) -> [Vec<Switch>; 4] {
    OWN.map(|way| {
        let own = offers(known, way).into_iter().filter(|offer| owner(&offer.key, &known.facts.cards) == plugin);
        own.flat_map(|offer| switches(known, way, offer, lang)).collect()
    })
}

fn matches(row: &SwitchRow, [zh, en]: &[String; 2], query: &mut Query) -> bool {
    let others: Vec<_> = [row.title.as_ref(), row.id.as_ref()].into_iter().chain(row.cells.iter().flatten().map(|one| one.title.as_ref())).collect();
    query.rank(zh, en, &others).is_some()
}

pub(super) fn made(known: &Known, mut query: Option<Query>, lang: Lang, order: impl Fn(&str) -> String) -> Made {
    let facts = &known.facts;
    let mut owners: BTreeMap<String, Owned> = BTreeMap::new();
    let ways = columns(known);
    for &way in &ways {
        for offer in offers(known, way) {
            let owned = owners.entry(owner(&offer.key, &facts.cards)).or_default();
            if owned.from.is_empty() {
                owned.from = said(&offer.from, lang);
                owned.words = [offer.from.zh.clone(), offer.from.en.clone()];
            }
            owned.cells.entry(way).or_default().extend(switches(known, way, offer, lang));
        }
    }
    let rest = facts.cards.iter().filter(|card| !owners.contains_key(&card.plugin)).count();
    let mut names = BTreeMap::new();
    let mut rows: Vec<_> = owners.into_iter().map(|(plugin, mut owned)| {
        let card = facts.card(&plugin);
        names.insert(SharedString::from(plugin.clone()), card.map_or(owned.words, |card| [card.title.zh.clone(), card.title.en.clone()]));
        let title = card.map(|card| said(&card.title, lang)).filter(|title| !title.is_empty())
            .or_else(|| Some(owned.from.clone()).filter(|from| !from.is_empty()))
            .unwrap_or_else(|| plugin.clone().into());
        let icon = card.and_then(|card| card.icon.clone()).unwrap_or_else(|| "app-window".into());
        let row = SwitchRow::new(plugin, title).icon(icon).opens(card.is_some());
        ways.iter().fold(row, |row, way| row.cell(owned.cells.remove(way).unwrap_or_default()))
    }).collect();
    let all = rows.len();
    rows.retain(|row| query.as_mut().is_none_or(|query| matches(row, &names[&row.id], query)));
    rows.sort_by_cached_key(|row| (order(&row.title), row.id.clone()));
    let titles: Vec<_> = rows.iter().map(|row| row.title.clone()).collect();
    for row in &mut rows {
        if titles.iter().filter(|title| **title == row.title).count() > 1 {
            row.note = facts.card(&row.id).and_then(|card| facts.told_apart(card, |_| true, lang)).unwrap_or_else(|| row.id.clone());
        }
    }
    Made { rows, all, rest }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(plugin: &str) -> Card {
        crate::tests::source::card(plugin, app_kernel::Status::Running)
    }

    #[test]
    fn a_key_belongs_to_the_longest_plugin_it_starts_with() {
        let cards = [card("demo/timer"), card("demo/timer-pro"), card("demo")];
        assert_eq!(owner("demo/timer#left", &cards), "demo/timer");
        assert_eq!(owner("demo/timer-pro#main", &cards), "demo/timer-pro");
        assert_eq!(owner("demo/timer-pro", &cards), "demo/timer-pro");
        assert_eq!(owner("demo/clock/main", &cards), "demo");
        assert_eq!(owner("other/notes#desk", &cards), "other/notes");
        assert_eq!(owner("music", &cards), "music");
    }

    #[test]
    fn a_plugin_page_gets_only_its_own_places() {
        let offer = crate::tests::source::offer;
        let mut known = Known::default();
        let facts = std::sync::Arc::make_mut(&mut known.facts);
        facts.cards = vec![card("demo/timer"), card("demo/timer-pro")];
        facts.bar = vec![offer("demo/timer#left"), offer("demo/timer-pro#main")];
        facts.pages = vec![offer("demo/timer#main")];
        let [bar, pages, widgets, tray] = of(&known, "demo/timer", Lang::En);
        assert_eq!(bar.iter().map(|switch| switch.id.as_ref()).collect::<Vec<_>>(), ["demo/timer#left"]);
        assert_eq!((pages.len(), widgets.len(), tray.len()), (1, 0, 0));
        assert!(!pages[0].blocked.is_empty());
    }

    #[test]
    fn a_page_on_a_side_is_not_on_the_island_too() {
        let mut known = Known::default();
        let facts = std::sync::Arc::make_mut(&mut known.facts);
        facts.cards = vec![card("demo/timer")];
        facts.pages = vec![crate::tests::source::offer("demo/timer#a"), crate::tests::source::offer("demo/timer#b")];
        known.island.layout.set_dock("demo/timer#a", Dock::Right);
        let on = |known: &Known, way: &str| -> Vec<String> {
            let rows = made(known, None, Lang::En, str::to_owned).rows;
            let at = columns(known).iter().position(|one| *one == way).unwrap();
            rows[0].cells[at].iter().filter(|switch| switch.on).map(|switch| switch.id.to_string()).collect()
        };
        assert_eq!(columns(&known), OWN);
        assert_eq!(on(&known, PAGES), ["demo/timer#a", "demo/timer#b"]);
        known.wings.right.on = true;
        assert_eq!(on(&known, PAGES), ["demo/timer#b"]);
        assert_eq!(on(&known, WINGS), ["right:demo/timer#a"]);
        assert_eq!(side_of("right:demo/timer#a"), Some((Dock::Right, "demo/timer#a")));
        known.island.layout.set_hidden("demo/timer#a", true);
        assert!(on(&known, WINGS).is_empty());
    }

    #[test]
    fn wing_switches_keep_one_page_on_the_island_and_respect_dock_limit() {
        let mut known = Known::default();
        let facts = std::sync::Arc::make_mut(&mut known.facts);
        facts.cards = vec![card("demo/timer")];
        facts.pages = vec![crate::tests::source::offer("demo/timer#only")];
        known.wings.right.on = true;
        let rows = made(&known, None, Lang::En, str::to_owned).rows;
        let at = columns(&known).iter().position(|one| *one == WINGS).unwrap();
        assert_eq!(rows[0].cells[at][0].blocked, Word::PlacesKeepOne.shared(Lang::En));

        let facts = std::sync::Arc::make_mut(&mut known.facts);
        facts.pages.push(crate::tests::source::offer("demo/timer#second"));
        for idx in 0..64 {
            known.island.layout.set_dock(&format!("demo/other#{idx:02}"), Dock::Left);
        }
        let rows = made(&known, None, Lang::En, str::to_owned).rows;
        let first = rows[0].cells[at].iter().find(|one| one.id == "right:demo/timer#only").unwrap();
        assert_eq!(first.blocked, Word::DockFull.shared(Lang::En));
    }
}
