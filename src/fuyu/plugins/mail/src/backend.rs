use std::sync::Arc;
#[cfg(not(target_family = "wasm"))]
use std::{
    cell::RefCell,
    sync::{Mutex, PoisonError},
};

use fuyu_plugin::Movable;
use serde::{Deserialize, Serialize};

use crate::health::{ConnectionAttempt, MailError};
use crate::imap::{AttachmentMeta, FetchFragment, InlinePartSpec, RawUidSummary};

#[derive(Debug, Clone)]
pub struct AccountEndpoint {
    pub email: String,
    pub imap_server: String,
    pub secret: String,
    pub proxy: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SyncRequest {
    pub endpoint: AccountEndpoint,
    pub cached_uid_validity: Option<u32>,
    pub cached_uids: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackendSyncReply {
    pub capabilities: Vec<String>,
    pub id_reply_lines: Vec<String>,
    pub uid_validity: u32,
    pub all_uids: Vec<u32>,
    pub unseen_count: u32,
    pub fetched: Vec<RawUidSummary>,
    pub idle_rejected: bool,
    pub changed_during_sync: bool,
}

#[derive(Debug, Clone)]
pub struct BodyRequest {
    pub endpoint: AccountEndpoint,
    pub uid_validity: u32,
    pub uid: u32,
}

#[derive(Debug, Clone)]
pub struct BackendBodyReply {
    pub bodystructure: Option<String>,
    pub body_blob_id: Option<u64>,
    pub is_html: bool,
    pub transfer_encoding: String,
    pub fragments: Vec<FetchFragment>,
    pub inline_specs: Vec<InlinePartSpec>,
    pub inline_blobs: Vec<(String, String, u64)>,
    pub attachments: Vec<AttachmentMeta>,
}

#[derive(Debug, Clone)]
pub struct InlineRequest {
    pub endpoint: AccountEndpoint,
    pub uid_validity: u32,
    pub uid: u32,
    pub part: String,
}

#[derive(Debug, Clone)]
pub struct AttachmentRequest {
    pub endpoint: AccountEndpoint,
    pub uid_validity: u32,
    pub uid: u32,
    pub part: String,
}

#[derive(Debug, Clone)]
pub struct ReplyHeadersRequest {
    pub endpoint: AccountEndpoint,
    pub uid_validity: u32,
    pub uid: u32,
    pub is_multipart: bool,
}

#[derive(Debug, Clone)]
pub struct MarkSeenRequest {
    pub endpoint: AccountEndpoint,
    pub uid_validity: u32,
    pub uid: u32,
}

#[derive(Debug, Clone)]
pub struct SearchUnseenRequest {
    pub endpoint: AccountEndpoint,
    pub uid_validity: u32,
}

#[derive(Debug, Clone)]
pub struct StoreSeenBatchRequest {
    pub endpoint: AccountEndpoint,
    pub uid_validity: u32,
    pub uids: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct SmtpSendRequest {
    pub endpoint: AccountEndpoint,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub from: String,
    pub recipients: Vec<String>,
    pub rfc822: String,
}

#[derive(Debug, Clone)]
pub enum BackendFailure {
    Classified(MailError),
    Raw {
        step: String,
        message: String,
        via_proxy: bool,
    },
    Attempts(Vec<ConnectionAttempt>),
}

pub trait MailBackend: Movable + Sync {
    fn sync(&self, req: SyncRequest) -> Result<BackendSyncReply, BackendFailure>;
    fn fetch_body(&self, req: BodyRequest) -> Result<BackendBodyReply, BackendFailure>;
    fn fetch_inline(&self, req: InlineRequest) -> Result<(String, u64), BackendFailure>;
    fn fetch_attachment(&self, req: AttachmentRequest) -> Result<u64, BackendFailure>;
    fn fetch_reply_headers(&self, req: ReplyHeadersRequest) -> Result<String, BackendFailure>;
    fn mark_seen(&self, req: MarkSeenRequest) -> Result<(), BackendFailure>;
    fn search_unseen(&self, req: SearchUnseenRequest) -> Result<Vec<u32>, BackendFailure>;
    fn store_seen_batch(&self, req: StoreSeenBatchRequest) -> Result<(), BackendFailure>;
    fn send_smtp(&self, req: SmtpSendRequest) -> Result<(), BackendFailure>;
}

#[cfg(not(target_family = "wasm"))]
thread_local! {
    static TEST_BACKEND: RefCell<Option<Arc<dyn MailBackend>>> = const { RefCell::new(None) };
}

#[cfg(not(target_family = "wasm"))]
pub struct TestBackendGuard;

#[cfg(not(target_family = "wasm"))]
impl Drop for TestBackendGuard {
    fn drop(&mut self) {
        TEST_BACKEND.with(|cell| *cell.borrow_mut() = None);
    }
}

#[cfg(not(target_family = "wasm"))]
pub fn use_for_test(backend: Arc<dyn MailBackend>) -> TestBackendGuard {
    TEST_BACKEND.with(|cell| *cell.borrow_mut() = Some(backend));
    TestBackendGuard
}

#[cfg(not(target_family = "wasm"))]
#[derive(Clone)]
pub struct BackendSlot(Arc<Mutex<Option<Arc<dyn MailBackend>>>>);

#[cfg(not(target_family = "wasm"))]
impl Default for BackendSlot {
    fn default() -> Self {
        let initial = TEST_BACKEND.with(|cell| cell.borrow().clone());
        Self(Arc::new(Mutex::new(initial)))
    }
}

#[cfg(not(target_family = "wasm"))]
impl BackendSlot {
    pub fn set(&self, backend: Option<Arc<dyn MailBackend>>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = backend;
    }

    pub fn get(&self) -> Option<Arc<dyn MailBackend>> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .or_else(|| TEST_BACKEND.with(|cell| cell.borrow().clone()))
    }
}

#[cfg(target_family = "wasm")]
#[derive(Clone, Default)]
pub struct BackendSlot;

#[cfg(target_family = "wasm")]
impl BackendSlot {
    pub fn get(&self) -> Option<Arc<dyn MailBackend>> {
        None
    }
}
