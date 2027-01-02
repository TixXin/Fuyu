#[cfg(target_os = "macos")]
#[path = "apps/mac.rs"]
pub mod apps;
pub mod blob;
pub mod clock;
pub mod confine;
pub mod events;
pub mod files;
pub mod flow;
#[cfg(target_os = "macos")]
#[path = "front/mac.rs"]
pub mod front;
pub mod held;
pub mod ledger;
pub mod main_thread;
pub mod oneshot;
pub mod owned;
pub mod path;
pub mod place;
pub mod poll;
pub mod replace;
pub mod reply;
pub mod store;
pub mod subscription;
pub mod test_dir;
pub mod timer;
pub mod trace;
#[cfg(windows)]
pub mod window;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{OsResultExt, os_error};

pub use fuyu_system_base as contract;
pub use fuyu_system_base::{Code, Error, Result};
