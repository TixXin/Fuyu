use std::collections::BTreeMap;

use fuyu_plugin::api::service;
use fuyu_system_base::timer::{After, At, Cancel};
use fuyu_system_data::{
    db::{Close, Open, Opened, Page, Query},
    fs::{At as Place, Contents, KnownDirs, Listing, Put, Read, Stat, Status},
};
use fuyu_system_input::clipboard::Write;
use fuyu_system_integration::shell::Open as Target;
use fuyu_system_machine::{
    process::{Entry, Output, Run, Which},
    secrets::{Get, List, Names, Remove, Secret, Set},
};
use fuyu_system_net::{
    net::{Chunk, Request},
    sockets::Listener,
};
use serde_json::Value;

service! {
    pub trait Clipboard as ClipboardV1 = "clipboard/v1" {
        async fn write(Write) -> ();
    }
}

service! {
    pub trait Db as DbV1 = "db/v1" {
        async fn open(Open) -> Opened;
        async fn close(Close) -> ();
        stream fn query(Query) -> Page;
    }
}

service! {
    pub trait Fs as FsV1 = "fs/v1" {
        async fn read(Read) -> Contents;
        async fn write(Put) -> ();
        async fn list(Place) -> Listing;
        async fn stat(Stat) -> Vec<Status>;
        async fn create_dir(Place) -> ();
        async fn known_dirs(()) -> KnownDirs;
    }
}

service! {
    pub trait Legacy as LegacyV1 = "legacy/v1" {
        async fn adopt_secrets(()) -> Vec<String>, within 120;
        async fn adopt_settings(BTreeMap<String, Value>) -> Vec<String>;
    }
}

service! {
    pub trait Net as NetV1 = "net/v1" {
        stream fn request(Request) -> Chunk, within 3600;
        async fn proxy_for(String) -> Option<String>;
    }
}

service! {
    pub trait Sockets as SocketsV1 = "sockets/v1" {
        async fn listeners(u16) -> Vec<Listener>;
    }
}

service! {
    pub trait Process as ProcessV1 = "process/v1" {
        async fn run(Run) -> Output, within 3600;
        async fn which(Which) -> Option<String>;
        async fn login_env(()) -> BTreeMap<String, String>;
        async fn list(()) -> Vec<Entry>;
    }
}

service! {
    pub trait Secrets as SecretsV1 = "secrets/v1" {
        async fn get(Get) -> Secret;
        async fn set(Set) -> ();
        async fn remove(Remove) -> ();
        async fn list(List) -> Names;
    }
}

service! {
    pub trait Shell as ShellIntegrationV1 = "shell-integration/v1" {
        async fn open(Target) -> ();
    }
}

service! {
    pub trait Text as TextV1 = "text/v1" {
        async fn toml(String) -> Option<Value>;
    }
}

service! {
    pub trait Timer as TimerV1 = "timer/v1" {
        async fn at(At) -> ();
        async fn after(After) -> ();
        async fn cancel(Cancel) -> bool;
    }
}
