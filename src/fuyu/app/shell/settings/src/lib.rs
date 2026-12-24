mod deputy;
mod page;
mod spec;
mod store;
mod words;

pub use deputy::{Deputy, Hook};
pub use page::{PAGE, SettingsPage, page_entry};
pub use store::{Entry, Store};
pub use words::Word;

#[cfg(test)]
mod tests;
