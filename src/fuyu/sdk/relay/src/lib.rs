mod agents;
mod client;
mod command;
mod desk;
mod endpoint;
mod frame;
mod inbox;
mod message;
mod pending;
#[cfg(test)]
mod tests;

#[cfg(windows)]
#[path = "win.rs"]
mod os;
#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod os;
#[cfg(not(any(windows, target_os = "macos")))]
#[path = "other.rs"]
mod os;

pub use agents::{Buttons, Summary};
pub use client::{Client, Outcome};
pub use command::{Shell, bash_hook, plain_hook, qwen_hook, statusline_bash_hook};
pub use desk::{Decision, Desk, Event};
pub use endpoint::{Endpoint, home_of_program};
pub use inbox::{drain, store};
pub use message::{Ancestor, MAX_BODY, Request, VERSION, new_id};
pub use os::{ancestors, git_bash, system_directory};
pub use pending::{Card, Refusal, digest};
