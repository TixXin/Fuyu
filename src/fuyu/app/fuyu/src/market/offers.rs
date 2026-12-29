use std::sync::Arc;

use app_market::market::{Item, Offer, OfferError, OfferedShelf, Stuck};
use app_shell_settings::{Good, Hitch, PutError, ShopListing, ShopReader};
use tokio::runtime::Handle;

use super::{good, hitch, moved, stock};

fn row<T>((item, offer): (Item, Option<T>)) -> (Good, Option<T>) {
    (good(item), offer)
}

pub(super) fn listing_of(shelf: OfferedShelf) -> ShopListing<Offer> {
    ShopListing {
        stock: stock(shelf.state),
        rows: shelf.items.into_iter().map(row).collect(),
        by_itself: shelf.by_itself,
        is_checking: shelf.is_checking,
        checked: shelf.checked.and_then(|at| at.try_into().ok()),
        hitch: shelf.trouble.as_ref().and_then(hitch),
    }
}

fn put_error(error: OfferError) -> PutError {
    match error {
        OfferError::Stale | OfferError::Failed(Stuck::NothingNewer | Stuck::Expired) => PutError::Stale,
        OfferError::NeedsConfirmation(was) | OfferError::Failed(Stuck::Moved(was)) => {
            PutError::NeedsConfirmation(moved(was))
        }
        OfferError::Failed(Stuck::Busy) => PutError::Busy,
        OfferError::Failed(Stuck::Disk(why)) => PutError::WriteFailed(why),
        OfferError::Failed(why) => PutError::Failed(hitch(&why).unwrap_or_else(|| Hitch::Other(why.to_string()))),
    }
}

pub(super) fn reader<T, Work>(
    runtime: Handle,
    read: impl Fn() -> ShopListing<T> + Send + Sync + 'static,
    same_candidate: fn(&T, &T) -> bool,
    confirm_move: fn(&T) -> T,
    put: impl Fn(Arc<T>) -> Work + Send + Sync + 'static,
) -> ShopReader
where
    T: Send + Sync + 'static,
    Work: Future<Output = Result<String, OfferError>> + Send + 'static,
{
    ShopReader::new(read, same_candidate, confirm_move, move |offer| {
        let task = runtime.spawn(put(offer));
        Box::pin(async move {
            match task.await {
                Ok(Ok(version)) => {
                    log::info!("installed plugin version {version} from the market");
                    Ok(version)
                }
                Ok(Err(why)) => {
                    log::warn!("plugin was not installed from the market: {why:?}");
                    Err(put_error(why))
                }
                Err(error) => {
                    log::warn!("market installation task stopped: {error}");
                    Err(PutError::Unavailable)
                }
            }
        })
    })
}

#[cfg(test)]
mod tests;
