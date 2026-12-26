mod rules;
#[cfg(windows)]
pub mod win;

use app_system_base::{Result, subscription::Subscription};
use serde::{Deserialize, Serialize};

#[cfg(windows)]
pub use rules::is_host_process;
pub use rules::record_of;

pub const STATE_FILE: &str = "native-osd-state.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    ClassicNativeHost,
    XamlExplorerIsland,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Candidate {
    pub hwnd: isize,
    pub pid: u32,
    pub process_name: String,
    pub class_name: String,
    pub title: String,
    pub width: i32,
    pub height: i32,
    pub is_topmost: bool,
    pub is_no_activate: bool,
    pub direct_ui_child: Option<isize>,
    pub has_xaml_bridge_child: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub hwnd: isize,
    pub child_hwnd: Option<isize>,
    pub kind: Kind,
    pub class_name: String,
    pub pid: u32,
    pub process_name: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Slip {
    pub active: bool,
    pub records: Vec<Record>,
}

pub type OnShown = Box<dyn Fn(isize) + Send>;

pub trait Osd: Send + Sync {
    fn find(&self) -> Vec<Candidate>;
    fn inspect(&self, hwnd: isize) -> Option<Candidate>;
    fn hide(&self, record: &Record) -> bool;
    fn verify(&self, record: &Record) -> bool;
    fn restore(&self, record: &Record);
    fn restore_orphans(&self);
    fn watch(&self, shown: OnShown) -> Result<Subscription>;
}
