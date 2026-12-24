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
mod verdict;

#[cfg(windows)]
#[path = "win.rs"]
mod os;
#[cfg(not(windows))]
#[path = "other.rs"]
mod os;

pub use client::{Client, Outcome};
pub use command::{Shell, bash_hook, plain_hook, qwen_hook, statusline_bash_hook};
pub use desk::{Decision, Desk, Event};
pub use endpoint::{Endpoint, home_of_program};
pub use inbox::{drain, store};
pub use message::{Ancestor, MAX_BODY, Request, VERSION, new_id};
pub use os::{ancestors, system_directory};
pub use pending::{Card, Refusal, digest};
pub use verdict::{Verdict, approvable, decision};
