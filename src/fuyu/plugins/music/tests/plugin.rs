use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::{Plugin, Surface};
use music::Music;

const CARGO: &str = include_str!("../Cargo.toml");

#[test]
fn an_empty_page_says_so() {
    assert_texts(Music::TEXT);
    let mut fake = Fake::<Music>::new().manifest(CARGO).start();
    assert!(fake.texts(&Surface::page("main")).contains(&"没有播放".to_owned()));
}
