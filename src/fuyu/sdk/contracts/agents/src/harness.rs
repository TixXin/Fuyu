//! `agents.harness/v1`: how the plugin of an agent hands its sessions over. The AI sessions plugin
//! provides it.
//!
//! Hand them over at start, whenever they change, and again on [`HarnessV1::wanted`].

use fuyu_api::service;

use crate::Session;

/// The service name.
pub const SERVICE: &str = "agents.harness/v1";

service! {
    /// Where the plugin of an agent tells about its sessions.
    pub trait Harness as HarnessV1 = "agents.harness/v1" {
        /// All sessions of the calling plugin. It replaces what that plugin gave before.
        async fn put(Vec<Session>) -> ();
        /// The AI sessions plugin may not have your list: put all your sessions again. Sent when
        /// it starts, and after it dropped the list of a plugin.
        event wanted -> ();
    }
}
