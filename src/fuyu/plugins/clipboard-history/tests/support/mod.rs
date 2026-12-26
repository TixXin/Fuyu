use std::sync::Arc;

use clipboard_history::{Act, History, LIST};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::Surface;
use fuyu_system_base::blob::{BlobV1, FakeBlob};
use fuyu_system_base::timer::{Due, FakeTimer, TimerV1};
use fuyu_system_data::db::{DbV1, FakeDb, Value};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_data::text::{FakeText, TextV1};
use fuyu_system_image::image::{FakeImage, ImageV1};
use fuyu_system_image::ocr::{FakeOcr, OcrV1};
use fuyu_system_input::clipboard::{Change, ClipboardV1, Content, FakeClipboard, Kind};
use fuyu_system_input::paste::{FakePasting, PasteV1};

pub const MANIFEST: &str = include_str!("../../Cargo.toml");
pub const OWN: &str = "test-plugin";

#[derive(Default)]
pub struct World {
    pub clipboard: Arc<FakeClipboard>,
    pub blob: Arc<FakeBlob>,
    pub fs: Arc<FakeFs>,
    pub db: Arc<FakeDb>,
    pub timer: Arc<FakeTimer>,
    pub paste: Arc<FakePasting>,
    pub image: Arc<FakeImage>,
    pub text: Arc<FakeText>,
    pub ocr: Arc<FakeOcr>,
    pub seq: u64,
}

pub fn clipboard_with_nothing() -> Arc<FakeClipboard> {
    Arc::new(FakeClipboard::default())
}

impl World {
    pub fn new() -> Self {
        Self { clipboard: clipboard_with_nothing(), ..Self::default() }
    }

    pub fn fake(&self) -> Fake<History> {
        Fake::new()
            .manifest(MANIFEST)
            .setting("copyCardContent", true)
            .serve::<ClipboardV1>(self.clipboard.clone())
            .serve::<BlobV1>(self.blob.clone())
            .serve::<FsV1>(self.fs.clone())
            .serve::<DbV1>(self.db.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<PasteV1>(self.paste.clone())
            .serve::<ImageV1>(self.image.clone())
            .serve::<TextV1>(self.text.clone())
            .serve::<OcrV1>(self.ocr.clone())
    }

    pub fn copy(&mut self, fake: &mut Fake<History>, change: Change) {
        self.seq += 1;
        let change = Change { seq: self.seq, at_ms: i64::try_from(fake.now()).unwrap(), ..change };
        assert_eq!(fake.emit(ClipboardV1::watch(), &change), 1, "the plugin listens to the clipboard");
        fake.pass(3_000);
    }

    pub fn text(&mut self, fake: &mut Fake<History>, text: &str) {
        self.copy(fake, text_change(text));
    }

    pub fn stored(&self) -> String {
        let cells = self.db.ran().into_iter().flat_map(|statement| statement.params);
        cells
            .filter_map(|value| match value {
                Value::Text(text) => Some(text),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn released(&self, id: u64) -> bool {
        let again = fuyu_system_base::blob::Id { id };
        let owner = fuyu_plugin::api::Caller::of(&Arc::from(OWN));
        let mut size = fuyu_system_base::blob::Blob::size(&*self.blob, owner, again);
        let waker = std::task::Waker::noop();
        matches!(size.as_mut().poll(&mut std::task::Context::from_waker(waker)), std::task::Poll::Ready(Err(_)))
    }
}

pub fn text_change(text: &str) -> Change {
    Change { kinds: vec![Kind::Text], content: Content::text(text), ..Change::default() }
}

pub fn page() -> Surface {
    Surface::page("main")
}

pub fn titles(fake: &mut Fake<History>) -> Vec<String> {
    fake.rows(&page(), LIST, 0, 60)
        .iter()
        .map(|row| row.title.iter().map(|span| span.text.as_str()).collect())
        .collect()
}

pub fn ids(fake: &mut Fake<History>) -> Vec<String> {
    fake.rows(&page(), LIST, 0, 60).into_iter().map(|row| row.id).collect()
}

pub fn ring(fake: &mut Fake<History>, id: &str) {
    let now = i64::try_from(fake.now()).unwrap();
    let due = Due { id: id.to_owned(), seq: 1, due_ms: now, fired_ms: now, missed: false };
    fake.emit(TimerV1::due(), &due);
}

pub fn act(fake: &mut Fake<History>, act: &Act, value: Option<&str>) {
    let action = fuyu_plugin::view::Action::of(act);
    let act = fuyu_plugin::api::UserAct { action, value: value.map(Into::into), ..Default::default() };
    fake.act(&page(), act);
}
