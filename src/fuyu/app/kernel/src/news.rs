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
    FoldRequested {
        plugin: Option<Arc<str>>,
        by_user: bool,
    },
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
    Live { plugin: Arc<str>, name: String, seq: u64, value: fuyu_api::LiveValue },
    WidgetUpdate { plugin: Arc<str>, instance: String, expected_revision: u64, patch: std::collections::BTreeMap<String, serde_json::Value> },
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
