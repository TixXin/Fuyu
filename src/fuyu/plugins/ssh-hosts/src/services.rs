use std::collections::BTreeMap;

use fuyu_plugin::service;
use fuyu_system_data::fs::{At, Changed, Contents, KnownDirs, Put, Read, Watch};
use fuyu_system_input::clipboard::Write as ClipWrite;
use fuyu_system_legacy::{Home, Settings, Wanted};
use fuyu_system_machine::process::{
    Entry, Exit, Follow, Info, Keep, Kept, KeptId, Output, Pid, Run, Said, Watch as Ending,
};
use serde_json::Value;

service! {
    pub trait Disk as DiskV1 = "fs/v1" {
        async fn read(Read) -> Contents;
        async fn write(Put) -> ();
        async fn create_dir(At) -> ();
        async fn known_dirs(()) -> KnownDirs;
        event changed(Watch) -> Changed;
    }
}

service! {
    pub trait Runner as RunnerV1 = "process/v1" {
        async fn run(Run) -> Output, within 3600;
        async fn keep(Keep) -> Kept;
        async fn kept(()) -> Vec<Kept>;
        async fn let_go(KeptId) -> bool;
        async fn lines(Follow) -> Vec<Said>;
        async fn list(()) -> Vec<Entry>;
        async fn info(Pid) -> Info;
        event said(Follow) -> Said;
        event exit(Ending) -> Exit;
    }
}

service! {
    pub trait ProxyNet as ProxyNetV1 = "net/v1" {
        async fn proxy_for(String) -> Option<String>;
    }
}

service! {
    pub trait CopyBoard as CopyBoardV1 = "clipboard/v1" {
        async fn write(ClipWrite) -> ();
    }
}

service! {
    pub trait Before as BeforeV1 = "legacy/v1" {
        async fn home(()) -> Home;
        async fn settings(Wanted) -> Settings;
        async fn adopt_settings(BTreeMap<String, Value>) -> Vec<String>;
    }
}
