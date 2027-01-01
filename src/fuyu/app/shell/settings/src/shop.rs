pub mod node;
pub mod offer;

use std::collections::HashMap;

use app_kit::{has_icon, icon::IconSource, image::Decoded};
use futures::future::BoxFuture;
use fuyu_api::{PluginRuntime, Words};

use crate::Doing;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stock {
    #[default]
    Never,
    Ready,
    TooOld,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
    Repository,
    Signer,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hitch {
    Offline,
    NotTrusted,
    Behind,
    TooOld,
    Damaged,
    Moved(Moved),
    Withdrawn(String),
    Before(Words, Box<Hitch>),
    Other(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Going {
    Waiting,
    Downloading(f64),
    Installing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub sha256: String,
    pub width: u32,
    pub height: u32,
}

pub type PictureTask = BoxFuture<'static, Option<Decoded>>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PageMemory {
    pub mb: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Because {
    Head,
    Part,
    Needed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mate {
    pub id: String,
    pub title: Words,
    pub size: u64,
    pub publisher: String,
    pub official: bool,
    pub because: Because,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Better {
    pub why: Words,
    pub from: Option<(String, Words)>,
    pub here: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Company {
    pub before: Vec<Mate>,
    pub after: Vec<Mate>,
    pub lacking: Vec<String>,
    pub better: Vec<Better>,
}

impl Company {
    pub fn mates(&self) -> impl Iterator<Item = &Mate> {
        self.before.iter().chain(&self.after)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Good {
    pub runtime: PluginRuntime,
    pub id: String,
    pub title: Words,
    pub summary: Words,
    pub notes: Words,
    pub pictures: Vec<Picture>,
    pub icon: Option<IconSource>,
    pub categories: Vec<String>,
    pub publisher: String,
    pub official: bool,
    pub version: String,
    pub size: u64,
    pub needs: Vec<String>,
    pub part_of: Option<String>,
    pub company: Company,
    pub bundle: Option<(usize, usize)>,
    pub web_window: Option<PageMemory>,
    pub native_page: Option<PageMemory>,
    pub installed: Option<String>,
    pub can_update: bool,
    pub moved: Option<Moved>,
    pub beta: bool,
    pub has_beta: bool,
    pub going: Option<Going>,
    pub hitch: Option<Hitch>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shop {
    pub stock: Stock,
    pub goods: Vec<Good>,
    pub by_itself: bool,
    pub is_checking: bool,
    pub checked: Option<u64>,
    pub hitch: Option<Hitch>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Shifted {
    Nothing,
    Listing,
    Installed(Vec<String>),
}

impl Good {
    fn is_listed_as(&self, other: &Self) -> bool {
        self.id == other.id
            && self.version == other.version
            && self.can_update == other.can_update
            && self.has_beta == other.has_beta
            && self.official == other.official
            && self.runtime == other.runtime
            && self.size == other.size
            && self.publisher == other.publisher
            && self.title == other.title
            && self.summary == other.summary
            && self.pictures == other.pictures
            && self.categories == other.categories
            && self.part_of == other.part_of
            && self.company == other.company
            && self.web_window == other.web_window
            && self.native_page == other.native_page
    }
}

impl Shop {
    pub(crate) fn shifted(&self, now: &Self) -> Shifted {
        let had: HashMap<&str, Option<&str>> = self.goods.iter().map(|good| (good.id.as_str(), good.installed.as_deref())).collect();
        let installed: Vec<_> = now.goods.iter()
            .filter(|good| had.get(good.id.as_str()).copied().flatten() != good.installed.as_deref())
            .map(|good| good.id.clone()).collect();
        if !installed.is_empty() {
            return Shifted::Installed(installed);
        }
        let is_same = self.by_itself == now.by_itself && self.goods.len() == now.goods.len()
            && self.goods.iter().zip(&now.goods).all(|(good, now)| good.is_listed_as(now));
        if is_same { Shifted::Nothing } else { Shifted::Listing }
    }
}

pub trait Seller: Send + Sync + 'static {
    fn shop(&self) -> Shop;

    fn shop_reader(self: std::sync::Arc<Self>) -> Option<offer::ShopReader> {
        None
    }

    fn node_manager(self: std::sync::Arc<Self>) -> Option<std::sync::Arc<dyn node::NodeManager>> {
        None
    }

    fn picture(&self, _plugin: &str, _sha256: &str, _longest: u32) -> PictureTask {
        Box::pin(async { None })
    }

    fn put(&self, plugin: &str, also_moved: bool) -> Doing;

    fn cancel_put(&self, _plugin: &str) {}

    fn fill_up(&self, _plugin: &str) {}

    fn check(&self) -> Doing;

    fn update_by_itself(&self, on: bool) -> Result<(), String>;

    fn take_betas(&self, plugin: &str, on: bool) -> Result<(), String>;

    fn turned_on(&self);
}

pub fn good_icon(icon: &str) -> Option<IconSource> {
    if has_icon(icon) {
        return Some(IconSource::Name(icon.to_owned().into()));
    }
    let drawn = icon.trim_start().starts_with("<svg");
    drawn.then(|| IconSource::Svg(icon.as_bytes().into()))
}
