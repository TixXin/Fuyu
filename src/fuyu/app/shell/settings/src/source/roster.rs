use std::{
    collections::HashMap,
    fmt,
    sync::{Arc, OnceLock},
};

use app_kit::Lang;
use gpui::SharedString;

use super::{Card, Facts, Offer};
use crate::spec::said;

const LANGS: [Lang; 2] = [Lang::Zh, Lang::En];

struct Listed {
    cards: usize,
    pages: usize,
    ids: HashMap<String, usize>,
    twins: [HashMap<SharedString, Vec<usize>>; 2],
    owned: HashMap<String, usize>,
}

#[derive(Default)]
pub struct Roster(OnceLock<Arc<Listed>>);

impl Clone for Roster {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for Roster {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl fmt::Debug for Roster {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Roster")
    }
}

impl Listed {
    fn read(cards: &[Card], pages: &[Offer]) -> Self {
        let mut ids = HashMap::with_capacity(cards.len());
        for (at, card) in cards.iter().enumerate() {
            ids.entry(card.plugin.clone()).or_insert(at);
        }
        let twins = LANGS.map(|lang| {
            let mut named: HashMap<SharedString, Vec<usize>> = HashMap::with_capacity(cards.len());
            for (at, card) in cards.iter().enumerate() {
                named.entry(said(&card.title, lang)).or_default().push(at);
            }
            named.retain(|_, same| same.len() > 1);
            named
        });
        let mut owned = HashMap::new();
        for page in pages {
            *owned.entry(page.plugin().to_owned()).or_default() += 1;
        }
        Self { cards: cards.len(), pages: pages.len(), ids, twins, owned }
    }

    fn twins(&self, title: &SharedString, lang: Lang) -> &[usize] {
        let at = LANGS.iter().position(|one| *one == lang).unwrap_or_default();
        self.twins[at].get(title).map_or(&[], Vec::as_slice)
    }
}

impl Facts {
    fn listed(&self) -> Arc<Listed> {
        let read = || Arc::new(Listed::read(&self.cards, &self.pages));
        let kept = self.roster.0.get_or_init(read);
        if kept.cards == self.cards.len() && kept.pages == self.pages.len() { Arc::clone(kept) } else { read() }
    }

    pub(crate) fn list_up(&self) {
        self.listed();
    }

    pub fn told_apart(&self, card: &Card, lang: Lang) -> Option<SharedString> {
        let listed = self.listed();
        let title = said(&card.title, lang);
        let mut twins = listed.twins(&title, lang).iter().filter_map(|at| self.cards.get(*at)).filter(|other| other.plugin != card.plugin).peekable();
        twins.peek()?;
        let author = card.author(lang);
        let (mut is_shared, mut before) = (false, 0);
        for twin in twins {
            is_shared |= twin.author(lang) == author;
            before += usize::from(twin.plugin < card.plugin);
        }
        Some(if is_shared { format!("#{}", before + 1).into() } else { author })
    }

    pub fn card(&self, id: &str) -> Option<&Card> {
        let at = *self.listed().ids.get(id)?;
        self.cards.get(at).filter(|card| card.plugin == id).or_else(|| self.cards.iter().find(|card| card.plugin == id))
    }

    pub fn owner(&self, key: &str) -> String {
        let listed = self.listed();
        let cuts = key.char_indices().rev().filter(|(_, at)| matches!(at, '#' | '/')).map(|(at, _)| &key[..at]);
        std::iter::once(key)
            .chain(cuts)
            .find(|id| listed.ids.contains_key(*id))
            .unwrap_or_else(|| key.rsplit_once('#').map_or(key, |(plugin, _)| plugin))
            .to_owned()
    }

    pub fn page_name(&self, page: &Offer, lang: Lang) -> SharedString {
        let alone = self.listed().owned.get(page.plugin()) == Some(&1);
        Some(said(&page.from, lang)).filter(|from| alone && !from.is_empty()).unwrap_or_else(|| page.name(lang))
    }
}

#[cfg(test)]
mod tests {
    use app_kernel::Status;
    use fuyu_api::Words;

    use super::*;
    use crate::tests::source::{card, offer};

    fn named(plugin: &str, title: &str) -> Card {
        Card { title: Words::new(title.to_owned(), title.to_owned()), official: false, ..card(plugin, Status::Running) }
    }

    #[test]
    fn a_key_belongs_to_the_longest_plugin_it_starts_with() {
        let cards = ["demo/timer", "demo/timer-pro", "demo"].map(|id| card(id, Status::Running)).to_vec();
        let facts = Facts { cards, ..Facts::default() };
        assert_eq!(facts.owner("demo/timer#left"), "demo/timer");
        assert_eq!(facts.owner("demo/timer-pro#main"), "demo/timer-pro");
        assert_eq!(facts.owner("demo/timer-pro"), "demo/timer-pro");
        assert_eq!(facts.owner("demo/clock/main"), "demo");
        assert_eq!(facts.owner("other/notes#desk"), "other/notes");
        assert_eq!(facts.owner("music"), "music");
    }

    #[test]
    fn only_plugins_with_the_same_title_are_told_apart() {
        let cards = vec![named("b/clock", "Clock"), named("a/clock", "Clock"), named("a/watch", "Watch"), named("c/one", "Notes"), named("c/two", "Notes")];
        let facts = Facts { cards, ..Facts::default() };
        let told = |id: &str| facts.told_apart(facts.card(id).unwrap(), Lang::En).map(|told| told.to_string());
        assert_eq!(told("a/clock").as_deref(), Some("a"));
        assert_eq!(told("b/clock").as_deref(), Some("b"));
        assert_eq!(told("a/watch"), None);
        assert_eq!(told("c/one").as_deref(), Some("#1"));
        assert_eq!(told("c/two").as_deref(), Some("#2"));
    }

    #[test]
    fn a_list_that_grew_or_was_copied_is_looked_up_again() {
        let mut facts = Facts { cards: vec![named("a/clock", "Clock")], pages: vec![offer("a/clock#one")], ..Facts::default() };
        assert!(facts.card("b/clock").is_none());
        assert_eq!(facts.told_apart(&facts.cards[0], Lang::En), None);
        facts.cards.push(named("b/clock", "Clock"));
        assert_eq!(facts.card("b/clock").map(|card| card.plugin.as_str()), Some("b/clock"));
        assert_eq!(facts.told_apart(&facts.cards[0], Lang::En).as_deref(), Some("a"));
        let mut copy = facts.clone();
        copy.cards.swap_remove(0);
        copy.cards.push(named("c/clock", "Clock"));
        assert!(copy.card("a/clock").is_none());
        assert!(copy.card("c/clock").is_some());
    }
}
