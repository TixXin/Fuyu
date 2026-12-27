use std::collections::BTreeMap;

use fuyu_contracts_island::{Open as Page, Settings, Stay};
use fuyu_contracts_plugins::commands::Plugin;
use fuyu_plugin::service;
use fuyu_system_base::timer::{After, Cancel, Every, Wait};
use fuyu_system_data::fs::{Contents, Read};
use fuyu_system_desktop::apps::{App, Installed, Launch};
use fuyu_system_desktop::windows::{Focus, Window};
use fuyu_system_input::clipboard::Write;
use fuyu_system_integration::notify::{Allowed, Sender};
use fuyu_system_integration::shell::Open;
use fuyu_system_legacy::{Home, Settings as Kept, Wanted};
use fuyu_system_machine::power::Locked;
use fuyu_system_machine::process::{Entry, Output, Run};
use serde_json::Value;

service! {
    pub trait Apps as AppCalls = "apps/v1" {
        async fn front(()) -> Option<App>;
        async fn installed(()) -> Vec<Installed>;
        async fn launch(Launch) -> ();
    }
}

service! {
    pub trait Windows as WindowCalls = "windows/v1" {
        async fn list(()) -> Vec<Window>;
        async fn focus(Focus) -> ();
    }
}

service! {
    pub trait Process as ProcessCalls = "process/v1" {
        async fn list(()) -> Vec<Entry>;
        async fn run(Run) -> Output, within 3600;
    }
}

service! {
    pub trait Shell as ShellCalls = "shell-integration/v1" {
        async fn open(Open) -> ();
    }
}

service! {
    pub trait Clipboard as ClipboardCalls = "clipboard/v1" {
        async fn write(Write) -> ();
    }
}

service! {
    pub trait Notify as NotifyCalls = "notify/v1" {
        async fn ask(()) -> Allowed, within 300;
        async fn senders(()) -> Vec<Sender>;
    }
}

service! {
    pub trait Power as PowerCalls = "power/v1" {
        async fn is_locked(()) -> Locked;
    }
}

service! {
    pub trait Timer as TimerCalls = "timer/v1" {
        async fn after(After) -> ();
        async fn every(Every) -> ();
        async fn cancel(Cancel) -> bool;
        async fn wait(Wait) -> (), within 3600;
    }
}

service! {
    pub trait Island as IslandCalls = "island/v1" {
        async fn open(Page) -> ();
        async fn settings(Settings) -> ();
        async fn stay(Stay) -> ();
    }
}

service! {
    pub trait Commands as CommandCalls = "commands/v1" {
        async fn plugins(()) -> Vec<Plugin>, items;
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
        async fn settings(Wanted) -> Kept;
        async fn adopt_settings(BTreeMap<String, Value>) -> Vec<String>;
    }
}
