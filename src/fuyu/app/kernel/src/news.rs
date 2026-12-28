use std::{
    collections::BTreeMap,
    fmt,
    sync::{Arc, Weak, atomic::Ordering},
};

use fuyu_api::{Edit, Point, Surface};
use serde_json::Value;

use crate::{Kernel, Package, Status};

#[derive(Clone)]
pub struct WidgetOwner(Weak<Package>);

impl WidgetOwner {
    pub fn try_with_current<T>(
        &self,
        kernel: &Kernel,
        plugin: &str,
        widget: &str,
        apply: impl FnOnce() -> T,
    ) -> Option<T> {
        let shared = &kernel.0;
        let _changing = shared.changes.try_read().ok()?;
        let _gate = {
            let book = shared.book.try_lock().ok()?;
            let unit = book.units.get(plugin)?;
            let gate = Arc::clone(&unit.gate.serial).try_lock_owned().ok()?;
            let entry = book.roster.plugins.get(plugin)?;
            let package = book.packages.get(plugin)?;
            let manifest = &package.manifest;
            if shared.closing.load(Ordering::SeqCst)
                || !self.0.ptr_eq(&Arc::downgrade(package))
                || !book.roster.on(plugin)
                || entry.updating.is_some()
                || unit.tx.is_closed()
                || !matches!(*unit.status.try_lock().ok()?, Status::Running | Status::Idle)
                || manifest.id != plugin
                || manifest.version != entry.version
                || manifest.runtime != entry.runtime
                || package.folder != shared.packages().join(&entry.folder)
                || !manifest.points.iter().any(|point| point.kind == Point::Widget && point.id == widget)
            {
                return None;
            }
            gate
        };
        Some(apply())
    }
}

pub struct WidgetPatch {
    pub owner: WidgetOwner,
    pub values: BTreeMap<String, Value>,
}

impl WidgetPatch {
    pub(crate) fn new(package: &Arc<Package>, values: BTreeMap<String, Value>) -> Self {
        Self { owner: WidgetOwner(Arc::downgrade(package)), values }
    }
}

impl fmt::Debug for WidgetPatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WidgetPatch").finish_non_exhaustive()
    }
}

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
    WidgetUpdate { plugin: Arc<str>, instance: String, expected_revision: u64, patch: WidgetPatch },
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
