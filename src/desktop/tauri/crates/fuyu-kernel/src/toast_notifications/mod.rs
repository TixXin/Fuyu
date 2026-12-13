pub mod cache;
pub mod router;

#[cfg(test)]
mod tests;

pub use cache::{AppInfoCache, ToastApp};
pub use router::{
    matches_any, ticks_to_unix_ms, Dispatcher, ForegroundCallback, PollBatch, PollCallback,
    Subscription, ToastItem, ToastMatcher, ToastPoll,
};
