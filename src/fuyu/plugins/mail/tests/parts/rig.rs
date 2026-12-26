use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_contracts_messages::{Message, Messages, MessagesV1, Post, Source, Which};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::{Failure, Point, Surface};
use fuyu_system_base::blob::{BlobV1, FakeBlob};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_input::clipboard::{ClipboardV1, FakeClipboard};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::power::{FakePower, PowerV1};
use fuyu_system_machine::secrets::{FakeSecrets, SecretsV1};
use fuyu_system_net::charset::{CharsetV1, FakeCharset};
use fuyu_system_net::net::{FakeNet, NetV1};
use fuyu_system_net::tls::{FakeTls, TlsV1};
use serde_json::Value;

use mail::address::account_key;
use mail::backend::{
    AttachmentRequest, BackendBodyReply, BackendFailure, BackendSyncReply, BodyRequest,
    InlineRequest, MailBackend, MarkSeenRequest, ReplyHeadersRequest, SearchUnseenRequest,
    SmtpSendRequest, StoreSeenBatchRequest, SyncRequest, TestBackendGuard, use_for_test,
};
use mail::imap::RawUidSummary;
use mail::{ACCOUNTS_PAGE, HEALTH_BANNER, Mail, NEW_BANNER, ONBOARDING_STEP, PAGE, UNREAD_TRAIL};

pub const MANIFEST: &str = include_str!("../../Cargo.toml");
pub const TEST_PLUGIN: &str = "test-plugin";

pub fn page_surface() -> Surface {
    Surface::page(PAGE)
}

pub fn settings_surface() -> Surface {
    Surface::new(Point::Settings, ACCOUNTS_PAGE)
}

pub fn onboarding_surface() -> Surface {
    Surface::new(Point::Onboarding, ONBOARDING_STEP)
}

pub fn trail_surface() -> Surface {
    Surface::new(Point::Collapsed, UNREAD_TRAIL)
}

pub fn new_banner_surface() -> Surface {
    Surface::new(Point::Banner, NEW_BANNER)
}

pub fn health_banner_surface() -> Surface {
    Surface::new(Point::Banner, HEALTH_BANNER)
}

pub fn make_sync_reply(
    uid_validity: u32,
    unseen_count: u32,
    entries: Vec<(u32, bool, &str, &str)>,
) -> BackendSyncReply {
    let all_uids: Vec<u32> = entries.iter().map(|e| e.0).collect();
    let fetched = entries
        .into_iter()
        .map(|(uid, seen, from, subject)| RawUidSummary {
            uid,
            seen,
            internal_date_ms: Some(1_800_000_000_000),
            raw_headers: Some(format!(
                "From: {from}\r\nSubject: {subject}\r\nMessage-ID: <m{uid}@example.com>\r\n\r\n"
            )),
        })
        .collect();
    BackendSyncReply {
        capabilities: vec!["IMAP4rev1".into(), "IDLE".into(), "ID".into()],
        id_reply_lines: vec![
            "* ID (\"name\" \"Server\" \"version\" \"1.0\")".into(),
            "A1 OK ID completed".into(),
        ],
        uid_validity,
        all_uids,
        unseen_count,
        fetched,
        idle_rejected: false,
        changed_during_sync: false,
    }
}

#[derive(Default)]
pub struct FakeMessages {
    posts: Mutex<Vec<Post>>,
}

impl FakeMessages {
    pub fn posts(&self) -> Vec<Post> {
        self.posts.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl Messages for FakeMessages {
    fn sources(&self, _: Caller, _: ()) -> BoxFuture<'_, Result<Vec<Source>, Failure>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn recent(&self, _: Caller, _: Which) -> BoxFuture<'_, Result<Vec<Message>, Failure>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn seen(&self, _: Caller, _: Which) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Ok(()) })
    }

    fn clear(&self, _: Caller, _: Which) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async { Ok(()) })
    }

    fn post(&self, _: Caller, post: Post) -> BoxFuture<'_, Result<(), Failure>> {
        self.posts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(post);
        Box::pin(async { Ok(()) })
    }
}

type SyncOutcome = Result<BackendSyncReply, BackendFailure>;
type BodyOutcome = Result<BackendBodyReply, BackendFailure>;
type InlineOutcome = Result<(String, u64), BackendFailure>;
type PartKey = (String, u32, String);

#[derive(Default)]
struct ServerState {
    expected_secrets: BTreeMap<String, String>,
    sync_default: BTreeMap<String, SyncOutcome>,
    sync_queue: BTreeMap<String, VecDeque<SyncOutcome>>,
    bodies: BTreeMap<(String, u32), BodyOutcome>,
    inlines: BTreeMap<PartKey, InlineOutcome>,
    attachments: BTreeMap<PartKey, Result<u64, BackendFailure>>,
    reply_headers: BTreeMap<(String, u32), Result<String, BackendFailure>>,
    unseen_uids: BTreeMap<String, Vec<u32>>,
    send_results: BTreeMap<String, Result<(), BackendFailure>>,
    sync_requests: Vec<SyncRequest>,
    marked_single: Vec<(String, u32)>,
    marked_batches: Vec<(String, Vec<u32>)>,
    sent_mails: Vec<SmtpSendRequest>,
}

#[derive(Default)]
pub struct MockServer {
    state: Mutex<ServerState>,
}

impl MockServer {
    pub fn expect_secret(&self, email: &str, secret: &str) {
        self.lock()
            .expected_secrets
            .insert(email.to_ascii_lowercase(), secret.to_owned());
    }

    pub fn set_sync(&self, email: &str, result: Result<BackendSyncReply, BackendFailure>) {
        let key = email.to_ascii_lowercase();
        let mut s = self.lock();
        s.sync_queue.remove(&key);
        s.sync_default.insert(key, result);
    }

    pub fn push_sync(&self, email: &str, result: Result<BackendSyncReply, BackendFailure>) {
        self.lock()
            .sync_queue
            .entry(email.to_ascii_lowercase())
            .or_default()
            .push_back(result);
    }

    pub fn set_body(
        &self,
        email: &str,
        uid: u32,
        result: Result<BackendBodyReply, BackendFailure>,
    ) {
        self.lock()
            .bodies
            .insert((email.to_ascii_lowercase(), uid), result);
    }

    pub fn set_inline(
        &self,
        email: &str,
        uid: u32,
        part: &str,
        result: Result<(String, u64), BackendFailure>,
    ) {
        self.lock()
            .inlines
            .insert((email.to_ascii_lowercase(), uid, part.to_owned()), result);
    }

    pub fn set_attachment(
        &self,
        email: &str,
        uid: u32,
        part: &str,
        result: Result<u64, BackendFailure>,
    ) {
        self.lock().attachments.insert(
            (email.to_ascii_lowercase(), uid, part.to_owned()),
            result,
        );
    }

    pub fn set_reply_headers(
        &self,
        email: &str,
        uid: u32,
        result: Result<String, BackendFailure>,
    ) {
        self.lock()
            .reply_headers
            .insert((email.to_ascii_lowercase(), uid), result);
    }

    pub fn set_unseen_uids(&self, email: &str, uids: Vec<u32>) {
        self.lock()
            .unseen_uids
            .insert(email.to_ascii_lowercase(), uids);
    }

    pub fn set_send_result(&self, email: &str, result: Result<(), BackendFailure>) {
        self.lock()
            .send_results
            .insert(email.to_ascii_lowercase(), result);
    }

    pub fn sync_requests(&self) -> Vec<SyncRequest> {
        self.lock().sync_requests.clone()
    }

    pub fn marked_single(&self) -> Vec<(String, u32)> {
        self.lock().marked_single.clone()
    }

    pub fn marked_batches(&self) -> Vec<(String, Vec<u32>)> {
        self.lock().marked_batches.clone()
    }

    pub fn sent_mails(&self) -> Vec<SmtpSendRequest> {
        self.lock().sent_mails.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ServerState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn verify_secret(&self, email: &str, given: &str) -> Result<(), BackendFailure> {
        let s = self.lock();
        if let Some(expected) = s.expected_secrets.get(&email.to_ascii_lowercase())
            && expected != given
        {
            return Err(BackendFailure::Raw {
                step: "IMAP LOGIN".into(),
                message: "A1 NO [AUTHENTICATIONFAILED] Invalid credentials".into(),
                via_proxy: false,
            });
        }
        Ok(())
    }
}

impl MailBackend for MockServer {
    fn sync(&self, req: SyncRequest) -> Result<BackendSyncReply, BackendFailure> {
        let key = req.endpoint.email.to_ascii_lowercase();
        self.lock().sync_requests.push(req.clone());
        self.verify_secret(&key, &req.endpoint.secret)?;
        let mut s = self.lock();
        if let Some(q) = s.sync_queue.get_mut(&key)
            && let Some(next) = q.pop_front()
        {
            return next;
        }
        s.sync_default.get(&key).cloned().unwrap_or_else(|| {
            Ok(make_sync_reply(1, 0, Vec::new()))
        })
    }

    fn fetch_body(&self, req: BodyRequest) -> Result<BackendBodyReply, BackendFailure> {
        let key = req.endpoint.email.to_ascii_lowercase();
        self.verify_secret(&key, &req.endpoint.secret)?;
        self.lock()
            .bodies
            .get(&(key, req.uid))
            .cloned()
            .unwrap_or_else(|| {
                Err(BackendFailure::Classified(mail::health::MailError::key(
                    "error.removed",
                )))
            })
    }

    fn fetch_inline(&self, req: InlineRequest) -> Result<(String, u64), BackendFailure> {
        let key = req.endpoint.email.to_ascii_lowercase();
        self.verify_secret(&key, &req.endpoint.secret)?;
        self.lock()
            .inlines
            .get(&(key, req.uid, req.part))
            .cloned()
            .unwrap_or_else(|| {
                Err(BackendFailure::Classified(mail::health::MailError::key(
                    "error.removed",
                )))
            })
    }

    fn fetch_attachment(&self, req: AttachmentRequest) -> Result<u64, BackendFailure> {
        let key = req.endpoint.email.to_ascii_lowercase();
        self.verify_secret(&key, &req.endpoint.secret)?;
        self.lock()
            .attachments
            .get(&(key, req.uid, req.part))
            .cloned()
            .unwrap_or_else(|| {
                Err(BackendFailure::Classified(mail::health::MailError::key(
                    "error.noAttachment",
                )))
            })
    }

    fn fetch_reply_headers(&self, req: ReplyHeadersRequest) -> Result<String, BackendFailure> {
        let key = req.endpoint.email.to_ascii_lowercase();
        self.verify_secret(&key, &req.endpoint.secret)?;
        self.lock()
            .reply_headers
            .get(&(key, req.uid))
            .cloned()
            .unwrap_or_else(|| {
                Err(BackendFailure::Classified(mail::health::MailError::key(
                    "error.removed",
                )))
            })
    }

    fn mark_seen(&self, req: MarkSeenRequest) -> Result<(), BackendFailure> {
        let key = req.endpoint.email.to_ascii_lowercase();
        self.verify_secret(&key, &req.endpoint.secret)?;
        self.lock().marked_single.push((key, req.uid));
        Ok(())
    }

    fn search_unseen(&self, req: SearchUnseenRequest) -> Result<Vec<u32>, BackendFailure> {
        let key = req.endpoint.email.to_ascii_lowercase();
        self.verify_secret(&key, &req.endpoint.secret)?;
        Ok(self
            .lock()
            .unseen_uids
            .get(&key)
            .cloned()
            .unwrap_or_default())
    }

    fn store_seen_batch(&self, req: StoreSeenBatchRequest) -> Result<(), BackendFailure> {
        let key = req.endpoint.email.to_ascii_lowercase();
        self.verify_secret(&key, &req.endpoint.secret)?;
        self.lock().marked_batches.push((key, req.uids));
        Ok(())
    }

    fn send_smtp(&self, req: SmtpSendRequest) -> Result<(), BackendFailure> {
        let key = req.endpoint.email.to_ascii_lowercase();
        self.verify_secret(&key, &req.endpoint.secret)?;
        let res = self
            .lock()
            .send_results
            .get(&key)
            .cloned()
            .unwrap_or(Ok(()));
        res?;
        self.lock().sent_mails.push(req);
        Ok(())
    }
}

pub struct RigBuilder {
    locale: String,
    settings: BTreeMap<String, Value>,
    state: Option<Value>,
    with_messages: bool,
    made_up: bool,
    pub charset: Arc<FakeCharset>,
    pub tls: Arc<FakeTls>,
    pub server: Arc<MockServer>,
    pub blob: Arc<FakeBlob>,
    pub clipboard: Arc<FakeClipboard>,
    pub fs: Arc<FakeFs>,
    pub island: Arc<FakeIsland>,
    pub legacy: Arc<FakeLegacy>,
    pub net: Arc<FakeNet>,
    pub power: Arc<FakePower>,
    pub secrets: Arc<FakeSecrets>,
    pub shell: Arc<FakeShellIntegration>,
    pub timer: Arc<FakeTimer>,
}

impl Default for RigBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl RigBuilder {
    pub fn new() -> Self {
        let fs = Arc::new(FakeFs::default());
        fs.set_known(KnownDirs {
            downloads: Some("C:/Users/test/Downloads".to_owned()),
            ..KnownDirs::default()
        });
        let blob = Arc::new(FakeBlob::default());
        Self {
            locale: "zh-CN".to_owned(),
            settings: BTreeMap::new(),
            state: None,
            with_messages: true,
            made_up: true,
            charset: Arc::new(FakeCharset::default()),
            tls: Arc::new(FakeTls::keeping(blob.clone())),
            server: Arc::new(MockServer::default()),
            blob,
            clipboard: Arc::new(FakeClipboard::default()),
            fs,
            island: Arc::new(FakeIsland::default()),
            legacy: Arc::new(FakeLegacy::default()),
            net: Arc::new(FakeNet::default()),
            power: Arc::new(FakePower::default()),
            secrets: Arc::new(FakeSecrets::default()),
            shell: Arc::new(FakeShellIntegration::default()),
            timer: Arc::new(FakeTimer::default()),
        }
    }

    pub fn locale(mut self, locale: &str) -> Self {
        self.locale = locale.to_owned();
        self
    }

    pub fn setting(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.settings.insert(key.to_owned(), value.into());
        self
    }

    pub fn state(mut self, state: Value) -> Self {
        self.state = Some(state);
        self
    }

    pub fn over_the_wire(mut self, charset: FakeCharset) -> Self {
        self.made_up = false;
        self.charset = Arc::new(charset);
        self
    }

    pub fn without_messages(mut self) -> Self {
        self.with_messages = false;
        self
    }

    pub fn put_account_secret(&self, email: &str, secret: &str) {
        self.secrets
            .put(TEST_PLUGIN, &account_key(email), secret);
        self.server.expect_secret(email, secret);
    }

    pub fn put_blob(&self, bytes: Vec<u8>) -> u64 {
        self.blob.put(TEST_PLUGIN, bytes)
    }

    pub fn build(self) -> Rig {
        let server = Arc::clone(&self.server) as Arc<dyn MailBackend>;
        let guard = self.made_up.then(|| use_for_test(server));
        let messages = self.with_messages.then(|| Arc::new(FakeMessages::default()));

        let mut fake = Fake::<Mail>::new()
            .manifest(MANIFEST)
            .locale(&self.locale)
            .serve::<BlobV1>(self.blob.clone())
            .serve::<CharsetV1>(self.charset.clone())
            .serve::<ClipboardV1>(self.clipboard.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<NetV1>(self.net.clone())
            .serve::<PowerV1>(self.power.clone())
            .serve::<SecretsV1>(self.secrets.clone())
            .serve::<ShellIntegrationV1>(self.shell.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<TlsV1>(self.tls.clone());

        for (k, v) in self.settings {
            fake = fake.setting(&k, v);
        }
        if let Some(ref m) = messages {
            fake = fake.serve::<MessagesV1>(m.clone());
        }
        if let Some(st) = self.state {
            fake = fake.state(st);
        }
        let fake = fake.start();

        Rig {
            _guard: guard,
            fake,
            server: self.server,
            blob: self.blob,
            clipboard: self.clipboard,
            island: self.island,
            legacy: self.legacy,
            messages,
            net: self.net,
            secrets: self.secrets,
            shell: self.shell,
            timer: self.timer,
            tls: self.tls,
        }
    }
}

pub struct Rig {
    pub _guard: Option<TestBackendGuard>,
    pub fake: Fake<Mail>,
    pub server: Arc<MockServer>,
    pub blob: Arc<FakeBlob>,
    pub clipboard: Arc<FakeClipboard>,
    pub island: Arc<FakeIsland>,
    pub legacy: Arc<FakeLegacy>,
    pub messages: Option<Arc<FakeMessages>>,
    pub net: Arc<FakeNet>,
    pub secrets: Arc<FakeSecrets>,
    pub shell: Arc<FakeShellIntegration>,
    pub timer: Arc<FakeTimer>,
    pub tls: Arc<FakeTls>,
}
