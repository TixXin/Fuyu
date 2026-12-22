pub mod download;
pub mod node;
pub mod node_trust;
pub mod patience;
mod registry;
pub mod rpc;
pub mod runtime;
pub mod serve;
pub mod supervisor;
pub mod ts;
mod unpack;

pub use download::{import_node_archive, installed_node, prepare_node, ArchiveKind, Attempt, DownloadError, FailureCause, ImportError, NodeArchive, NodeDownload, Progress};
pub use node::{find_node, FoundNode, NodeSearch, NodeVersion, TriedNode, Unusable, MINIMUM_NODE};
pub use plugin_base_macros::host_service;
pub use patience::overloaded;
pub use registry::{__private, duplicates, registrations, Registration, ServiceFailure};
pub use rpc::{Rpc, RpcError, PROTOCOL};
pub use runtime::{node_for_host, official_download, ChosenNode, NodeFailure, NodeSource, NODE_RELEASE};
pub use serve::{Answer, Call, LocalFuture, Serve, ServeError};
pub use supervisor::{Containment, Event, HostSpec, HostState, NoContainment, Supervisor, Timing};

#[cfg(doctest)]
#[doc = include_str!("../tests/app_handle.md")]
pub struct AppHandleIsRefused;
