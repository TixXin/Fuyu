//! `agents/v1`: the AI sessions of every agent. The AI sessions plugin provides it.
//!
//! The plugin of an agent does not answer this itself: it hands its sessions over with
//! [`crate::harness::Harness::put`].

use fuyu_api::service;
use serde::{Deserialize, Serialize};

use crate::{Session, jump::Landed};

/// The service name.
pub const SERVICE: &str = "agents/v1";

/// One session, named across agents.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Key {
    /// [`Session::agent`].
    pub agent: String,
    /// [`Session::id`].
    pub id: String,
}

impl Key {
    pub const fn new(agent: String, id: String) -> Self {
        Self { agent, id }
    }
}

service! {
    /// The AI sessions.
    pub trait Agents as AgentsV1 = "agents/v1" {
        /// Every known session, the most recently heard of first, those not
        /// [`Session::listed`] included.
        async fn sessions(()) -> Vec<Session>, items;
        /// Go to the window of a session. An unknown one comes back as nowhere.
        async fn open(Key) -> Landed;
        /// The list of [`Agents::sessions`], again whenever it changes.
        state sessions -> Vec<Session>, items;
    }
}
