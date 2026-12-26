use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use app_kernel::{Kernel, Patience};
use app_market::market::{Agreed, Market, State, Stuck};
use app_shell_ui::board::welcome::Stage;

pub(super) trait Batch {
    async fn install(&self, ids: Vec<String>, stop: Arc<AtomicBool>, installed: impl Fn(String) + Send) -> Result<(), Stage>;
}

pub(super) struct Official {
    pub kernel: Arc<Kernel>,
    pub market: Arc<Market>,
}

fn failure(why: Stuck) -> Stage {
    match why {
        Stuck::Offline(_) | Stuck::Busy => Stage::Offline,
        Stuck::NothingNewer => Stage::Missing,
        _ => Stage::Failed,
    }
}

impl Batch for Official {
    async fn install(&self, ids: Vec<String>, stop: Arc<AtomicBool>, installed: impl Fn(String) + Send) -> Result<(), Stage> {
        let mut shelf = self.market.shelf();
        if shelf.state != State::Ready {
            if let Err(why) = self.market.refresh().await {
                return Err(failure(why));
            }
            shelf = self.market.shelf();
            if shelf.state != State::Ready {
                return Err(Stage::Offline);
            }
        }
        let mut result = Ok(());
        for id in ids {
            if stop.load(Ordering::Acquire) {
                break;
            }
            if self.kernel.plugins().iter().any(|plugin| *plugin.id == *id) {
                installed(id);
                continue;
            }
            if !shelf.items.iter().any(|item| item.id == id && item.official && app_kernel::supports_runtime(item.runtime)) {
                if result.is_ok() {
                    result = Err(Stage::Missing);
                }
                continue;
            }
            match self.market.put(&id, Patience::Background, Agreed::Pressed).await {
                Ok(_) => installed(id),
                Err(why) => {
                    log::warn!("first install: {id}: {why}");
                    match failure(why) {
                        Stage::Offline => return Err(Stage::Offline),
                        Stage::Missing if result.is_err() => {}
                        problem => result = Err(problem),
                    }
                }
            }
        }
        result
    }
}
