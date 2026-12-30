mod changelog;
mod get;
mod kept;
mod manifest;
mod preflight;
mod resume;
mod signed;
mod swap;

#[cfg(test)]
mod tests;

pub use changelog::{CategoryKind, ChangeCategory, ChangeGroup, ChangeItem, Changelog, Localized};
pub use get::{Channel, Endpoints, Fetch, check, check_again, download};
pub use manifest::Offer;
pub use signed::{check_comment, verify, verify_older};
#[cfg(target_os = "macos")]
pub use kept::copy_tree;
pub use kept::{INSTALLED, PREVIOUS, cancel_handoff, keep_previous, restore};
pub(crate) use preflight::CHECKPOINT;
pub use preflight::{checkpoint, preflight};
pub use resume::{Resume, TurnBack, confirm, pending, resume, safe_to_change, turn_back, waits_to_be_confirmed};
pub use swap::{
    CLOSED, HEALTHY, Outcome, PENDING, Plan, Runs, Seen, Setback, Start, failed_version, finish,
    last_failure, news_of_failure, record_restore,
};
