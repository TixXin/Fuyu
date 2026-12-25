#![allow(dead_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::api::{BoxFuture, Caller, Failure, UserAct};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Action, Control, Field};
use fuyu_plugin::{Node, Point, Surface};
use fuyu_system_base::blob::{BlobV1, FakeBlob};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_base::{Content, Error};
use fuyu_system_data::fs::{
    At, Contents, Edit, FakeFs, Fs, FsV1, KnownDirs, Listing, Put, Read, Remove, Rename, Stat,
    Status,
};
use fuyu_system_input::clipboard::{
    Borrow, Borrowed, Clipboard, ClipboardV1, Current, FakeClipboard, Formats, GiveBack, Owner,
    Read as ClipRead, Write as ClipWrite,
};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::secrets::{FakeSecrets, SecretsV1};
use fuyu_system_net::net::{Chunk, FakeNet, Net, NetV1, Request, Validators};
use image_host::model::{ACCESS_KEY_ID, HostConfig, SECRET_ACCESS_KEY};
use image_host::{Act, ImageHost, PAGE};
use serde_json::{Value, json};

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const PLUGIN_TEST_CALLER: &str = "test-plugin";

pub fn surface() -> Surface {
    Surface::new(Point::Settings, PAGE)
}

pub fn head(status: u16) -> Chunk {
    Chunk::Head {
        status,
        url: String::new(),
        headers: Vec::new(),
        not_modified: false,
        validators: Validators::default(),
    }
}

pub fn ok_response() -> Vec<Chunk> {
    vec![head(200), Chunk::End { bytes: 0 }]
}

pub fn xml_error(status: u16, code: &str, extra: &str) -> Vec<Chunk> {
    let body = format!("<Error><Code>{code}</Code><Message>{extra}</Message></Error>");
    let bytes = body.len() as u64;
    vec![head(status), Chunk::Text { text: body }, Chunk::End { bytes }]
}

#[derive(Default)]
pub struct World {
    pub net: Arc<FakeNet>,
    pub secrets: Arc<FakeSecrets>,
    pub fs: Arc<FakeFs>,
    pub blobs: Arc<FakeBlob>,
    pub clipboard: Arc<FakeClipboard>,
    pub timer: Arc<FakeTimer>,
    pub island: Arc<FakeIsland>,
    pub legacy: Arc<FakeLegacy>,
}

impl World {
    pub fn configured() -> Self {
        let world = Self::default();
        world.secrets.put(PLUGIN_TEST_CALLER, ACCESS_KEY_ID, "AKIDEXAMPLE");
        world.secrets.put(PLUGIN_TEST_CALLER, SECRET_ACCESS_KEY, "s3cr3t-key");
        world
    }

    pub fn ready_config() -> HostConfig {
        HostConfig {
            endpoint: "http://127.0.0.1:9000".to_owned(),
            region: "us-east-1".to_owned(),
            bucket: "shots".to_owned(),
            path_style: false,
            prefix: "fuyu/".to_owned(),
            public_base: "https://cdn.example.test/img".to_owned(),
            copy_as: image_host::model::CopyFormat::Markdown,
        }
    }

    pub fn fake(&self) -> Fake<ImageHost> {
        Fake::new()
            .manifest(CARGO)
            .serve::<NetV1>(self.net.clone())
            .serve::<SecretsV1>(self.secrets.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<BlobV1>(self.blobs.clone())
            .serve::<ClipboardV1>(self.clipboard.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<LegacyV1>(self.legacy.clone())
    }

    pub fn start_ready(&self) -> Fake<ImageHost> {
        self.fake()
            .state(json!({ "config": Self::ready_config(), "imported": true }))
            .start()
    }
}

pub fn fields(fake: &mut Fake<ImageHost>) -> Vec<Field> {
    let node = fake.render(&surface());
    let Node::Form(form) = node else {
        panic!("expected form node");
    };
    form.sections.into_iter().flat_map(|section| section.rows).collect()
}

pub fn field(fake: &mut Fake<ImageHost>, key: &str) -> Option<Field> {
    fields(fake).into_iter().find(|field| field.key == key)
}

pub fn status_text(fake: &mut Fake<ImageHost>, key: &str) -> Option<String> {
    field(fake, key).map(|field| match field.control {
        Control::Status { text, .. } => text,
        other => panic!("expected status for {key}, got {other:?}"),
    })
}

pub fn trigger_upload_file(fake: &mut Fake<ImageHost>, path: &str) {
    fake.act(
        &surface(),
        UserAct {
            action: Action::of(&Act::UploadFile(path.to_owned())),
            ..UserAct::default()
        },
    );
}

pub struct FailingNet {
    pub code: &'static str,
    pub message: &'static str,
}

impl Net for FailingNet {
    fn request(
        &self,
        _caller: Caller,
        _request: Request,
        _out: fuyu_plugin::api::Out<Chunk>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        let failure = Failure::new(self.code, self.message);
        Box::pin(async move { Err(failure) })
    }

    fn proxy_for(&self, _caller: Caller, _url: String) -> BoxFuture<'_, Result<Option<String>, Failure>> {
        Box::pin(async move { Ok(None) })
    }
}

pub struct FailingClipboard;

impl Clipboard for FailingClipboard {
    fn read(&self, _caller: Caller, _request: ClipRead) -> BoxFuture<'_, Result<Current, Failure>> {
        Box::pin(async move { Err(Failure::new("failed", "clipboard unavailable")) })
    }

    fn write(&self, _caller: Caller, _request: ClipWrite) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { Err(Failure::new("failed", "clipboard unavailable")) })
    }

    fn formats(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Formats, Failure>> {
        Box::pin(async move { Ok(Formats::default()) })
    }

    fn owner(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Owner, Failure>> {
        Box::pin(async move { Ok(Owner::default()) })
    }

    fn borrow(&self, _caller: Caller, _request: Borrow) -> BoxFuture<'_, Result<Borrowed, Failure>> {
        Box::pin(async move { Err(Failure::new("failed", "clipboard unavailable")) })
    }

    fn give_back(&self, _caller: Caller, _request: GiveBack) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { Ok(()) })
    }
}

pub struct BlobBackedFs {
    pub inner: Arc<FakeFs>,
    pub blobs: Arc<FakeBlob>,
    pub fake_oversize: AtomicBool,
}

impl Fs for BlobBackedFs {
    fn read(&self, caller: Caller, request: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
        if request.blob {
            let path = request.path.clone();
            let owner = caller.plugin().unwrap_or("").to_owned();
            let fake_oversize = self.fake_oversize.load(Ordering::SeqCst);
            let bytes = self.inner.file(&path);
            let blobs = self.blobs.clone();
            return Box::pin(async move {
                let Some(data) = bytes else {
                    return Err(Error::not_found(format!("{path} is not there")).into());
                };
                let size = if fake_oversize {
                    image_host::upload::MAX_UPLOAD_BYTES + 1
                } else {
                    data.len() as u64
                };
                let id = blobs.put(&owner, data);
                Ok(Contents { content: Content::Blob(id), size })
            });
        }
        self.inner.read(caller, request)
    }

    fn write(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.write(caller, request)
    }

    fn edit(&self, caller: Caller, request: Edit) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.edit(caller, request)
    }

    fn undo(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<bool, Failure>> {
        self.inner.undo(caller, request)
    }

    fn append(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.append(caller, request)
    }

    fn list(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<Listing, Failure>> {
        self.inner.list(caller, request)
    }

    fn stat(&self, caller: Caller, request: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> {
        self.inner.stat(caller, request)
    }

    fn create_dir(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.create_dir(caller, request)
    }

    fn rename(&self, caller: Caller, request: Rename) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.rename(caller, request)
    }

    fn remove(&self, caller: Caller, request: Remove) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.remove(caller, request)
    }

    fn trash(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> {
        self.inner.trash(caller, request)
    }

    fn known_dirs(&self, caller: Caller, request: ()) -> BoxFuture<'_, Result<KnownDirs, Failure>> {
        self.inner.known_dirs(caller, request)
    }
}

pub fn clipboard_text(world: &World) -> Option<String> {
    match world.clipboard.content().text {
        Some(fuyu_system_input::clipboard::Data::Inline(text)) => Some(text),
        _ => None,
    }
}

pub fn json_state(config: HostConfig) -> Value {
    json!({ "config": config, "imported": true })
}
