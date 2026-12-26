use std::collections::BTreeMap;

use fuyu_contracts_island as island;
use fuyu_plugin::api::service;
use fuyu_system_base::blob;
pub use fuyu_system_base::timer::TimerV1;
use fuyu_system_data::fs;
use fuyu_system_desktop::apps;
use fuyu_system_image::image;
use fuyu_system_legacy as legacy;
use fuyu_system_machine::power;
use serde_json::Value;

service! {
    pub trait Fs as FsV1 = "fs/v1" {
        async fn read(fs::Read) -> fs::Contents;
    }
}

service! {
    pub trait Legacy as LegacyV1 = "legacy/v1" {
        async fn home(()) -> legacy::Home;
        async fn settings(legacy::Wanted) -> legacy::Settings;
        async fn adopt_settings(BTreeMap<String, Value>) -> Vec<String>;
    }
}

service! {
    pub trait Pictures as PicturesV1 = "image/v1" {
        async fn icon_of(image::IconOf) -> image::Made;
    }
}

service! {
    pub trait Held as HeldV1 = "blob/v1" {
        async fn release(blob::Id) -> bool;
    }
}

service! {
    pub trait Apps as AppsV1 = "apps/v1" {
        async fn launch(apps::Launch) -> ();
    }
}

service! {
    pub trait Island as IslandV1 = "island/v1" {
        async fn open(island::Open) -> ();
        async fn settings(island::Settings) -> ();
    }
}

service! {
    pub trait Power as PowerV1 = "power/v1" {
        state source -> power::Source;
        event sleep -> ();
        event wake -> ();
    }
}
