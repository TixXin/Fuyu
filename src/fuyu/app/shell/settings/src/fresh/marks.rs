use app_kit::{Lang, Tone, side_nav::NavMark};

use super::{known::Known, pages, plugins::needs_care};
use crate::{Stage, Word};

pub(super) type Marks = Vec<(&'static str, NavMark)>;

pub(super) fn of(marks: &Marks, page: &str) -> Option<NavMark> {
    marks.iter().find(|(id, _)| *id == page).map(|(_, mark)| mark.clone())
}

pub(super) fn read(known: &Known, lang: Lang) -> Marks {
    let facts = &known.facts;
    let counted = |count: usize, tone, word: Word| {
        let count = u32::try_from(count).ok().filter(|count| *count > 0)?;
        Some(NavMark { count, tone, says: word.text(lang).replace("{}", &count.to_string()).into() })
    };
    let troubled = facts.cards.iter().filter(|card| needs_care(card)).count();
    let updates = facts.shop.iter().flat_map(|shop| &shop.goods).filter(|good| good.can_update).count();
    let plugins = [
        counted(troubled, Tone::Danger, Word::MarkTrouble).map(|mark| (pages::PLUGIN_LIST, mark)),
        counted(updates, Tone::Accent, Word::MarketUpdates).map(|mark| (crate::pages::MARKET, mark)),
    ];
    let update = facts.updates.as_ref().and_then(|news| match &news.stage {
        Stage::Ready(version) | Stage::Portable(version) => {
            Some((pages::ABOUT_ID, NavMark { count: 1, tone: Tone::Accent, says: Word::MarkUpdate.text(lang).replace("{}", version).into() }))
        }
        _ => None,
    });
    plugins.into_iter().flatten().chain(update).collect()
}

#[cfg(test)]
mod tests {
    use app_kernel::Status;

    use super::*;
    use crate::tests::source::card;

    #[test]
    fn a_page_is_marked_only_while_something_there_needs_a_look() {
        let mut known = Known::default();
        let facts = std::sync::Arc::make_mut(&mut known.facts);
        facts.cards = vec![card("one", Status::Running), card("two", Status::Running)];
        for card in &mut facts.cards {
            card.official = true;
        }
        assert!(read(&known, Lang::En).is_empty());
        std::sync::Arc::make_mut(&mut known.facts).cards[1].status = Status::Broken { why: "x".into() };
        let marks = read(&known, Lang::En);
        let mark = of(&marks, pages::PLUGIN_LIST).unwrap();
        assert_eq!((mark.count, mark.says.as_ref()), (1, "Needs attention: 1"));
        assert_eq!(of(&marks, crate::pages::MARKET), None);
    }
}
