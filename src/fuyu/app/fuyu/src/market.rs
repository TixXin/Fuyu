pub(crate) mod node;
mod company;
#[cfg_attr(not(test), expect(dead_code))]
mod offers;
mod ticket;

use std::{path::Path, sync::Arc};

use app_kernel::{Kernel, Patience};
use app_market::market::{Agreed, Doing as At, Item, Market, Moved as Was, Offer, Place, Setup, State, Stuck};
use app_shell_settings::{Doing, Going, Good, Hitch, Moved, Picture, PictureTask, Seller, Shop, ShopReader, Stock, PageMemory, good_icon};
use app_system_net::Net;
use futures::channel::mpsc::UnboundedSender;
use tokio::runtime::Handle;

use crate::{app::Event, places};

const TRYING: &str = "FUYU_NEXT_MARKET";

fn now() -> i64 {
    app_system_base::clock::wall_ms()
}

fn place(trying: Option<&Path>) -> Result<Place, String> {
    match trying {
        Some(file) if places::BESIDE_THE_INSTALLED => {
            let read = std::fs::read(file).map_err(|error| error.to_string())?;
            Place::for_trying(&read)
        }
        _ => Ok(Place::default()),
    }
}

pub fn open(kernel: Arc<Kernel>, net: Net, data: &Path, locale: Box<dyn Fn() -> String + Send + Sync>, events: UnboundedSender<Event>) -> Result<Arc<Market>, String> {
    let trying = std::env::var_os(TRYING);
    let market = Market::open(Setup {
        kernel,
        net,
        data,
        place: place(trying.as_deref().map(Path::new))?,
        version: env!("CARGO_PKG_VERSION"),
        now,
        locale,
        tell: Box::new(move || drop(events.unbounded_send(Event::Market))),
    })?;
    if let Some(old) = crate::old::switches() {
        for (id, on) in old.plugins() {
            market.before_first_install(id, on, old.settings(id).collect());
        }
    }
    Ok(market)
}

pub struct Stall {
    pub market: Arc<Market>,
    pub runtime: Handle,
}

const fn stock(state: State) -> Stock {
    match state {
        State::Never => Stock::Never,
        State::Ready => Stock::Ready,
        State::TooOld => Stock::TooOld,
    }
}

fn hitch(stuck: &Stuck) -> Option<Hitch> {
    Some(match stuck {
        Stuck::Offline(_) => Hitch::Offline,
        Stuck::NotTrusted(_) => Hitch::NotTrusted,
        Stuck::Behind(_) => Hitch::Behind,
        Stuck::Expired => Hitch::TooOld,
        Stuck::Damaged(_) => Hitch::Damaged,
        Stuck::Moved(was) => Hitch::Moved(moved(*was)),
        Stuck::Withdrawn(why) => Hitch::Withdrawn(why.clone()),
        Stuck::Refused(why) | Stuck::Disk(why) => Hitch::Other(why.clone()),
        Stuck::NothingNewer | Stuck::Busy => return None,
    })
}

const fn moved(was: Was) -> Moved {
    match was {
        Was::Repository => Moved::Repository,
        Was::Signer => Moved::Signer,
    }
}

fn good(item: Item) -> Good {
    Good {
        icon: good_icon(&item.icon),
        moved: item.moved.map(moved),
        going: item.doing.map(|doing| match doing {
            At::Waiting => Going::Waiting,
            At::Downloading { have, all } => Going::Downloading(have as f64 / all.max(1) as f64),
            At::Installing => Going::Installing,
        }),
        hitch: item.stuck.as_ref().and_then(hitch),
        id: item.id,
        title: item.title,
        summary: item.summary,
        notes: item.notes,
        pictures: item.pictures.into_iter().map(|one| Picture { sha256: one.sha256, width: one.width, height: one.height }).collect(),
        categories: item.categories,
        publisher: item.publisher,
        official: item.official,
        version: item.version,
        runtime: item.runtime,
        size: item.size,
        needs: item.needs,
        part_of: item.part_of,
        company: company::company(item.company),
        bundle: item.bundle.map(|bundle| (bundle.done, bundle.all)),
        web_window: item.web_window.map(|window| PageMemory { mb: window.here() }),
        native_page: item.native_page.filter(|_| item.official).map(|page| PageMemory { mb: page.here() }),
        installed: item.installed,
        can_update: item.can_update,
        beta: item.beta,
        has_beta: item.has_beta,
    }
}

impl Seller for Stall {
    fn shop_reader(self: Arc<Self>) -> Option<ShopReader> {
        Some(ticket::reader(self))
    }

    fn node_manager(self: Arc<Self>) -> Option<Arc<dyn app_shell_settings::NodeManager>> {
        Some(self)
    }

    fn shop(&self) -> Shop {
        let shelf = self.market.shelf();
        Shop {
            stock: stock(shelf.state),
            goods: shelf.items.into_iter().map(good).collect(),
            by_itself: shelf.by_itself,
            is_checking: shelf.is_checking,
            checked: shelf.checked.and_then(|at| at.try_into().ok()),
            hitch: shelf.trouble.as_ref().and_then(hitch),
        }
    }

    fn picture(&self, plugin: &str, sha256: &str, longest: u32) -> PictureTask {
        let (market, plugin, sha256) = (Arc::clone(&self.market), plugin.to_owned(), sha256.to_owned());
        let work = self.runtime.spawn(async move {
            let bytes = market.picture(&plugin, &sha256).await.inspect_err(|why| log::warn!("{plugin}: a picture of it did not come: {why}")).ok()?;
            tokio::task::spawn_blocking(move || crate::plugins::still(bytes, longest)).await.ok()?
        });
        Box::pin(async move { work.await.ok()? })
    }

    fn put(&self, plugin: &str, also_moved: bool) -> Doing {
        let (market, plugin) = (Arc::clone(&self.market), plugin.to_owned());
        let agreed = if also_moved { Agreed::AlsoMoved } else { Agreed::Pressed };
        let work = self.runtime.spawn(async move {
            match company::together(&market, &plugin, market.put(&plugin, Patience::User, agreed), |_| true).await {
                Ok(version) => {
                    log::info!("{plugin} {version} is installed from the market");
                    Ok(())
                }
                Err(why) => {
                    log::warn!("{plugin} was not installed from the market: {why:?}");
                    Err(match why {
                        company::Halt::Itself(why) => why.to_string(),
                        company::Halt::Before(title, why) => format!("{}: {why}", title.en),
                    })
                }
            }
        });
        Box::pin(async move { work.await.map_err(|error| error.to_string())? })
    }

    fn fill_up(&self, plugin: &str) {
        let (market, plugin) = (Arc::clone(&self.market), plugin.to_owned());
        drop(self.runtime.spawn(async move {
            let mut company = market.company(&plugin);
            company.after.splice(0..0, std::mem::take(&mut company.before));
            market.begin(&plugin, &company);
            market.arrived(&plugin);
            company::rest(&market, plugin, company);
        }));
    }

    fn cancel_put(&self, plugin: &str) {
        self.market.cancel(plugin);
    }

    fn check(&self) -> Doing {
        let market = Arc::clone(&self.market);
        let work = self.runtime.spawn(async move {
            market.refresh().await.map_err(|why| {
                log::warn!("the market: {why}");
                why.to_string()
            })
        });
        Box::pin(async move { work.await.map_err(|error| error.to_string())? })
    }

    fn update_by_itself(&self, on: bool) -> Result<(), String> {
        self.market.choose(|chosen| chosen.by_itself = on)?;
        if on {
            self.catch_up();
        }
        Ok(())
    }

    fn take_betas(&self, plugin: &str, on: bool) -> Result<(), String> {
        self.market.choose(|chosen| {
            if on {
                chosen.beta.insert(plugin.to_owned());
            } else {
                chosen.beta.remove(plugin);
            }
        })
    }

    fn turned_on(&self) {
        let market = Arc::clone(&self.market);
        drop(self.runtime.spawn(async move { market.apply_revoked().await }));
    }
}

impl Stall {
    fn catch_up(&self) {
        let market = Arc::clone(&self.market);
        drop(self.runtime.spawn(async move { market.keep_up().await }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_for_trying_must_be_sound_and_the_usual_one_is_used_without_it() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("market.json");
        assert_eq!(place(None), Ok(Place::default()));
        assert!(place(Some(&file)).is_err());
        std::fs::write(&file, "{}").unwrap();
        assert!(place(Some(&file)).is_err());
    }

    #[test]
    fn what_needs_no_word_is_not_a_hitch() {
        assert_eq!(hitch(&Stuck::NothingNewer), None);
        assert_eq!(hitch(&Stuck::Busy), None);
        assert_eq!(hitch(&Stuck::Moved(Was::Signer)), Some(Hitch::Moved(Moved::Signer)));
        assert_eq!(hitch(&Stuck::NotTrusted("a key and an address".into())), Some(Hitch::NotTrusted));
    }
}
