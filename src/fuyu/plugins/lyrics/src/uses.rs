use std::collections::BTreeMap;

use fuyu_contracts_island::{Open, Settings};
use fuyu_contracts_media::media::{Cover, Seek};
use fuyu_plugin::service;
use fuyu_system_data::fs::{At, Contents, KnownDirs, Listing, Put, Read, Remove};
use fuyu_system_data::text::Texts;
use fuyu_system_legacy::{Home, Wanted};
use fuyu_system_machine::secrets;
use fuyu_system_net::net::{Chunk, Request};
use serde_json::Value;

service! {
    pub trait Media as MediaCalls = "media/v1" {
        async fn seek(Seek) -> ();
        async fn align(Seek) -> ();
        async fn cover(()) -> Option<Cover>;
    }
}

service! {
    pub trait Net as NetCalls = "net/v1" {
        stream fn request(Request) -> Chunk, within 3600;
    }
}

service! {
    pub trait Fs as FileCalls = "fs/v1" {
        async fn read(Read) -> Contents;
        async fn write(Put) -> ();
        async fn append(Put) -> ();
        async fn list(At) -> Listing;
        async fn create_dir(At) -> ();
        async fn remove(Remove) -> ();
        async fn known_dirs(()) -> KnownDirs;
    }
}

service! {
    pub trait Secrets as SecretCalls = "secrets/v1" {
        async fn set(secrets::Set) -> ();
        async fn remove(secrets::Remove) -> ();
        async fn list(secrets::List) -> secrets::Names;
    }
}

service! {
    pub trait Text as TextCalls = "text/v1" {
        async fn simplify(Texts) -> Vec<String>;
    }
}

service! {
    pub trait Island as IslandCalls = "island/v1" {
        async fn open(Open) -> ();
        async fn settings(Settings) -> ();
    }
}

service! {
    pub trait Legacy as LegacyCalls = "legacy/v1" {
        async fn home(()) -> Home;
        async fn settings(Wanted) -> fuyu_system_legacy::Settings;
        async fn adopt_secrets(()) -> Vec<String>, within 120;
        async fn adopt_settings(BTreeMap<String, Value>) -> Vec<String>;
    }
}
