mod open;
mod osd;
mod service;
mod shell;

pub use open::{Launcher, Target, parse};
pub use osd::{Candidate, Kind, OnShown, Osd, Record};
pub use service::ShellService;
pub use shell::{Schemes, Setup, Shell};

#[cfg(test)]
mod tests;
