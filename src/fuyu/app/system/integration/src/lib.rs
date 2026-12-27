pub mod appearance;
mod associations;
pub mod notify;
mod open;
mod osd;
mod service;
mod shell;

pub use associations::{Declared, Remember};
pub use open::{Folder, Launcher, Target, gather, parse};
pub use osd::{Candidate, Kind, OnShown, Osd, Record};
pub use service::ShellService;
pub use shell::{Setup, Shell};

#[cfg(test)]
mod tests;
