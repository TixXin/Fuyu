use std::sync::Arc;

use fuyu_contracts_ai::fake::FakeTranslator;
use fuyu_contracts_ai::translator::{Engine, Engines, Name, Translated, TranslatorV1};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::fake::Fake;
use fuyu_system_base::blob::{BlobV1, FakeBlob};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_capture::pick::{FakeScreenPick, Picked, ScreenPickV1, Shot, What};
use fuyu_system_capture::screen::Rect;
use fuyu_system_desktop::apps::{App, AppsV1, FakeApps};
use fuyu_system_image::ocr::{FakeOcr, OcrV1, Recognized};
use fuyu_system_input::clipboard::{ClipboardV1, Content, Data, FakeClipboard};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use translation::Translation;

const CARGO: &str = include_str!("../../Cargo.toml");
pub const OWN: &str = "test-plugin";

#[derive(Default)]
pub struct Desk {
    pub translator: Arc<FakeTranslator>,
    pub clipboard: Arc<FakeClipboard>,
    pub blob: Arc<FakeBlob>,
    pub ocr: Arc<FakeOcr>,
    pub pick: Arc<FakeScreenPick>,
    pub apps: Arc<FakeApps>,
    pub timer: Arc<FakeTimer>,
    pub island: Arc<FakeIsland>,
    pub legacy: Arc<FakeLegacy>,
}

pub fn engines(ready: bool) -> Engines {
    let name = Name { zh: "深度求索".to_owned(), en: "DeepSeek".to_owned() };
    let engine = Engine { id: "deepseek".to_owned(), name, ready, ..Engine::default() };
    Engines { engines: vec![engine], chosen: "deepseek".to_owned() }
}

pub fn translated(text: &str) -> Translated {
    Translated { text: text.to_owned(), engine: "deepseek".to_owned() }
}

impl Desk {
    pub fn new() -> Self {
        let desk = Self::default();
        desk.translator.set_engines(engines(true));
        desk.front("Code.exe");
        desk
    }

    pub fn without_translator(&self) -> Fake<Translation> {
        self.others().serve::<ScreenPickV1>(self.pick.clone())
    }

    pub fn without_pick(&self) -> Fake<Translation> {
        self.others().serve::<TranslatorV1>(self.translator.clone())
    }

    fn others(&self) -> Fake<Translation> {
        Fake::<Translation>::new()
            .manifest(CARGO)
            .serve::<ClipboardV1>(self.clipboard.clone())
            .serve::<BlobV1>(self.blob.clone())
            .serve::<OcrV1>(self.ocr.clone())
            .serve::<AppsV1>(self.apps.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<LegacyV1>(self.legacy.clone())
    }

    pub fn fake(&self) -> Fake<Translation> {
        self.without_translator().serve::<TranslatorV1>(self.translator.clone())
    }

    pub fn start(&self) -> Fake<Translation> {
        self.fake().start()
    }

    pub fn front(&self, file: &str) {
        let name = file.trim_end_matches(".exe").to_owned();
        self.apps.set_front(Some(App { name, file: file.to_owned(), path: String::new(), own: false }));
    }

    pub fn copy(&self, text: &str) {
        self.clipboard.copy(Content::text(text), false);
    }

    pub fn copy_picture(&self) -> u64 {
        let blob = self.blob.put(OWN, vec![1, 2, 3]);
        self.clipboard.copy(Content { image: Some(Data::Blob(blob)), ..Content::default() }, false);
        blob
    }

    pub fn sees(&self, text: &str) {
        self.ocr.set_text(Recognized { text: text.to_owned(), ..Recognized::default() });
    }

    pub fn asked(&self) -> Vec<(String, String)> {
        self.translator.translated().into_iter().map(|one| (one.direction, one.text)).collect()
    }

    pub fn shoot(&self, fake: &mut Fake<Translation>, session: u64) -> u64 {
        let blob = self.blob.put(OWN, vec![1, 2, 3]);
        let shot = Shot { blob, area: Rect { x: 0, y: 0, width: 9, height: 9 }, display: String::new(), window: None };
        fake.emit(ScreenPickV1::picked(), &Picked { session, what: What::Done(shot) });
        blob
    }

    pub fn holds(&self, id: u64) -> bool {
        use fuyu_system_base::blob::{Blob, Id};
        let owner = fuyu_plugin::api::Caller::of(&Arc::from(OWN));
        let mut size = self.blob.size(owner, Id { id });
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        matches!(size.as_mut().poll(&mut context), std::task::Poll::Ready(Ok(_)))
    }
}
