use countdown::Countdown;
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::{Plugin, Surface};

const CARGO: &str = include_str!("../Cargo.toml");

#[test]
fn texts_have_matching_keys() {
    assert_texts(Countdown::TEXT);
}

#[test]
fn skeleton_renders_empty_page() {
    let mut fake = Fake::<Countdown>::new().manifest(CARGO).start();
    let texts = fake.texts(&Surface::page("main"));
    assert!(texts.iter().any(|line| line.contains("还没有日期")));
}
