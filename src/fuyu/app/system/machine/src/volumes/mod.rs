mod service;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

use std::sync::Arc;

use app_system_base::{
    Result,
    contract::Out,
    flow::{Flow, hold},
    subscription::Subscription,
};
use fuyu_system_machine::volumes::Volume;

pub use service::VolumesService;

pub type Report = Box<dyn Fn() + Send + Sync>;

pub trait Bays: Send + Sync {
    fn external(&self) -> Result<Vec<Volume>>;
    fn watch(&self, report: Report) -> Result<Subscription>;
    fn eject(&self, root: &str) -> Result<()>;
}

pub fn watch(bays: Arc<dyn Bays>, out: Out<()>) -> Flow {
    hold(move || bays.watch(Box::new(move || drop(out.send(&())))))
}
