mod borrowed;
mod card;
mod crew;
mod desk;
mod files;
mod harness;
mod headline;
mod hook;
pub mod hookfile;
mod host;
mod learn;
mod map;
mod mask;
mod old;
pub mod record;
mod report;
mod scan;
mod sessions;
mod state;
mod toml_lines;
mod toml_tree;
mod transcript;
mod upkeep;

pub use card::{Verdict, like_claude};
pub use crew::{named, overall, there};
pub use desk::{Act, Desk, Place};
pub use toml_tree::toml_table;
pub use files::{CHANGED, Found, RETRIES, SET_ASIDE, config_file, edit, read, set_aside, undo};
pub use harness::{Desktop, Harness, Helper, HookContext, Known, Uninstall};
pub use hook::{Body, renamed};

/// Text from an agent, made safe to show.
pub mod text {
    pub use crate::headline::headline;
    pub use crate::hook::{closing, cut, first_line, folder_name, gist, plain, replaces, root_of, shown, tool_text, typed};
}
pub use scan::{Chat, Recorded, Stamp, TAIL, base_name, files, folders, head, lines, look, said, tail, timestamp, tool_line};
pub use toml_lines::{Quote, heading};
pub use transcript::{CHUNK, Records, RecordsV1, page};
