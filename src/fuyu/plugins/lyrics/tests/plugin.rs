use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::{Plugin, Surface};
use lyrics::Lyrics;

const CARGO: &str = include_str!("../Cargo.toml");

#[test]
fn an_empty_page_says_so() {
    assert_texts(Lyrics::TEXT);
    let mut fake = Fake::<Lyrics>::new().manifest(CARGO).start();
    assert!(fake.texts(&Surface::page("main")).contains(&"没有歌词".to_owned()));
}
