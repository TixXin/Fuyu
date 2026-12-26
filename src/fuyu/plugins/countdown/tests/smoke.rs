use std::sync::Arc;

use countdown::Countdown;
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::{Plugin, Surface};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_data::db::{DbV1, FakeDb};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_image::image::{FakeImage, ImageV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};

const CARGO: &str = include_str!("../Cargo.toml");

#[test]
fn texts_have_matching_keys() {
    assert_texts(Countdown::TEXT);
}

#[test]
fn fresh_install_renders_sample_page() {
    let mut fake = Fake::<Countdown>::new()
        .manifest(CARGO)
        .serve::<DbV1>(Arc::new(FakeDb::default()))
        .serve::<FsV1>(Arc::new(FakeFs::default()))
        .serve::<ImageV1>(Arc::new(FakeImage::default()))
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .serve::<IslandV1>(Arc::new(FakeIsland::default()))
        .start();
    let texts = fake.texts(&Surface::page("main"));
    assert!(texts.iter().any(|line| line.contains("当前为示例倒数日")));
    assert!(texts.iter().any(|line| line.contains("元旦")));
}
