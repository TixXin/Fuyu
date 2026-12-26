use app_kernel::Source;
use fuyu_api::{PluginRuntime, Words};

use super::{Doing, Market, Stuck, author::{self, Moved}};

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
    pub size: u64,
    pub installed: Option<String>,
    pub can_update: bool,
    pub moved: Option<Moved>,
    pub beta: bool,
    pub has_beta: bool,
    pub doing: Option<Doing>,
    pub stuck: Option<Stuck>,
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
        let usable = self.index();
        let plugins = self.kernel.plugins();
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
        for listing in &index.listings {
            let id = &listing.id;
            let plugin = plugins.iter().find(|plugin| *plugin.id == **id);
            if plugin.is_some_and(|plugin| matches!(plugin.source, Source::Developer(_))) {
                continue;
            }
            let beta = now.chosen.beta.contains(id);
            let installed = plugin.map(|plugin| plugin.version.clone());
            let choice = self.choice(listing, &revoked, installed.as_deref(), beta);
            let offered = choice.install.or(choice.update);
            let current = || listing.releases.iter().find(|release| Some(release.version_text()) == installed.as_deref());
            let Some(shown) = offered.or_else(current).or_else(|| listing.releases.first().filter(|_| plugin.is_some())) else {
                continue;
            };
            let pin = now.known.get(id).map(|known| &known.pin).filter(|pin| !pin.repository.is_empty());
            shelf.items.push(Item {
                id: id.clone(),
                runtime: shown.runtime,
                title: shown.title.clone(),
                summary: shown.summary.clone(),
                icon: shown.icon.clone(),
                publisher: listing.publisher.clone(),
                official: listing.official,
                categories: shown.categories.clone(),
                version: shown.version_text().to_owned(),
                notes: shown.notes.clone(),
                size: shown.size,
                can_update: choice.update.is_some(),
                moved: choice.update.and_then(|release| author::moved(listing, release, pin)),
                installed,
                beta,
                has_beta: listing.releases.iter().any(|release| !release.version.pre.is_empty()),
                doing: now.doing.get(id).copied(),
                stuck: now.stuck.get(id).cloned(),
            });
        }
        shelf
    }
}
