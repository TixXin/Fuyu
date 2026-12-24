pub const MAX_CARDS: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardOffer {
    pub plugin: String,
    pub empty: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooManyCards;

fn offered<'a>(offers: &'a [CardOffer], plugin: &str) -> Option<&'a CardOffer> {
    offers.iter().find(|offer| offer.plugin == plugin)
}

pub fn shown_cards<'a>(opened: &[String], offers: &'a [CardOffer]) -> Vec<&'a str> {
    opened
        .iter()
        .filter_map(|plugin| offered(offers, plugin))
        .filter(|offer| !offer.empty)
        .map(|offer| offer.plugin.as_str())
        .take(MAX_CARDS)
        .collect()
}

pub fn turn_card(
    opened: &[String],
    offers: &[CardOffer],
    plugin: &str,
    on: bool,
) -> Result<Vec<String>, TooManyCards> {
    let mut next: Vec<String> = opened
        .iter()
        .filter(|opened| *opened != plugin)
        .cloned()
        .collect();
    if on {
        let taken = next
            .iter()
            .filter(|opened| offered(offers, opened).is_some());
        if taken.count() >= MAX_CARDS {
            return Err(TooManyCards);
        }
        next.push(plugin.to_owned());
    }
    Ok(next)
}
