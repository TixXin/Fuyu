use std::collections::BTreeMap;

use fuyu_contracts_island::{Open, Stay};
use fuyu_plugin::service;
use fuyu_system_base::blob::{Id, Lend};
use fuyu_system_base::timer::Wait;
use fuyu_system_data::fs::{Contents, Read};
use fuyu_system_desktop::windows::Window;
use fuyu_system_legacy::{Home, Settings, Wanted};
use fuyu_system_sound::media_session::{Artwork, Press, Seek, Sounding, Target};
use serde_json::Value;

service! {
    pub trait MediaSession as SessionCalls = "media-session/v1" {
        async fn sounding(()) -> Vec<Sounding>;
        async fn artwork(Target) -> Option<Artwork>;
        async fn play_pause(Target) -> ();
        async fn next(Target) -> ();
        async fn previous(Target) -> ();
        async fn seek(Seek) -> ();
        async fn press(Press) -> ();
    }
}

service! {
    pub trait Windows as WindowCalls = "windows/v1" {
        async fn list(()) -> Vec<Window>;
        async fn front(()) -> Option<Window>;
    }
}

service! {
    pub trait Blob as BlobCalls = "blob/v1" {
        async fn release(Id) -> bool;
        async fn lend(Lend) -> ();
    }
}

service! {
    pub trait Timer as TimerCalls = "timer/v1" {
        async fn wait(Wait) -> (), within 3600;
    }
}

service! {
    pub trait Island as IslandCalls = "island/v1" {
        async fn open(Open) -> ();
        async fn stay(Stay) -> ();
    }
}

service! {
    pub trait Files as FileCalls = "fs/v1" {
        async fn read(Read) -> Contents;
    }
}

service! {
    pub trait Before as BeforeCalls = "legacy/v1" {
        async fn home(()) -> Home;
        async fn settings(Wanted) -> Settings;
        async fn adopt_settings(BTreeMap<String, Value>) -> Vec<String>;
    }
}
