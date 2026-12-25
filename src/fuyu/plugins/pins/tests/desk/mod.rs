#![allow(dead_code)]

use std::sync::Arc;

use fuyu_plugin::api::{Contract, Inbound, raw};
use fuyu_plugin::fake::Fake;
use fuyu_system_base::blob::{BlobV1, FakeBlob};
use fuyu_system_capture::pin_window::{FakePinWindows, PinEvent, PinWindowV1};
use fuyu_system_capture::screen::Point;
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_image::image::{FakeImage, ImageV1};
use fuyu_system_image::ocr::{FakeOcr, OcrV1};
use fuyu_system_input::clipboard::{ClipboardV1, FakeClipboard};
use pins::Pins;
use serde_json::{Value, json};

use fuyu_contracts_capture::actions::{FakeScreenshotActions, ScreenshotActionsV1};
use fuyu_contracts_capture::pins::PinsV1;
use fuyu_contracts_capture::screenshots::{FakeScreenshots, ScreenshotsV1};
use fuyu_system_capture::screen::{FakeScreen, ScreenV1};

pub const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\n";

const CARGO: &str = include_str!("../../Cargo.toml");

#[derive(Default)]
pub struct Desk {
    pub windows: Arc<FakePinWindows>,
    pub image: Arc<FakeImage>,
    pub ocr: Arc<FakeOcr>,
    pub clipboard: Arc<FakeClipboard>,
    pub fs: Arc<FakeFs>,
    pub blob: Arc<FakeBlob>,
    pub screen: Arc<FakeScreen>,
    pub buttons: Arc<FakeScreenshotActions>,
    pub shots: Arc<FakeScreenshots>,
}

impl Desk {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn fake(&self) -> Fake<Pins> {
        Fake::<Pins>::new()
            .manifest(CARGO)
            .serve::<PinWindowV1>(self.windows.clone())
            .serve::<ImageV1>(self.image.clone())
            .serve::<OcrV1>(self.ocr.clone())
            .serve::<ClipboardV1>(self.clipboard.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<BlobV1>(self.blob.clone())
            .serve::<ScreenV1>(self.screen.clone())
            .serve::<ScreenshotActionsV1>(self.buttons.clone())
            .serve::<ScreenshotsV1>(self.shots.clone())
    }

    pub fn start(&self) -> Fake<Pins> {
        self.fake().start()
    }

    pub fn with_state(&self, state: Value) -> Fake<Pins> {
        self.fake().state(state).start()
    }

    pub fn file(&self, name: &str) {
        self.fs.put(&format!("data/test-plugin/{name}"), PICTURE);
    }

    pub fn has(&self, name: &str) -> bool {
        self.fs.file(&format!("data/test-plugin/{name}")).is_some()
    }

    pub fn pin(&self, fake: &mut Fake<Pins>, path: &str, at: Option<Point>) {
        let body = raw(&json!({ "path": path, "at": at })).expect("pin");
        fake.send(Inbound::Call {
            id: 9_000,
            service: PinsV1::NAME.to_owned(),
            method: "pin".to_owned(),
            body,
            caller: vec!["@fuyu/screenshot".to_owned()],
        });
    }

    pub fn choose(&self, fake: &mut Fake<Pins>, id: &str, entry: &str) {
        let chosen = PinEvent::Chosen { id: id.to_owned(), entry: entry.to_owned() };
        fake.emit(PinWindowV1::events(), &chosen);
    }
}
