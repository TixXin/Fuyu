use std::collections::BTreeMap;

use app_kernel::Status;
use app_kit::{
    Lang,
    switch_table::{Switch, SwitchRow},
};
use gpui::SharedString;

use crate::{Card, Offer, Word, desktop, fresh::known::Known, island, spec::said, tray, window::hits::Query};

pub(super) const BAR: &str = "bar";
pub(super) const PAGES: &str = "pages";
pub(super) const WIDGETS: &str = "widgets";
pub(super) const TRAY: &str = "tray";

pub(super) struct Made {
    pub(super) rows: Vec<SwitchRow>,
    pub(super) all: usize,
    pub(super) rest: usize,
}

#[derive(Default)]
struct Owned {
    from: SharedString,
    words: [String; 2],
    cells: [Vec<Switch>; 4],
}

pub(in crate::fresh) fn owner(key: &str, cards: &[Card]) -> String {
    let fits = |card: &&Card| key == card.plugin || key.strip_prefix(card.plugin.as_str()).is_some_and(|rest| rest.starts_with(['#', '/']));
    cards.iter().filter(fits).max_by_key(|card| card.plugin.len()).map_or_else(
        || key.rsplit_once('#').map_or(key, |(plugin, _)| plugin).to_owned(),
        |card| card.plugin.clone(),
    )
}

fn lists(known: &Known) -> [Vec<&Offer>; 4] {
    let facts = &known.facts;
    let is_idle = |offer: &Offer| facts.card(&owner(&offer.key, &facts.cards)).is_some_and(|card| matches!(card.status, Status::NotNeeded));
    let on_desk = facts.widgets.iter().filter(|offer| desktop::is_on(&known.desktop, &offer.key) || !is_idle(offer));
    [facts.bar.iter().collect(), facts.pages.iter().collect(), on_desk.collect(), known.tray_cards.iter().collect()]
}

fn switch(known: &Known, way: usize, offer: &Offer, lang: Lang) -> Switch {
    let now = &known.island;
    let on = match way {
        0 => island::is_on_island(now, &offer.key),
        1 => island::is_page_on(now, &offer.key),
        2 => desktop::is_on(&known.desktop, &offer.key),
        _ => known.tray.cards.contains(&offer.key),
    };
    let blocked = match way {
        1 if on && known.facts.pages.iter().filter(|page| island::is_page_on(now, &page.key)).count() <= 1 => Some(Word::PlacesKeepOne),
        2 if !on && known.desktop.cards.is_full() => Some(Word::PlacesDeskFull),
        3 if !on && tray::is_full(&known.tray, &known.tray_cards) => Some(Word::PlacesTrayFull),
        _ => None,
    };
    let title = Some(said(&offer.title, lang)).filter(|title| !title.is_empty()).unwrap_or_else(|| offer.name(lang));
    let made = Switch::new(offer.key.clone(), title, on);
    match blocked {
        Some(word) => made.blocked(word.shared(lang)),
        None => made,
    }
}

pub(in crate::fresh) fn of(known: &Known, plugin: &str, lang: Lang) -> [Vec<Switch>; 4] {
    let facts = &known.facts;
    let mut made: [Vec<Switch>; 4] = Default::default();
    for (way, offers) in lists(known).into_iter().enumerate() {
        made[way].extend(offers.into_iter().filter(|offer| owner(&offer.key, &facts.cards) == plugin).map(|offer| switch(known, way, offer, lang)));
    }
    made
}

fn matches(row: &SwitchRow, [zh, en]: &[String; 2], query: &mut Query) -> bool {
    let others: Vec<_> = [row.title.as_ref(), row.id.as_ref()].into_iter().chain(row.cells.iter().flatten().map(|one| one.title.as_ref())).collect();
    query.rank(zh, en, &others).is_some()
}

pub(super) fn made(known: &Known, mut query: Option<Query>, lang: Lang, order: impl Fn(&str) -> String) -> Made {
    let facts = &known.facts;
    let mut owners: BTreeMap<String, Owned> = BTreeMap::new();
    for (way, offers) in lists(known).into_iter().enumerate() {
        for offer in offers {
            let owned = owners.entry(owner(&offer.key, &facts.cards)).or_default();
            if owned.from.is_empty() {
                owned.from = said(&offer.from, lang);
                owned.words = [offer.from.zh.clone(), offer.from.en.clone()];
            }
            owned.cells[way].push(switch(known, way, offer, lang));
        }
    }
    let rest = facts.cards.iter().filter(|card| !owners.contains_key(&card.plugin)).count();
    let mut names = BTreeMap::new();
    let mut rows: Vec<_> = owners.into_iter().map(|(plugin, owned)| {
        let card = facts.card(&plugin);
        names.insert(SharedString::from(plugin.clone()), card.map_or(owned.words, |card| [card.title.zh.clone(), card.title.en.clone()]));
        let title = card.map(|card| said(&card.title, lang)).filter(|title| !title.is_empty())
            .or_else(|| Some(owned.from.clone()).filter(|from| !from.is_empty()))
            .unwrap_or_else(|| plugin.clone().into());
        let icon = card.and_then(|card| card.icon.clone()).unwrap_or_else(|| "app-window".into());
        let row = SwitchRow::new(plugin, title).icon(icon).opens(card.is_some());
        owned.cells.into_iter().fold(row, SwitchRow::cell)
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
    use app_kit::form::Value;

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
        known.facts.cards = vec![card("demo/timer"), card("demo/timer-pro")];
        known.facts.bar = vec![offer("demo/timer#left"), offer("demo/timer-pro#main")];
        known.facts.pages = vec![offer("demo/timer#main")];
        let [bar, pages, widgets, tray] = of(&known, "demo/timer", Lang::En);
        assert_eq!(bar.iter().map(|switch| switch.id.as_ref()).collect::<Vec<_>>(), ["demo/timer#left"]);
        assert_eq!((pages.len(), widgets.len(), tray.len()), (1, 0, 0));
        assert!(!pages[0].blocked.is_empty());
    }

    #[test]
    fn a_plugin_without_its_partner_app_keeps_only_the_widgets_already_out() {
        let mut known = Known::default();
        known.facts.cards = vec![crate::tests::source::card("demo/timer", Status::NotNeeded)];
        known.facts.widgets = vec![crate::tests::source::offer("demo/timer#small")];
        let shown = |known: &Known| made(known, None, Lang::En, str::to_owned).rows.len();
        assert_eq!(shown(&known), 0);
        assert!(desktop::store(&mut known.desktop, &desktop::card_key("demo/timer#small"), &Value::Flag(true)));
        assert_eq!(shown(&known), 1);
    }
}
