pub mod node;
pub mod offer;

use app_kit::{has_icon, icon::IconSource};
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
    Other(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Going {
    Waiting,
    Downloading(f64),
    Installing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Good {
    pub runtime: PluginRuntime,
    pub id: String,
    pub title: Words,
    pub summary: Words,
    pub notes: Words,
    pub icon: Option<IconSource>,
    pub categories: Vec<String>,
    pub publisher: String,
    pub official: bool,
    pub version: String,
    pub size: u64,
    pub needs: Vec<String>,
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

pub trait Seller: Send + Sync + 'static {
    fn shop(&self) -> Shop;

    fn shop_reader(self: std::sync::Arc<Self>) -> Option<offer::ShopReader> {
        None
    }

    fn node_manager(self: std::sync::Arc<Self>) -> Option<std::sync::Arc<dyn node::NodeManager>> {
        None
    }

    fn put(&self, plugin: &str, also_moved: bool) -> Doing;

    fn cancel_put(&self, _plugin: &str) {}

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
