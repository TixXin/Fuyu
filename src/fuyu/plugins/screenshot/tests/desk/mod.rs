#![allow(dead_code)]

pub mod world;

use std::sync::Arc;

use fuyu_contracts_plugins::commands::{CommandsV1, FakeCommands};
use fuyu_plugin::api::{Surface, UserAct};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::Action;
use fuyu_system_base::blob::{BlobV1, FakeBlob};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_capture::pick::{FakeScreenPick, Picked, ScreenPickV1, Shot, What};
use fuyu_system_capture::screen::{Display, FakeScreen, Rect, ScreenV1};
use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
use fuyu_system_desktop::windows::{FakeWindows, WindowsV1};
use fuyu_system_image::image::{FakeImage, ImageV1, Info};
use fuyu_system_image::ocr::{FakeOcr, OcrV1};
use fuyu_system_input::clipboard::{ClipboardV1, FakeClipboard};
use fuyu_system_input::hotkey::{FakeHotkey, HotkeyV1};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use screenshot::{Act, Screenshot};
use serde_json::{Value, json};

pub const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\n";
pub const DAY_MS: u64 = 86_400_000;
pub const NOW: u64 = 1_800_000_000_000;
pub const CARGO: &str = include_str!("../../Cargo.toml");

#[derive(Default)]
pub struct Desk {
    pub pick: Arc<FakeScreenPick>,
    pub screen: Arc<FakeScreen>,
    pub blob: Arc<FakeBlob>,
    pub fs: Arc<FakeFs>,
    pub clipboard: Arc<FakeClipboard>,
    pub image: Arc<FakeImage>,
    pub ocr: Arc<FakeOcr>,
    pub timer: Arc<FakeTimer>,
    pub hotkey: Arc<FakeHotkey>,
    pub shell: Arc<FakeShellIntegration>,
    pub windows: Arc<FakeWindows>,
    pub commands: Arc<FakeCommands>,
    pub legacy: Arc<FakeLegacy>,
}

pub fn area() -> Rect {
    Rect { x: 100, y: 50, width: 640, height: 480 }
}

pub fn display(id: &str, x: i32) -> Display {
    let bounds = Rect { x, y: 0, width: 1920, height: 1080 };
    Display { id: id.to_owned(), bounds, work_area: bounds, scale: 1.0, primary: x == 0 }
}

pub fn page() -> Surface {
    Surface::page("main")
}

pub fn entry(name: &str, at_ms: u64, text: Option<&str>) -> Value {
    json!({ "name": name, "atMs": at_ms, "width": 10, "height": 20, "text": text })
}

pub fn act(fake: &mut Fake<Screenshot>, act: &Act) {
    fake.act(&page(), UserAct { action: Action::of(act), list: None, row: None, value: None });
}

impl Desk {
    pub fn new() -> Self {
        let desk = Self::default();
        desk.pixels(640, 480);
        desk.screen.set_displays(vec![display("1", 0)]);
        desk.fs.set_known(KnownDirs { pictures: Some("C:/Users/test/Pictures".to_owned()), ..KnownDirs::default() });
        desk
    }

    pub fn pixels(&self, width: u32, height: u32) {
        self.image.set_info(Info { width, height, ..Info::default() });
    }

    pub fn fake(&self) -> Fake<Screenshot> {
        self.without_pick().serve::<ScreenPickV1>(self.pick.clone())
    }

    pub fn without_pick(&self) -> Fake<Screenshot> {
        Fake::<Screenshot>::new()
            .manifest(CARGO)
            .at(NOW)
            .serve::<ScreenV1>(self.screen.clone())
            .serve::<BlobV1>(self.blob.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<ClipboardV1>(self.clipboard.clone())
            .serve::<ImageV1>(self.image.clone())
            .serve::<OcrV1>(self.ocr.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<HotkeyV1>(self.hotkey.clone())
            .serve::<ShellIntegrationV1>(self.shell.clone())
            .serve::<WindowsV1>(self.windows.clone())
            .serve::<CommandsV1>(self.commands.clone())
            .serve::<LegacyV1>(self.legacy.clone())
    }

    pub fn start(&self) -> Fake<Screenshot> {
        self.fake().start()
    }

    pub fn shot(&self) -> Shot {
        let blob = self.blob.put("test-plugin", PICTURE.to_vec());
        Shot { blob, area: area(), display: "1".to_owned(), window: None }
    }

    pub fn tell(&self, fake: &mut Fake<Screenshot>, what: What) {
        let session = self.pick.opens().len() as u64;
        fake.emit(ScreenPickV1::picked(), &Picked { session, what });
    }

    pub fn done(&self, fake: &mut Fake<Screenshot>) {
        let shot = self.shot();
        self.tell(fake, What::Done(shot));
    }

    pub fn press(&self, fake: &mut Fake<Screenshot>, button: &str) {
        let shot = self.shot();
        self.tell(fake, What::Button { button: button.to_owned(), shot });
    }

    pub fn saved_paths(&self) -> Vec<String> {
        self.blob.saved().into_iter().map(|save| save.path).collect()
    }
}
