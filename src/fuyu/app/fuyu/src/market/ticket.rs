use std::sync::Arc;

use app_market::market::{OfferError, OfferOutcome, OfferTicket, StopStatus, Stuck};
use app_shell_settings::{Hitch, PutError, ShopReader};
use tokio::task::JoinHandle;

use super::{Offer, Stall, company::{Halt, together}, hitch, moved, offers};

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

async fn result(task: JoinHandle<Result<OfferOutcome, Halt<OfferError>>>) -> Result<Option<String>, PutError> {
    match task.await {
        Ok(Ok(OfferOutcome::Installed(version))) => {
            log::info!("installed plugin version {version} from the market");
            Ok(Some(version))
        }
        Ok(Ok(OfferOutcome::Stopped)) => Ok(None),
        Ok(Err(why)) => {
            log::warn!("plugin was not installed from the market: {why:?}");
            Err(why.told(put_error))
        }
        Err(error) => {
            log::warn!("market installation task stopped: {error}");
            Err(PutError::Unavailable)
        }
    }
}

pub(super) fn reader(stall: Arc<Stall>) -> ShopReader {
    let read_market = Arc::clone(&stall.market);
    ShopReader::with_tickets(
        move || offers::listing_of(read_market.shelf_with_offers()),
        Offer::same_candidate,
        Offer::confirm_move,
        |states| {
            let (stop, ticket) = OfferTicket::new();
            (ticket, move || match stop.cancel() {
                StopStatus::Requested => states.requested,
                StopStatus::Stopped => states.stopped,
                StopStatus::Installing => states.installing,
                StopStatus::Finished => states.finished,
                StopStatus::Open | StopStatus::Unknown => states.unknown,
            })
        },
        move |offer, ticket| {
            let market = Arc::clone(&stall.market);
            let task = stall.runtime.spawn(async move {
                let put = async {
                    match ticket {
                        Some(ticket) => market.put_offer_checked(&offer, ticket).await,
                        None => market.put_offer(&offer).await.map(OfferOutcome::Installed),
                    }
                };
                together(&market, offer.id(), put, |done| matches!(done, OfferOutcome::Installed(_))).await
            });
            Box::pin(result(task))
        },
    )
}

#[cfg(test)]
mod tests {
    use app_market::market::Moved as Was;
    use app_shell_settings::Moved;

    use super::*;

    #[tokio::test]
    async fn seller_preserves_the_worker_result_and_reports_a_lost_worker_separately() {
        let version = "2.0.0+actual";
        let task = tokio::spawn(async { Ok(OfferOutcome::Installed("2.0.0+actual".into())) });
        assert_eq!(result(task).await, Ok(Some(version.into())));
        let stopped = tokio::spawn(async { Ok(OfferOutcome::Stopped) });
        assert_eq!(result(stopped).await, Ok(None));
        let lost = tokio::spawn(std::future::pending());
        lost.abort();
        assert_eq!(result(lost).await, Err(PutError::Unavailable));
        for (why, expected) in [
            (OfferError::Stale, PutError::Stale),
            (OfferError::Failed(Stuck::Expired), PutError::Stale),
            (OfferError::Failed(Stuck::Busy), PutError::Busy),
            (OfferError::NeedsConfirmation(Was::Signer), PutError::NeedsConfirmation(Moved::Signer)),
            (OfferError::Failed(Stuck::Moved(Was::Repository)), PutError::NeedsConfirmation(Moved::Repository)),
            (OfferError::Failed(Stuck::Disk("full".into())), PutError::WriteFailed("full".into())),
            (OfferError::Failed(Stuck::Offline("down".into())), PutError::Failed(Hitch::Offline)),
        ] {
            let failed = tokio::spawn(async move { Err(Halt::Itself(why)) });
            assert_eq!(result(failed).await, Err(expected));
        }
    }
}
