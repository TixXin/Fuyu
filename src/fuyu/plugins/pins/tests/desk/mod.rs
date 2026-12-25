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

fn serve<C: Contract>(fake: Fake<Pins>, without: &str, api: Arc<C::Api>) -> Fake<Pins> {
    if C::NAME == without { fake } else { fake.serve::<C>(api) }
}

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
        self.without("")
    }

    pub fn without(&self, name: &str) -> Fake<Pins> {
        let mut fake = Fake::<Pins>::new().manifest(CARGO);
        fake = serve::<PinWindowV1>(fake, name, self.windows.clone());
        fake = serve::<ImageV1>(fake, name, self.image.clone());
        fake = serve::<OcrV1>(fake, name, self.ocr.clone());
        fake = serve::<ClipboardV1>(fake, name, self.clipboard.clone());
        fake = serve::<FsV1>(fake, name, self.fs.clone());
        fake = serve::<BlobV1>(fake, name, self.blob.clone());
        fake = serve::<ScreenV1>(fake, name, self.screen.clone());
        fake = serve::<ScreenshotActionsV1>(fake, name, self.buttons.clone());
        fake = serve::<ScreenshotsV1>(fake, name, self.shots.clone());
        fake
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
