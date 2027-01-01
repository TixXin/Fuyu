use std::collections::{BTreeMap, BTreeSet};

use app_kernel::{Patience, Plugin};
use fuyu_api::Words;
use futures::{StreamExt, stream};

use super::{
    Market, Stuck,
    index::{Index, Listing, Release},
    kept::Known,
    putting::Agreed,
    revoked::Revoked,
};

const TOGETHER: usize = 3;
const DEEPEST: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Because {
    Head,
    Part,
    Needed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mate {
    pub id: String,
    pub title: Words,
    pub size: u64,
    pub publisher: String,
    pub official: bool,
    pub because: Because,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Better {
    pub why: Words,
    pub from: Option<(String, Words)>,
    pub here: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Company {
    pub before: Vec<Mate>,
    pub after: Vec<Mate>,
    pub lacking: Vec<String>,
    pub better: Vec<Better>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub all: usize,
}

pub(super) struct Scene<'s> {
    index: &'s Index,
    installed: BTreeSet<&'s str>,
    left: BTreeSet<&'s str>,
    offers: &'s dyn Fn(&str) -> bool,
    picks: BTreeMap<&'s str, &'s Release>,
}

impl<'s> Scene<'s> {
    fn has(&self, id: &str) -> bool {
        self.installed.contains(id)
    }

    fn pick(&self, id: &str) -> Option<&'s Release> {
        self.picks.get(id).copied()
    }

    fn mate(listing: &Listing, release: &Release, because: Because) -> Mate {
        Mate {
            id: listing.id.clone(),
            title: release.title.clone(),
            size: release.size,
            publisher: listing.publisher.clone(),
            official: listing.official,
            because,
        }
    }

    fn provider(&self, service: &str, beside: &Listing) -> Option<(&'s Listing, &'s Release)> {
        self.index.listings.iter()
            .filter(|listing| listing.id != beside.id && !self.has(&listing.id))
            .filter_map(|listing| Some((listing, self.pick(&listing.id).filter(|release| release.provides.iter().any(|name| name == service))?)))
            .min_by_key(|(listing, _)| (!listing.official, listing.publisher != beside.publisher))
    }

    fn lead(&self, listing: &Listing, release: &Release, deep: usize, met: &mut BTreeSet<String>, company: &mut Company) {
        met.insert(listing.id.clone());
        if deep == 0 {
            return;
        }
        let head = release.part_of.as_deref().filter(|head| !self.has(head) && !met.contains(*head));
        if let Some(head) = head {
            match self.index.get(head).zip(self.pick(head)) {
                Some((head, its)) => {
                    self.lead(head, its, deep - 1, met, company);
                    company.before.push(Self::mate(head, its, Because::Head));
                    self.follow(head, its, met, company);
                }
                None => company.lacking.push(head.to_owned()),
            }
        }
        for service in &release.requires {
            let coming = company.before.iter().any(|mate| self.pick(&mate.id).is_some_and(|release| release.provides.contains(service)));
            if coming || (self.offers)(service) || company.lacking.contains(service) {
                continue;
            }
            match self.provider(service, listing) {
                Some((next, its)) if !met.contains(&next.id) => {
                    self.lead(next, its, deep - 1, met, company);
                    company.before.push(Self::mate(next, its, Because::Needed));
                    self.follow(next, its, met, company);
                }
                Some(_) => {}
                None => company.lacking.push(service.clone()),
            }
        }
    }

    fn follow(&self, head: &Listing, release: &Release, met: &mut BTreeSet<String>, company: &mut Company) {
        for part in &self.index.listings {
            let brought = release.parts.as_ref().is_none_or(|parts| parts.contains(&part.id));
            let same = part.official == head.official && part.publisher == head.publisher;
            if !brought || !same || met.contains(&part.id) || self.has(&part.id) || self.left.contains(&*part.id) {
                continue;
            }
            if let Some(its) = self.pick(&part.id).filter(|its| its.part_of.as_deref() == Some(&*head.id)) {
                met.insert(part.id.clone());
                company.after.push(Self::mate(part, its, Because::Part));
            }
        }
    }

    pub(super) fn company(&self, listing: &Listing, release: &Release) -> Company {
        let mut company = Company::default();
        let mut met = BTreeSet::new();
        self.lead(listing, release, DEEPEST, &mut met, &mut company);
        self.follow(listing, release, &mut met, &mut company);
        company.better = release.better_with.iter().map(|helper| {
            let here = (self.offers)(&helper.service);
            let from = if here { None } else { self.provider(&helper.service, listing).map(|(listing, release)| (listing.id.clone(), release.title.clone())) };
            Better { why: helper.why.clone(), from, here }
        }).collect();
        company
    }
}

impl Market {
    /// Does `work` with what is installed, what may be installed and who offers what. The caller
    /// holds the lock on `known`, so nothing in here may take it.
    pub(super) fn on_scene<T>(
        &self, index: &Index, revoked: &Revoked, plugins: &[Plugin], known: &BTreeMap<String, Known>, work: impl FnOnce(&Scene) -> T,
    ) -> T {
        let provided: BTreeSet<&str> = plugins.iter().filter_map(|plugin| plugin.manifest.as_ref())
            .flat_map(|manifest| manifest.provides.iter().map(String::as_str)).collect();
        let installed: BTreeSet<&str> = plugins.iter().map(|plugin| &*plugin.id).collect();
        let scene = Scene {
            index,
            left: known.iter().filter(|(id, known)| known.was_here() && !installed.contains(id.as_str())).map(|(id, _)| id.as_str()).collect(),
            offers: &|service| self.kernel.offers(service) || provided.contains(service),
            picks: index.listings.iter()
                .filter_map(|listing| Some((listing.id.as_str(), self.choice(index, listing, revoked, None, false).install?))).collect(),
            installed,
        };
        work(&scene)
    }

    /// What else has to come with a plugin: its main plugin and what it cannot do without
    /// before it, its parts after it.
    pub fn company(&self, id: &str) -> Company {
        let Ok((index, revoked)) = self.index() else { return Company::default() };
        let Some(listing) = index.get(id) else { return Company::default() };
        let plugins = self.kernel.plugins();
        let plugin = plugins.iter().find(|plugin| *plugin.id == *id);
        let now = self.now();
        let choice = self.choice(&index, listing, &revoked, plugin, now.chosen.beta.contains(id));
        let current = || listing.releases.iter().find(|release| plugin.is_some_and(|plugin| release.version_text() == plugin.version));
        let Some(release) = choice.install.or(choice.update).or_else(current) else { return Company::default() };
        self.on_scene(&index, &revoked, &plugins, &now.known, |scene| scene.company(listing, release))
    }

    fn goes(&self, id: &str, step: impl FnOnce(&mut Progress)) {
        if let Some(progress) = self.now().bundles.get_mut(id) {
            step(progress);
        }
        (self.tell)();
    }

    /// Says that `id` comes with others, so that its card shows how far along they are.
    pub fn begin(&self, id: &str, company: &Company) {
        let all = company.before.len() + company.after.len() + 1;
        if all > 1 {
            self.now().bundles.insert(id.to_owned(), Progress { done: 0, all });
            (self.tell)();
        }
    }

    pub fn end(&self, id: &str) {
        if self.now().bundles.remove(id).is_some() {
            (self.tell)();
        }
    }

    pub fn arrived(&self, id: &str) {
        self.goes(id, |progress| progress.done += 1);
    }

    /// Installs what has to be there first, in order. The first that fails stops the rest.
    pub async fn put_before(&self, id: &str, company: &Company) -> Result<(), (Words, Stuck)> {
        for mate in &company.before {
            if self.installed(&mate.id).is_none() {
                self.put(&mate.id, Patience::User, Agreed::Pressed).await.map_err(|why| (mate.title.clone(), why))?;
            }
            self.arrived(id);
        }
        Ok(())
    }

    /// Installs the parts, a few at a time. One that fails keeps its reason in the market and
    /// does not hold up the rest.
    pub async fn put_after(&self, id: &str, company: &Company) {
        stream::iter(&company.after)
            .for_each_concurrent(TOGETHER, |mate| async {
                if self.installed(&mate.id).is_none() {
                    let _ = self.put(&mate.id, Patience::User, Agreed::Pressed).await;
                }
                self.arrived(id);
            })
            .await;
    }
}

#[cfg(test)]
mod tests;
