#![allow(dead_code)]

use std::sync::Arc;

use file_shelf::{FileShelf, LIST};
use fuyu_contracts_capture::actions::{FakeScreenshotActions, ScreenshotActionsV1};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::ROWS_PER_ASK;
use fuyu_plugin::{Row, Surface};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::archive::{ArchiveV1, FakeArchive};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_image::image::{FakeImage, ImageV1};
use fuyu_system_input::clipboard::{ClipboardV1, FakeClipboard};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use serde_json::json;

pub const MANIFEST: &str = include_str!("../../Cargo.toml");
pub const START: u64 = 1_800_000_000_000;

#[derive(Default)]
pub struct World {
    pub fs: Arc<FakeFs>,
    pub archive: Arc<FakeArchive>,
    pub image: Arc<FakeImage>,
    pub clipboard: Arc<FakeClipboard>,
    pub shell: Arc<FakeShellIntegration>,
    pub timer: Arc<FakeTimer>,
    pub island: Arc<FakeIsland>,
    pub shots: Arc<FakeScreenshotActions>,
    pub legacy: Arc<FakeLegacy>,
}

impl World {
    pub fn with(files: &[&str]) -> Self {
        let world = Self::default();
        for file in files {
            world.fs.put(file, "12345");
        }
        world
    }

    pub fn fake(&self) -> Fake<FileShelf> {
        self.without_fs().serve::<FsV1>(self.fs.clone())
    }

    pub fn without_fs(&self) -> Fake<FileShelf> {
        Fake::new()
            .manifest(MANIFEST)
            .at(START)
            .serve::<ArchiveV1>(self.archive.clone())
            .serve::<ImageV1>(self.image.clone())
            .serve::<ClipboardV1>(self.clipboard.clone())
            .serve::<ShellIntegrationV1>(self.shell.clone())
            .serve::<TimerV1>(self.timer.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<ScreenshotActionsV1>(self.shots.clone())
            .serve::<LegacyV1>(self.legacy.clone())
    }

    pub fn pinned(&self, files: &[&str]) -> Fake<FileShelf> {
        let items: Vec<_> = files.iter().enumerate().map(|(at, path)| json!({ "id": format!("f{at}"), "path": path, "pinned": true })).collect();
        let mut fake = self.fake().state(json!({ "shelf": { "items": items } })).start();
        fake.show(&page());
        fake
    }

    pub fn holding(&self, files: &[&str]) -> Fake<FileShelf> {
        let mut fake = self.fake().start();
        fake.show(&page());
        for file in files {
            drop_in(&mut fake, &[file]);
        }
        fake
    }
}

pub fn page() -> Surface {
    Surface::page("main")
}

pub fn drop_in(fake: &mut Fake<FileShelf>, paths: &[&str]) {
    fake.drop_files(&page(), LIST, paths);
    fake.pass(1);
}

pub fn all_rows(fake: &mut Fake<FileShelf>) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut from = 0;
    while from < 300 {
        let part = fake.rows(&page(), LIST, from, from + ROWS_PER_ASK);
        let got = part.len();
        rows.extend(part);
        if got < ROWS_PER_ASK as usize {
            break;
        }
        from += ROWS_PER_ASK;
    }
    rows
}

pub fn titles(fake: &mut Fake<FileShelf>) -> Vec<String> {
    all_rows(fake).iter().map(|row| row.title.iter().map(|span| span.text.as_str()).collect()).collect()
}

pub fn id_of(fake: &Fake<FileShelf>, name: &str) -> String {
    let shelf = fake.plugin().shelf.lock();
    shelf.items.iter().find(|item| item.path.ends_with(name)).unwrap_or_else(|| panic!("no {name}")).id.clone()
}

pub fn says(fake: &mut Fake<FileShelf>, words: &str) {
    let texts = fake.texts(&page());
    assert!(texts.iter().any(|text| text.contains(words)), "no {words} in {texts:?}");
}
