use std::{fmt::Debug, sync::Arc};

use app_market::market::{self as sold, Market, OfferError, Stuck};
use app_shell_settings::{Because, Better, Company, Hitch, Mate, PutError};
use fuyu_api::Words;

use super::hitch;

#[derive(Debug)]
pub(super) enum Halt<E> {
    Itself(E),
    Before(Words, Stuck),
}

/// Installs a plugin with everything that has to come along: first what it cannot do without, then
/// itself, then its parts. The answer does not wait for the parts.
pub(super) async fn together<T, E: Debug>(
    market: &Arc<Market>, id: &str, main: impl Future<Output = Result<T, E>>, is_in: impl FnOnce(&T) -> bool,
) -> Result<T, Halt<E>> {
    let company = market.company(id);
    market.begin(id, &company);
    if let Err((title, why)) = market.put_before(id, &company).await {
        market.end(id);
        return Err(Halt::Before(title, why));
    }
    let put = main.await.map_err(Halt::Itself);
    if !put.as_ref().is_ok_and(is_in) {
        market.end(id);
        return put;
    }
    market.arrived(id);
    rest(market, id.to_owned(), company);
    put
}

pub(super) fn rest(market: &Arc<Market>, id: String, company: sold::Company) {
    let market = Arc::clone(market);
    drop(tokio::spawn(async move {
        market.put_after(&id, &company).await;
        market.end(&id);
    }));
}

impl Halt<OfferError> {
    pub(super) fn told(self, itself: fn(OfferError) -> PutError) -> PutError {
        match self {
            Self::Itself(why) => itself(why),
            Self::Before(title, why) => {
                let why = hitch(&why).unwrap_or_else(|| Hitch::Other(why.to_string()));
                PutError::Failed(Hitch::Before(title, Box::new(why)))
            }
        }
    }
}

fn mate(one: sold::Mate) -> Mate {
    Mate {
        id: one.id,
        title: one.title,
        size: one.size,
        publisher: one.publisher,
        official: one.official,
        because: match one.because {
            sold::Because::Head => Because::Head,
            sold::Because::Part => Because::Part,
            sold::Because::Needed => Because::Needed,
        },
    }
}

pub(super) fn company(with: sold::Company) -> Company {
    Company {
        before: with.before.into_iter().map(mate).collect(),
        after: with.after.into_iter().map(mate).collect(),
        lacking: with.lacking,
        better: with.better.into_iter().map(|one| Better { why: one.why, from: one.from, here: one.here }).collect(),
    }
}
