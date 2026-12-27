use std::sync::{Arc, atomic::AtomicBool};

use app_market::market::{BatchItem, Market, Outcome, Skipped, Stuck};
use app_shell_ui::board::welcome::Stage;

pub(super) trait Batch {
    async fn install(&self, ids: Vec<String>, stop: Arc<AtomicBool>, installed: impl Fn(String) + Send) -> Result<(), Stage>;
}

pub(super) struct Official {
    pub market: Arc<Market>,
}

impl Batch for Official {
    async fn install(&self, ids: Vec<String>, stop: Arc<AtomicBool>, installed: impl Fn(String) + Send) -> Result<(), Stage> {
        let items: Vec<_> = ids.into_iter().map(BatchItem::official).collect();
        let mut result = Ok(());
        self.market.batch(&items, &stop, |item, outcome| {
            match outcome {
                Outcome::Installed(_) | Outcome::Skipped(Skipped::Present | Skipped::Removed) => installed(item.id.clone()),
                Outcome::Skipped(Skipped::Busy | Skipped::Paused) | Outcome::Failed(Stuck::Offline(_)) => {
                    result = Err(Stage::Offline);
                }
                Outcome::Failed(Stuck::NothingNewer) => {
                    if result.is_ok() {
                        result = Err(Stage::Missing);
                    }
                }
                Outcome::Failed(why) => {
                    log::warn!("first install: {}: {why}", item.id);
                    if result != Err(Stage::Offline) {
                        result = Err(Stage::Failed);
                    }
                }
                Outcome::Staged(_) | Outcome::Skipped(Skipped::Stopped | Skipped::Repeated) => {}
            }
        }).await;
        result
    }
}
