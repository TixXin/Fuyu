use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, PoisonError, Weak},
};

use futures::future::BoxFuture;

use super::{Good, Hitch, Moved, Shop, Stock};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PutError {
    Unavailable,
    Missing,
    Ambiguous,
    Stale,
    Busy,
    NeedsConfirmation(Moved),
    WriteFailed(String),
    Failed(Hitch),
}

pub type PutTask = BoxFuture<'static, Result<String, PutError>>;

pub struct ShopListing<T> {
    pub stock: Stock,
    pub rows: Vec<(Good, Option<T>)>,
    pub by_itself: bool,
    pub is_checking: bool,
    pub checked: Option<u64>,
    pub hitch: Option<Hitch>,
}

#[derive(Clone)]
pub struct ShopOffer {
    identity: Arc<dyn Send + Sync>,
    submit: Arc<dyn Fn(Approval) -> PutTask + Send + Sync>,
}

enum Approval {
    Pressed,
    ConfirmMove,
}

impl ShopOffer {
    fn bind<T: Send + Sync + 'static>(
        identity: Arc<T>,
        candidate: Arc<T>,
        moved: Option<Moved>,
        confirm_move: fn(&T) -> T,
        put: Weak<impl Fn(Arc<T>) -> PutTask + Send + Sync + 'static>,
    ) -> Self {
        let submit = Arc::new(move |approval| -> PutTask {
            let candidate = Arc::clone(&candidate);
            let put = put.clone();
            Box::pin(async move {
                let put = put.upgrade().ok_or(PutError::Unavailable)?;
                let offer = match approval {
                    Approval::Pressed => candidate,
                    Approval::ConfirmMove if moved.is_some() => Arc::new(confirm_move(&candidate)),
                    Approval::ConfirmMove => return Err(PutError::Stale),
                };
                let task = put(offer);
                drop(put);
                task.await
            })
        });
        Self { identity, submit }
    }

    pub fn same_candidate(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.identity, &other.identity)
    }

    pub fn put(&self) -> PutTask {
        (self.submit)(Approval::Pressed)
    }

    pub fn put_confirmed(&self) -> PutTask {
        (self.submit)(Approval::ConfirmMove)
    }
}

pub struct ShopRow<'a> {
    pub good: &'a Good,
    pub offer: Result<&'a ShopOffer, PutError>,
}

#[derive(Clone)]
pub struct OfferedShop {
    shop: Shop,
    offers: Vec<Result<ShopOffer, PutError>>,
}

impl OfferedShop {
    pub fn shop(&self) -> &Shop {
        &self.shop
    }

    pub fn rows(&self) -> impl ExactSizeIterator<Item = ShopRow<'_>> {
        self.shop.goods.iter().zip(&self.offers).map(|(good, offer)| ShopRow {
            good,
            offer: offer.as_ref().map_err(Clone::clone),
        })
    }

    pub fn for_plugin(&self, plugin: &str) -> Result<ShopRow<'_>, PutError> {
        let row = self.rows().find(|row| row.good.id == plugin).ok_or(PutError::Missing)?;
        if matches!(row.offer, Err(PutError::Ambiguous)) {
            return Err(PutError::Ambiguous);
        }
        Ok(row)
    }
}

#[derive(Clone)]
pub struct ShopReader(Arc<dyn Fn() -> OfferedShop + Send + Sync>);

impl ShopReader {
    pub fn new<T: Send + Sync + 'static>(
        read: impl Fn() -> ShopListing<T> + Send + Sync + 'static,
        same_candidate: fn(&T, &T) -> bool,
        confirm_move: fn(&T) -> T,
        put: impl Fn(Arc<T>) -> PutTask + Send + Sync + 'static,
    ) -> Self {
        let identities = Mutex::new(HashMap::<String, Weak<T>>::new());
        let put = Arc::new(put);
        Self(Arc::new(move || {
            let listing = read();
            let mut previous = identities.lock().unwrap_or_else(PoisonError::into_inner);
            let mut next = HashMap::with_capacity(listing.rows.len());
            let shown = listing.pair(|good, candidate| {
                let candidate = Arc::new(candidate);
                let identity = previous.get(&good.id)
                    .and_then(Weak::upgrade)
                    .filter(|old| same_candidate(old, &candidate))
                    .unwrap_or_else(|| Arc::clone(&candidate));
                next.insert(good.id.clone(), Arc::downgrade(&identity));
                ShopOffer::bind(identity, candidate, good.moved, confirm_move, Arc::downgrade(&put))
            });
            *previous = next;
            shown
        }))
    }

    pub fn read(&self) -> OfferedShop {
        (self.0)()
    }
}

impl<T> ShopListing<T> {
    fn pair(self, mut bind: impl FnMut(&Good, T) -> ShopOffer) -> OfferedShop {
        let mut seen = HashSet::with_capacity(self.rows.len());
        let mut repeated = HashSet::new();
        for (good, _) in &self.rows {
            if !seen.insert(good.id.as_str()) {
                repeated.insert(good.id.clone());
            }
        }
        let (goods, offers) = self.rows.into_iter().map(|(good, candidate)| {
            let offer = if repeated.contains(&good.id) {
                Err(PutError::Ambiguous)
            } else {
                candidate.map(|value| bind(&good, value)).ok_or(PutError::Missing)
            };
            (good, offer)
        }).unzip();
        let shop = Shop {
            stock: self.stock,
            goods,
            by_itself: self.by_itself,
            is_checking: self.is_checking,
            checked: self.checked,
            hitch: self.hitch,
        };
        OfferedShop { shop, offers }
    }
}

#[cfg(test)]
mod tests;
