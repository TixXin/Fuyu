use app_kernel::{Source, Status};
use fuyu_api::{PluginRuntime, Words};

use super::{Doing, Market, Offer, OfferedShelf, Picture, Stuck, author::{self, Moved}};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Never,
    Ready,
    TooOld,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: String,
    pub runtime: PluginRuntime,
    pub title: Words,
    pub summary: Words,
    pub icon: String,
    pub publisher: String,
    pub official: bool,
    pub categories: Vec<String>,
    pub version: String,
    pub notes: Words,
    pub pictures: Vec<Picture>,
    pub size: u64,
    pub needs: Vec<String>,
    pub part_of: Option<String>,
    pub company: super::Company,
    pub bundle: Option<super::Progress>,
    pub web_window: Option<super::index::PageMemory>,
    pub native_page: Option<super::index::PageMemory>,
    pub installed: Option<String>,
    pub can_update: bool,
    pub moved: Option<Moved>,
    pub beta: bool,
    pub has_beta: bool,
    pub doing: Option<Doing>,
    pub stuck: Option<Stuck>,
    pub retrying: bool,
    pub node: Option<crate::node::State>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shelf {
    pub state: State,
    pub items: Vec<Item>,
    pub by_itself: bool,
    pub is_checking: bool,
    pub checked: Option<i64>,
    pub trouble: Option<Stuck>,
}

impl Market {
    pub fn shelf(&self) -> Shelf {
        self.read_shelf(None)
    }

    pub fn shelf_with_offers(&self) -> OfferedShelf {
        let mut items = Vec::new();
        let shelf = self.read_shelf(Some(&mut items));
        OfferedShelf {
            state: shelf.state,
            items,
            by_itself: shelf.by_itself,
            is_checking: shelf.is_checking,
            checked: shelf.checked,
            trouble: shelf.trouble,
        }
    }

    fn read_shelf(&self, mut offers: Option<&mut Vec<(Item, Option<Offer>)>>) -> Shelf {
        let usable = self.index();
        let plugins = self.kernel.plugins_with_switches();
        let now = self.now();
        let state = match (&usable, &now.index) {
            (Ok(_), _) => State::Ready,
            (Err(_), Some(_)) => State::TooOld,
            (Err(_), None) => State::Never,
        };
        let mut shelf = Shelf {
            state,
            items: Vec::new(),
            by_itself: now.chosen.by_itself,
            is_checking: now.is_checking,
            checked: now.checked,
            trouble: now.trouble.clone(),
        };
        let Ok((index, revoked)) = usable else { return shelf };
        let there: Vec<_> = plugins.iter().map(|(plugin, _)| plugin.clone()).collect();
        self.on_scene(&index, &revoked, &there, &now.known, |scene| for listing in &index.listings {
            let id = &listing.id;
            let found = plugins.iter().find(|(plugin, _)| *plugin.id == **id);
            let plugin = found.map(|(plugin, _)| plugin);
            if plugin.is_some_and(|plugin| matches!(plugin.source, Source::Developer(_))) {
                continue;
            }
            let beta = now.chosen.beta.contains(id);
            let installed = plugin.map(|plugin| plugin.version.clone());
            let choice = self.choice(&index, listing, &revoked, plugin, beta);
            let offered = choice.install.or(choice.update);
            let current = || listing.releases.iter().find(|release| Some(release.version_text()) == installed.as_deref());
            let matched = offered.or_else(current);
            let Some(shown) = matched.or_else(|| listing.releases.first().filter(|_| plugin.is_some())) else {
                continue;
            };
            let known = now.known.get(id);
            let pin = known.map(|known| &known.pin).filter(|pin| !pin.repository.is_empty());
            let failure = now.node_failures.get(id);
            let node = if now.using_node.contains(id) {
                Some(self.node_status())
            } else {
                failure.map(|failure| crate::node::State::Broken(failure.why.clone()))
            };
            let startup = plugin.filter(|plugin| plugin.runtime == PluginRuntime::Node).map(|plugin| &plugin.status);
            let starting = matches!(startup, Some(Status::Starting)).then_some(Doing::Installing);
            let failed = match startup {
                Some(Status::Broken { why }) if !now.doing.contains_key(id) => Some(Stuck::Refused(why.clone())),
                _ => None,
            };
            let item = Item {
                id: id.clone(),
                runtime: shown.runtime,
                title: shown.title.clone(),
                summary: shown.summary.clone(),
                icon: shown.icon.clone(),
                publisher: listing.publisher.clone(),
                official: listing.official,
                categories: shown.categories.clone(),
                version: shown.version_text().to_owned(),
                notes: if matched.is_some() { shown.notes.clone() } else { Words::default() },
                pictures: shown.pictures.clone(),
                size: shown.size,
                needs: shown.needs.clone(),
                part_of: shown.part_of.clone(),
                company: scene.company(listing, shown),
                bundle: now.bundles.get(id).copied(),
                web_window: shown.web_window,
                native_page: shown.native_page,
                can_update: choice.update.is_some(),
                moved: choice.update.and_then(|release| author::moved(listing, release, pin)),
                installed,
                beta,
                has_beta: listing.releases.iter().any(|release| !release.version.pre.is_empty()),
                doing: now.doing.get(id).copied().or(starting),
                stuck: now.stuck.get(id).cloned().or(failed),
                retrying: now.retrying.contains(id) || failure.is_some_and(|failure| failure.retrying()),
                node,
            };
            if let Some(items) = offers.as_mut() {
                let original = found.map(|(_, snapshot)| snapshot);
                let offer = offered
                    .filter(|_| original.is_none_or(|was| !was.update_pending() && was.same_installation(was)))
                    .map(|release| Offer::new(self, listing, release, original, beta, known, item.moved));
                items.push((item, offer));
            } else {
                shelf.items.push(item);
            }
        });
        shelf
    }
}
