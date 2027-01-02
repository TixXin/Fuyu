use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Condvar, Mutex, PoisonError, Weak},
    thread::{self, ThreadId},
};

use futures::future::BoxFuture;
use fuyu_api::PluginRuntime;

use super::{Good, Hitch, Moved, Shop, Stock};

mod ticket;
pub use ticket::{CheckedPutTask, PutOutcome, PutStop, StopStatus};
use ticket::{Pending, SellerTask, StopStates};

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
    submit: Arc<dyn Fn(Approval, bool) -> (PutStop, CheckedPutTask) + Send + Sync>,
}

enum Approval {
    Pressed,
    ConfirmMove,
}

impl ShopOffer {
    fn bind<T, W, C>(
        identity: Arc<Identity<T>>,
        candidate: Arc<T>,
        moved: Option<Moved>,
        confirm_move: fn(&T) -> T,
        owner: Weak<Reader>,
        open: fn(StopStates) -> (W, C),
        put: Weak<impl Fn(Arc<T>, Option<W>) -> SellerTask + Send + Sync + 'static>,
    ) -> Self
    where
        T: Send + Sync + 'static,
        W: Send + 'static,
        C: Fn() -> StopStatus + Send + Sync + 'static,
    {
        let submit = Arc::new(move |approval, checked| {
            let candidate = Arc::clone(&candidate);
            let owner = owner.clone();
            let put = put.clone();
            let (stop, pending, worker) = Pending::new(checked, open);
            let prepare = move || {
                if owner.strong_count() == 0 {
                    return Err(PutError::Unavailable);
                }
                let put = put.upgrade().ok_or(PutError::Unavailable)?;
                let offer = match approval {
                    Approval::Pressed => candidate,
                    Approval::ConfirmMove if moved.is_some() => Arc::new(confirm_move(&candidate)),
                    Approval::ConfirmMove => return Err(PutError::Stale),
                };
                Ok(move || put(offer, worker))
            };
            (stop, pending.run(prepare))
        });
        Self { identity, submit }
    }

    pub fn same_candidate(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.identity, &other.identity)
    }

    pub fn put(&self) -> PutTask {
        self.legacy(Approval::Pressed)
    }

    pub fn put_confirmed(&self) -> PutTask {
        self.legacy(Approval::ConfirmMove)
    }

    fn legacy(&self, approval: Approval) -> PutTask {
        let (_, task) = (self.submit)(approval, false);
        Box::pin(async move {
            match task.await {
                Ok(PutOutcome::Installed(version)) => Ok(version),
                Ok(PutOutcome::Stopped | PutOutcome::Unknown) => Err(PutError::Unavailable),
                Err(why) => Err(why),
            }
        })
    }

    pub fn put_checked(&self) -> (PutStop, CheckedPutTask) {
        (self.submit)(Approval::Pressed, true)
    }

    pub fn put_confirmed_checked(&self) -> (PutStop, CheckedPutTask) {
        (self.submit)(Approval::ConfirmMove, true)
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
    sequence: u64,
}

impl OfferedShop {
    pub fn shop(&self) -> &Shop {
        &self.shop
    }

    pub(crate) fn sequence(&self) -> u64 {
        self.sequence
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

struct Identity<T> {
    candidate: Arc<T>,
    runtime: PluginRuntime,
    version: String,
    installed: Option<String>,
    publisher: String,
    official: bool,
    beta: bool,
    moved: Option<Moved>,
}

impl<T> Identity<T> {
    fn new(good: &Good, candidate: &Arc<T>) -> Self {
        Self {
            candidate: Arc::clone(candidate),
            runtime: good.runtime,
            version: good.version.clone(),
            installed: good.installed.clone(),
            publisher: good.publisher.clone(),
            official: good.official,
            beta: good.beta,
            moved: good.moved,
        }
    }

    fn matches(&self, good: &Good, candidate: &T, same: fn(&T, &T) -> bool) -> bool {
        self.runtime == good.runtime
            && self.version == good.version
            && self.installed == good.installed
            && self.publisher == good.publisher
            && self.official == good.official
            && self.beta == good.beta
            && self.moved == good.moved
            && same(&self.candidate, candidate)
    }
}

type Read = Box<dyn FnMut(Weak<Reader>) -> OfferedShop + Send>;

struct Queue {
    order: VecDeque<ThreadId>,
    read: Option<Read>,
}

struct Reader {
    queue: Mutex<Queue>,
    ready: Condvar,
}

struct Turn<'a> {
    reader: &'a Reader,
    read: Option<Read>,
}

impl Reader {
    fn enter(&self) -> Option<Turn<'_>> {
        let id = thread::current().id();
        let mut queue = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
        if queue.order.front() == Some(&id) {
            return None;
        }
        queue.order.push_back(id);
        let mut queue = self.ready.wait_while(queue, |q| q.order.front() != Some(&id))
            .unwrap_or_else(PoisonError::into_inner);
        Some(Turn { reader: self, read: queue.read.take() })
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut queue = self.reader.queue.lock().unwrap_or_else(PoisonError::into_inner);
        queue.read = self.read.take();
        queue.order.pop_front();
        drop(queue);
        self.reader.ready.notify_all();
    }
}

#[derive(Clone)]
pub struct ShopReader(Arc<Reader>);

impl ShopReader {
    pub fn new<T: Send + Sync + 'static>(
        read: impl Fn() -> ShopListing<T> + Send + Sync + 'static,
        same_candidate: fn(&T, &T) -> bool,
        confirm_move: fn(&T) -> T,
        put: impl Fn(Arc<T>) -> PutTask + Send + Sync + 'static,
    ) -> Self {
        Self::with_tickets(read, same_candidate, confirm_move, |states| {
            ((), move || states.unsupported)
        }, move |offer, _| {
            let task = put(offer);
            Box::pin(async move { task.await.map(Some) })
        })
    }

    pub fn with_tickets<T, W, C>(
        read: impl Fn() -> ShopListing<T> + Send + Sync + 'static,
        same_candidate: fn(&T, &T) -> bool,
        confirm_move: fn(&T) -> T,
        open: fn(StopStates) -> (W, C),
        put: impl Fn(Arc<T>, Option<W>) -> SellerTask + Send + Sync + 'static,
    ) -> Self
    where
        T: Send + Sync + 'static,
        W: Send + 'static,
        C: Fn() -> StopStatus + Send + Sync + 'static,
    {
        let mut identities = HashMap::<String, Weak<Identity<T>>>::new();
        let mut sequence = 0_u64;
        let put = Arc::new(put);
        let paired = move |owner: Weak<Reader>| {
            let previous = std::mem::take(&mut identities);
            let listing = read();
            sequence += 1;
            let mut next = HashMap::with_capacity(listing.rows.len());
            let shown = listing.pair(sequence, |good, candidate| {
                let candidate = Arc::new(candidate);
                let identity = previous.get(&good.id)
                    .and_then(Weak::upgrade)
                    .filter(|old| old.matches(good, &candidate, same_candidate))
                    .unwrap_or_else(|| Arc::new(Identity::new(good, &candidate)));
                next.insert(good.id.clone(), Arc::downgrade(&identity));
                ShopOffer::bind(identity, candidate, good.moved, confirm_move, owner.clone(), open, Arc::downgrade(&put))
            });
            identities = next;
            shown
        };
        Self(Arc::new(Reader {
            queue: Mutex::new(Queue { order: VecDeque::new(), read: Some(Box::new(paired)) }),
            ready: Condvar::new(),
        }))
    }

    pub fn read(&self) -> OfferedShop {
        let Some(mut turn) = self.0.enter() else {
            return OfferedShop { shop: Shop::default(), offers: Vec::new(), sequence: 0 };
        };
        let read = turn.read.as_mut().expect("the first reader owns the listing");
        read(Arc::downgrade(&self.0))
    }
}

impl<T> ShopListing<T> {
    fn pair(self, sequence: u64, mut bind: impl FnMut(&Good, T) -> ShopOffer) -> OfferedShop {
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
        OfferedShop { shop, offers, sequence }
    }
}

#[cfg(test)]
mod tests;
