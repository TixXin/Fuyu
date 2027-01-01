mod ahead;
mod board;
mod caught;
mod cause;
mod chosen;
mod copy;
mod diagnostics;
mod discovery;
mod family;
mod files;
pub mod home;
mod hub;
mod hunt;
mod install;
mod kernel;
mod keys;
mod ledger;
mod limits;
mod mend;
mod names;
mod needed;
mod news;
mod opening;
mod package;
mod paper;
mod plugin_state;
mod preferences;
mod redact;
mod roster;
mod runner;
mod shared;
mod source;
mod store;
mod system;
mod tapes;
mod trail;
mod turn_on;
mod unit;
mod version;
mod within;

#[cfg(test)]
extern crate self as app_kernel;
#[cfg(test)]
#[path = "../tests/fake/mod.rs"]
mod fake;

use std::sync::{Mutex, MutexGuard, PoisonError};

pub use board::{Placed, most};
pub use board::{AnswerOutcome, AnswerTicket};
pub use board::TrailStamp;
pub use cause::{WindowIdentity, WindowSource};
pub use chosen::{Deputies, Hooked};
pub use copy::Launched;
pub use diagnostics::About;
pub use discovery::{Service, ServicePhase};
pub use files::reach_disk;
pub use hunt::{Hunt, Verdict};
pub use install::{Patience, Snapshot};
pub use kernel::settings_patch::{SettingIssue, SettingsError, SettingsSnapshot, paths_fit};
pub use kernel::{Kernel, Listening, Options, Plugin, Which};
pub use keys::{Brought, Listed, same_key};
pub use keys::{KeyError, KeyOutcome, KeySnapshot};
pub use ledger::Ledger;
pub use limits::Limits;
pub use names::{is_plugin_id, is_version};
pub use news::{News, Tells, WindowAt};
pub use news::LiveOrigin;
pub use news::{OpenGuard, OpenTarget};
pub use news::{WidgetOwner, WidgetPatch};
pub use opening::KernelRef;
pub use package::{CODE, MANIFEST, Package, problems};
pub use plugin_state::{PluginRecord, PluginState, PluginStates};
pub use preferences::Preferences;
pub use redact::{redact_sensitive, redacted};
pub use roster::{Holder, Why};
pub use runner::{
    BATCH_LIMIT, Crowded, Ending, Fault, Hears, Launch, Launching, Refusal, Runner, Running,
    supports_runtime,
};
pub use source::{InstallError, Source};
pub use system::{Ctx, Provided};
pub use trail::{Did, Trace, Trail};
pub use turn_on::{SwitchAction, SwitchError, SwitchOutcome, SwitchReason, SwitchSnapshot, SwitchStart};
pub use unit::{DriveSource, DriveWriter, PagePress, Status};

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
