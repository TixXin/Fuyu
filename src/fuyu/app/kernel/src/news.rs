use std::sync::Arc;

use fuyu_api::{Edit, Surface};

use crate::Status;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowAt {
    Pointer,
    Center,
}

#[derive(Debug)]
pub enum News {
    Plugins,
    Commands,
    Open {
        plugin: Arc<str>,
        page: String,
        by_user: bool,
    },
    Fold,
    Settings {
        plugin: Arc<str>,
    },
    OpenWindow {
        plugin: Arc<str>,
        window: String,
        at: Option<WindowAt>,
    },
    CloseWindow {
        plugin: Arc<str>,
        window: String,
    },
    Hold {
        plugin: Arc<str>,
        page: String,
        held: bool,
    },
    Stay {
        plugin: Arc<str>,
        on: bool,
    },
    Status {
        plugin: Arc<str>,
        status: Status,
    },
    Changed {
        plugin: Arc<str>,
        surface: Surface,
        list: Option<String>,
    },
    Placed {
        plugin: Arc<str>,
        surface: Surface,
    },
    Edit {
        plugin: Arc<str>,
        surface: Surface,
        key: String,
        edit: Edit,
    },
    Log {
        plugin: Arc<str>,
        line: String,
    },
    Trouble {
        plugin: Option<Arc<str>>,
        detail: String,
    },
}

pub type Tells = Arc<dyn Fn(News) + Send + Sync>;
