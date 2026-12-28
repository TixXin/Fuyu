use std::{fmt, sync::{Arc, Weak}};

use app_kernel::{Plugin, SwitchSnapshot};

use super::{
    Item, Known, Listing, Market, Moved, State, Stuck,
    author::{AuthorKey, Pin},
    index::Release,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OfferedShelf {
    pub state: State,
    pub items: Vec<(Item, Option<Offer>)>,
    pub by_itself: bool,
    pub is_checking: bool,
    pub checked: Option<i64>,
    pub trouble: Option<Stuck>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OfferError {
    Stale,
    NeedsConfirmation(Moved),
    Failed(Stuck),
}

#[derive(Clone)]
pub struct Offer {
    target: Arc<Target>,
    confirmed: bool,
}

struct Target {
    market: Weak<Market>,
    original: Option<SwitchSnapshot>,
    candidate: Candidate,
}

#[derive(PartialEq)]
struct Candidate {
    id: String,
    official: bool,
    publisher: String,
    authors: Vec<AuthorKey>,
    release: Release,
    beta: bool,
    pin: Pin,
    installed_once: bool,
    moved: Option<Moved>,
}

impl Candidate {
    fn new(
        listing: &Listing,
        release: &Release,
        beta: bool,
        known: Option<&Known>,
        installed: bool,
        moved: Option<Moved>,
    ) -> Self {
        Self {
            id: listing.id.clone(),
            official: listing.official,
            publisher: listing.publisher.clone(),
            authors: listing.author_keys.clone(),
            release: release.clone(),
            beta,
            pin: known.map(|known| known.pin.clone()).unwrap_or_default(),
            installed_once: installed || known.is_some_and(|known| known.installed_once),
            moved,
        }
    }
}

impl fmt::Debug for Offer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Offer").finish_non_exhaustive()
    }
}

impl PartialEq for Offer {
    fn eq(&self, other: &Self) -> bool {
        self.confirmed == other.confirmed && self.same_candidate(other)
    }
}

impl Offer {
    pub fn same_candidate(&self, other: &Self) -> bool {
        let (a, b) = (&self.target, &other.target);
        Arc::ptr_eq(a, b)
            || a.market.ptr_eq(&b.market) && a.candidate == b.candidate && self.same_original(b.original.as_ref())
    }

    #[must_use]
    pub fn confirm_move(&self) -> Self {
        Self { target: Arc::clone(&self.target), confirmed: self.target.candidate.moved.is_some() }
    }

    pub(super) fn new(
        market: &Market,
        listing: &Listing,
        release: &Release,
        original: Option<&SwitchSnapshot>,
        beta: bool,
        known: Option<&Known>,
        moved: Option<Moved>,
    ) -> Self {
        let target = Target {
            market: market.me.clone(),
            original: original.cloned(),
            candidate: Candidate::new(listing, release, beta, known, original.is_some(), moved),
        };
        Self { target: Arc::new(target), confirmed: false }
    }

    pub(super) fn id(&self) -> &str {
        &self.target.candidate.id
    }

    pub(super) fn agreed(&self) -> super::Agreed {
        if self.confirmed { super::Agreed::AlsoMoved } else { super::Agreed::Pressed }
    }

    fn same_original(&self, current: Option<&SwitchSnapshot>) -> bool {
        match (&self.target.original, current) {
            (None, None) => true,
            (Some(was), Some(now)) => was.same_installation(now),
            _ => false,
        }
    }

    pub(super) fn original(&self, market: &Market) -> Result<Option<Plugin>, Stuck> {
        if !self.target.market.ptr_eq(&market.me) {
            return Err(Stuck::NothingNewer);
        }
        let found = market.kernel.plugins_with_switches().into_iter().find(|(_, now)| now.id() == self.id());
        let current = found.as_ref().map(|(_, now)| now);
        if !self.same_original(current) || current.is_some_and(SwitchSnapshot::update_pending) {
            return Err(Stuck::NothingNewer);
        }
        Ok(found.map(|(plugin, _)| plugin))
    }

    pub(super) fn check(
        &self,
        listing: &Listing,
        release: &Release,
        beta: bool,
        known: Option<&Known>,
        moved: Option<Moved>,
    ) -> Result<(), Stuck> {
        let current = Candidate::new(listing, release, beta, known, self.target.original.is_some(), moved);
        if self.target.candidate != current {
            return Err(Stuck::NothingNewer);
        }
        Ok(())
    }
}
